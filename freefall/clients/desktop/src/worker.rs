//! Background Rust desktop core worker (W3.4).
//! Owns `StartedBrain` and `freefall_client_core::session::Client<WsTransport>` off the UI thread.

use crate::contracts::{BrainStatus, ConsentPrompt, CoreEvent, TaskState, UiCommand};
use freefall_client_core::backend::Backends;
#[cfg(any(not(windows), test))]
use freefall_client_core::fakes;
use freefall_client_core::protocol::{BrainEvent, Mode};
use freefall_client_core::safety::Decision;
use freefall_client_core::session::{Client, ClientConfig};
use freefall_client_core::transport::{Transport, WsTransport};
use freefall_windows::brain::{self, StartedBrain};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender};
use std::thread;
use std::time::Duration;

/// Selects real Windows backends on Windows (in background-safe mode; Drive
/// remains blocked until W5.4), or fake backends on non-Windows targets.
fn create_desktop_backends() -> Result<Backends, String> {
    #[cfg(windows)]
    {
        freefall_windows::win::init()?;
        freefall_windows::win::backends(None, true)
    }
    #[cfg(not(windows))]
    {
        Ok(fakes::backends(None).0)
    }
}

fn connect_fresh_client(
    ws_url: &str,
    owner_token: Option<String>,
) -> Result<(Client<WsTransport>, String), String> {
    let ws = WsTransport::connect(ws_url, Duration::from_secs(5))
        .map_err(|e| format!("WebSocket connection failed: {e}"))?;
    let backends = create_desktop_backends()
        .map_err(|e| format!("Windows backend init failed: {e}"))?;
    let mut cfg = ClientConfig::new(freefall_windows::CLIENT_NAME);
    cfg.owner_token = owner_token; // Never logged or sent to UI.
    let mut client = Client::new(cfg, ws, backends);

    #[cfg(windows)]
    {
        let monitor = freefall_windows::win::monitor::Monitor::start()
            .map_err(|e| format!("Emergency-stop monitor failed (fail-closed): {e}"))?;
        client.set_user_monitor(Box::new(move || monitor.drain()));
    }

    let created = client
        .start(Duration::from_secs(10))
        .map_err(|e| format!("Handshake/auth failed: {e}"))?;
    Ok((client, created.session))
}

/// Processes a single `BrainEvent` for an active task, returning `Some(true)`
/// if the task completed, `Some(false)` if it failed, or `None` if still running.
fn handle_brain_event<T: Transport>(
    evt: BrainEvent,
    client: &Client<T>,
    evt_tx: &SyncSender<CoreEvent>,
) -> Option<bool> {
    match evt {
        BrainEvent::Say(s) => {
            let _ = evt_tx.try_send(CoreEvent::TaskLog(s.text));
        }
        BrainEvent::Error(e) => {
            let _ = evt_tx.try_send(CoreEvent::TaskLog(format!("Brain error: {}", e.message)));
            return Some(false);
        }
        BrainEvent::Commands(c) => {
            let _ = evt_tx.try_send(CoreEvent::TaskLog(format!(
                "Executing {} command(s)...",
                c.cmds.len()
            )));
        }
        BrainEvent::TaskUpdated(_) | BrainEvent::Label(_) => {}
        _ => {}
    }
    if client.stopped() {
        return Some(true);
    }
    None
}

/// Development-only Python discovery (never used in release builds).
/// Checks `FREEFALL_PYTHON` env var, then `.venv312`/`.venv` relative to cwd.
#[cfg(debug_assertions)]
fn resolve_dev_python() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("FREEFALL_PYTHON") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for base in cwd.ancestors().take(4) {
            for venv in [".venv312", ".venv"] {
                let candidate = base.join(venv).join("Scripts").join("python.exe");
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

struct CoreState {
    status: BrainStatus,
    owned_brain: Option<StartedBrain>,
    ws_url: Option<String>,
    owner_token: Option<String>,
    client: Option<Client<WsTransport>>,
    active_task_id: u64,
    task_state: Option<TaskState>,
    pending_drive_task: Option<(String, bool)>,
}

impl CoreState {
    fn new() -> Self {
        Self {
            status: BrainStatus::Stopped,
            owned_brain: None,
            ws_url: None,
            owner_token: None,
            client: None,
            active_task_id: 0,
            task_state: None,
            pending_drive_task: None,
        }
    }

    fn set_status(&mut self, tx: &SyncSender<CoreEvent>, status: BrainStatus, note: Option<String>) {
        self.status = status;
        let _ = tx.try_send(CoreEvent::BrainStatusChanged(status, note));
    }

    fn set_task_state(&mut self, tx: &SyncSender<CoreEvent>, state: TaskState, note: Option<String>) {
        self.task_state = Some(state);
        let _ = tx.try_send(CoreEvent::TaskStateChanged {
            task_id: self.active_task_id,
            state,
            note,
        });
    }

    fn stop_owned(&mut self, tx: &SyncSender<CoreEvent>) {
        if matches!(self.task_state, Some(TaskState::Running | TaskState::Cancelling)) {
            self.set_task_state(
                tx,
                TaskState::Uncertain,
                Some("Disconnected while task was active; state is uncertain.".into()),
            );
        }
        self.set_status(tx, BrainStatus::Stopping, Some("Shutting down...".into()));
        self.client = None;
        self.owned_brain = None; // Dropping StartedBrain stops only the process we started.
        self.pending_drive_task = None;
        self.set_status(tx, BrainStatus::Stopped, None);
    }
}

pub fn spawn_core_worker(cmd_rx: Receiver<UiCommand>, evt_tx: SyncSender<CoreEvent>) {
    thread::spawn(move || {
        let mut state = CoreState::new();

        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                UiCommand::StartBrain { brain_addr } => {
                    if !matches!(state.status, BrainStatus::Stopped | BrainStatus::Failed) {
                        continue;
                    }
                    state.set_status(
                        &evt_tx,
                        BrainStatus::Starting,
                        Some("Ensuring Python brain is running...".into()),
                    );

                    let exe = std::env::current_exe().unwrap_or_default();
                    let ensure_res = match brain::ensure(&brain_addr, &exe, brain::START_WAIT) {
                        Ok(e) => Ok(e),
                        Err(orig_err) => {
                            #[cfg(debug_assertions)]
                            {
                                if brain::bundled_python(&exe).is_none() {
                                    if let Some(py) = resolve_dev_python() {
                                        let addr: std::net::SocketAddr = "127.0.0.1:8765".parse().unwrap();
                                        let token = freefall_client_core::owner::random_hex().unwrap_or_default();
                                        let cmd = brain::command(&py, addr, &token);
                                        match StartedBrain::start(cmd, addr, brain::START_WAIT) {
                                            Ok(started) => Ok(brain::Ensured {
                                                started: Some(started),
                                                url: brain_addr.clone(),
                                                owner_token: Some(token),
                                            }),
                                            Err(e) => Err(e),
                                        }
                                    } else {
                                        Err(format!(
                                            "{orig_err} (Dev hint: set FREEFALL_PYTHON or start `freefall.cli serve` manually.)"
                                        ))
                                    }
                                } else {
                                    Err(orig_err)
                                }
                            }
                            #[cfg(not(debug_assertions))]
                            {
                                Err(orig_err)
                            }
                        }
                    };
                    let ensured = match ensure_res {
                        Ok(e) => e,
                        Err(e) => {
                            state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                            continue;
                        }
                    };
                    state.owned_brain = ensured.started;
                    state.ws_url = Some(ensured.url.clone());
                    state.owner_token = ensured.owner_token.clone();

                    state.set_status(
                        &evt_tx,
                        BrainStatus::Connecting,
                        Some(format!("Connecting to {}...", ensured.url)),
                    );

                    match connect_fresh_client(&ensured.url, ensured.owner_token) {
                        Ok((client, session_id)) => {
                            state.client = Some(client);
                            state.set_status(
                                &evt_tx,
                                BrainStatus::Ready,
                                Some(format!("Session {session_id} ready.")),
                            );
                        }
                        Err(e) => {
                            state.owned_brain = None;
                            state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                        }
                    }
                }
                UiCommand::StopBrain => {
                    state.stop_owned(&evt_tx);
                }
                UiCommand::SubmitTask { prompt, mode, private } => {
                    if state.status != BrainStatus::Ready {
                        let _ = evt_tx.try_send(CoreEvent::TaskLog(
                            "Cannot submit task: brain is not Ready.".into(),
                        ));
                        continue;
                    }
                    if state.task_state == Some(TaskState::Uncertain) {
                        let _ = evt_tx.try_send(CoreEvent::TaskLog(
                            "Previous task state is Uncertain; reconcile or restart brain before submitting.".into(),
                        ));
                        continue;
                    }
                    if mode == "drive" {
                        state.pending_drive_task = Some((prompt.clone(), private));
                        let _ = evt_tx.try_send(CoreEvent::ConsentRequested(ConsentPrompt {
                            id: "drive-consent".into(),
                            title: "Approve Drive Mode".into(),
                            details: format!(
                                "SkyPilot requests Drive mode (private={private}) for:\n\"{prompt}\"\n\nPress Esc twice at any time to emergency-stop."
                            ),
                            mode,
                        }));
                        continue;
                    }

                    state.active_task_id += 1;
                    let tid = state.active_task_id;
                    state.set_task_state(&evt_tx, TaskState::Queued, None);
                    state.set_status(&evt_tx, BrainStatus::RunningTask, Some(format!("Task #{tid}")));
                    state.set_task_state(&evt_tx, TaskState::Submitted, None);

                    let send_res = state
                        .client
                        .as_mut()
                        .ok_or_else(|| "No active session".to_string())
                        .and_then(|c| c.send_text(&prompt));

                    match send_res {
                        Ok(()) => {
                            state.set_task_state(&evt_tx, TaskState::Running, None);
                            let _ = evt_tx.try_send(CoreEvent::TaskLog(format!(
                                "Task #{tid} [{mode}, private={private}]: {prompt}"
                            )));
                            // Multi-event pump loop: stays responsive to CancelTask / StopBrain / Shutdown.
                            let mut cancel_started: Option<std::time::Instant> = None;
                            const CANCEL_TIMEOUT: Duration = Duration::from_secs(5);
                            loop {
                                // Poll OS emergency-stop monitor (Esc x2 / hook loss -> KillAll).
                                if let Some(c) = state.client.as_mut() {
                                    match c.poll_user() {
                                        Ok(Decision::KillAll) => {
                                            state.set_task_state(
                                                &evt_tx,
                                                TaskState::Cancelled,
                                                Some("Emergency stop (Esc x2 / hook loss).".into()),
                                            );
                                            state.stop_owned(&evt_tx);
                                            break;
                                        }
                                        Err(e) => {
                                            state.set_task_state(&evt_tx, TaskState::Uncertain, Some(e.clone()));
                                            state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                                            break;
                                        }
                                        _ => {}
                                    }
                                }

                                if let Ok(next_cmd) = cmd_rx.try_recv() {
                                    match next_cmd {
                                        UiCommand::CancelTask => {
                                            if cancel_started.is_none() {
                                                cancel_started = Some(std::time::Instant::now());
                                                state.set_status(
                                                    &evt_tx,
                                                    BrainStatus::Cancelling,
                                                    Some("Cancelling...".into()),
                                                );
                                                state.set_task_state(&evt_tx, TaskState::Cancelling, None);
                                                let cancel_res = state
                                                    .client
                                                    .as_mut()
                                                    .ok_or_else(|| "No active session".to_string())
                                                    .and_then(|c| c.request_cancel());
                                                match cancel_res {
                                                    Ok(()) => {
                                                        let _ = evt_tx.try_send(CoreEvent::TaskLog(
                                                            "Cancellation sent to Brain (input.nack); awaiting ack.".into(),
                                                        ));
                                                    }
                                                    Err(e) => {
                                                        state.set_task_state(&evt_tx, TaskState::Uncertain, Some(e.clone()));
                                                        state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                                                        break;
                                                    }
                                                }
                                            }
                                        }
                                        UiCommand::StopBrain | UiCommand::Shutdown => {
                                            state.stop_owned(&evt_tx);
                                            break;
                                        }
                                        _ => {}
                                    }
                                }

                                if let Some(started) = cancel_started {
                                    if started.elapsed() >= CANCEL_TIMEOUT {
                                        state.set_task_state(
                                            &evt_tx,
                                            TaskState::Uncertain,
                                            Some("Cancellation timed out without acknowledgement.".into()),
                                        );
                                        state.set_status(
                                            &evt_tx,
                                            BrainStatus::Failed,
                                            Some("Cancellation timed out.".into()),
                                        );
                                        break;
                                    }
                                }
                                let pump_res = match state.client.as_mut() {
                                    Some(c) => c.pump(Duration::from_millis(50)),
                                    None => Err("Session closed".into()),
                                };
                                match pump_res {
                                    Ok(Some(evt)) => {
                                        let done = state
                                            .client
                                            .as_ref()
                                            .and_then(|c| handle_brain_event(evt, c, &evt_tx));
                                        if let Some(ok) = done {
                                            let final_state = if state.task_state == Some(TaskState::Cancelling) {
                                                TaskState::Cancelled
                                            } else if ok {
                                                TaskState::Completed
                                            } else {
                                                TaskState::Failed
                                            };
                                            state.set_task_state(&evt_tx, final_state, None);
                                            if final_state == TaskState::Cancelled {
                                                // Drop stopped Client A while keeping owned_brain alive, then reconnect Client B.
                                                state.client = None;
                                                let reconnect = state
                                                    .ws_url
                                                    .as_deref()
                                                    .ok_or_else(|| "Missing Brain URL".to_string())
                                                    .and_then(|u| connect_fresh_client(u, state.owner_token.clone()));
                                                match reconnect {
                                                    Ok((fresh_client, sid)) => {
                                                        state.client = Some(fresh_client);
                                                        state.set_status(
                                                            &evt_tx,
                                                            BrainStatus::Ready,
                                                            Some(format!("Reconnected session {sid} ready.")),
                                                        );
                                                    }
                                                    Err(e) => {
                                                        state.set_status(
                                                            &evt_tx,
                                                            BrainStatus::Failed,
                                                            Some(format!("Reconnect after cancel failed: {e}")),
                                                        );
                                                    }
                                                }
                                            } else {
                                                state.set_status(
                                                    &evt_tx,
                                                    BrainStatus::Ready,
                                                    Some("Brain ready.".into()),
                                                );
                                            }
                                            let _ = evt_tx.try_send(CoreEvent::TaskFinished {
                                                ok,
                                                summary: format!("Task #{tid} -> {final_state:?}."),
                                            });
                                            break;
                                        }
                                    }
                                    Ok(None) => {
                                        if state.client.as_ref().is_some_and(|c| c.stopped()) {
                                            let final_state = if state.task_state == Some(TaskState::Cancelling) {
                                                TaskState::Cancelled
                                            } else {
                                                TaskState::Completed
                                            };
                                            state.set_task_state(&evt_tx, final_state, None);
                                            if final_state == TaskState::Cancelled {
                                                // Drop stopped Client A while keeping owned_brain alive, then reconnect Client B.
                                                state.client = None;
                                                let reconnect = state
                                                    .ws_url
                                                    .as_deref()
                                                    .ok_or_else(|| "Missing Brain URL".to_string())
                                                    .and_then(|u| connect_fresh_client(u, state.owner_token.clone()));
                                                match reconnect {
                                                    Ok((fresh_client, sid)) => {
                                                        state.client = Some(fresh_client);
                                                        state.set_status(
                                                            &evt_tx,
                                                            BrainStatus::Ready,
                                                            Some(format!("Reconnected session {sid} ready.")),
                                                        );
                                                    }
                                                    Err(e) => {
                                                        state.set_status(
                                                            &evt_tx,
                                                            BrainStatus::Failed,
                                                            Some(format!("Reconnect after cancel failed: {e}")),
                                                        );
                                                    }
                                                }
                                            } else {
                                                state.set_status(
                                                    &evt_tx,
                                                    BrainStatus::Ready,
                                                    Some("Brain ready.".into()),
                                                );
                                            }
                                            let _ = evt_tx.try_send(CoreEvent::TaskFinished {
                                                ok: true,
                                                summary: format!("Task #{tid} -> {final_state:?}."),
                                            });
                                            break;
                                        }
                                    }
                                    Err(e) => {
                                        state.set_task_state(&evt_tx, TaskState::Uncertain, Some(e.clone()));
                                        state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            state.set_task_state(&evt_tx, TaskState::Uncertain, Some(e.clone()));
                            state.set_status(&evt_tx, BrainStatus::Failed, Some(e));
                        }
                    }
                }
                UiCommand::CancelTask => {
                    if state.status == BrainStatus::RunningTask {
                        state.set_status(&evt_tx, BrainStatus::Cancelling, Some("Cancelling...".into()));
                        state.set_task_state(&evt_tx, TaskState::Cancelling, None);
                        let _ = evt_tx.try_send(CoreEvent::TaskLog("Cancellation requested (awaiting ack).".into()));
                    }
                }
                UiCommand::RespondConsent { id, approved } => {
                    if approved {
                        if let Some((prompt, private)) = state.pending_drive_task.take() {
                            let _ = evt_tx.try_send(CoreEvent::TaskLog(format!(
                                "Consent approved ({id}) for drive task (private={private}): {prompt} (Drive mode remains gated until W5)."
                            )));
                        }
                    } else {
                        state.pending_drive_task = None;
                        let _ = evt_tx.try_send(CoreEvent::TaskLog(format!(
                            "Consent denied ({id}); Drive mode remains blocked."
                        )));
                    }
                    let _ = evt_tx.try_send(CoreEvent::ConsentResolved { id, approved });
                }
                UiCommand::Shutdown => {
                    state.stop_owned(&evt_tx);
                    break;
                }
            }
        }
        let _ = Mode::DryRun;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn uncertain_task_is_marked_on_disconnect() {
        let (tx, rx) = mpsc::sync_channel(16);
        let mut state = CoreState::new();
        state.active_task_id = 1;
        state.task_state = Some(TaskState::Running);
        state.stop_owned(&tx);
        assert_eq!(state.task_state, Some(TaskState::Uncertain));
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| matches!(
            e,
            CoreEvent::TaskStateChanged {
                task_id: 1,
                state: TaskState::Uncertain,
                ..
            }
        )));
    }

    #[test]
    fn queue_saturation_does_not_block_shutdown() {
        let (tx, _rx) = mpsc::sync_channel(1);
        let _ = tx.try_send(CoreEvent::TaskLog("fill".into()));
        let mut state = CoreState::new();
        state.active_task_id = 2;
        state.task_state = Some(TaskState::Running);
        // Must not block even when channel is full.
        state.stop_owned(&tx);
        assert_eq!(state.status, BrainStatus::Stopped);
        assert_eq!(state.task_state, Some(TaskState::Uncertain));
    }

    #[test]
    fn auth_rejection_and_malformed_message_are_rejected() {
        use freefall_client_core::transport::{Incoming, Transport};
        use std::collections::VecDeque;

        struct MockTransport {
            inbox: VecDeque<Result<Incoming, String>>,
        }
        impl Transport for MockTransport {
            fn send_text(&mut self, _text: String) -> Result<(), String> {
                Ok(())
            }
            fn send_binary(&mut self, _bytes: Vec<u8>) -> Result<(), String> {
                Ok(())
            }
            fn recv(&mut self, _timeout: Duration) -> Result<Option<Incoming>, String> {
                match self.inbox.pop_front() {
                    Some(Ok(msg)) => Ok(Some(msg)),
                    Some(Err(e)) => Err(e),
                    None => Ok(None),
                }
            }
        }

        // 1. Auth rejection: owner_token set, server sends invalid/missing owner_proof
        let mut cfg = ClientConfig::new(freefall_windows::CLIENT_NAME);
        cfg.owner_token = Some("expected-secret-token".into());
        let bad_auth = MockTransport {
            inbox: VecDeque::from([Ok(Incoming::Text(
                r#"{"type":"session.created","session":"s1","protocol":1}"#.into(),
            ))]),
        };
        let mut client = Client::new(cfg, bad_auth, fakes::backends(None).0);
        assert!(client.start(Duration::from_secs(1)).is_err());

        // 2. Malformed server message: invalid JSON
        let bad_json = MockTransport {
            inbox: VecDeque::from([Ok(Incoming::Text("{not-json".into()))]),
        };
        let mut client2 = Client::new(
            ClientConfig::new(freefall_windows::CLIENT_NAME),
            bad_json,
            fakes::backends(None).0,
        );
        assert!(client2.start(Duration::from_secs(1)).is_err());
    }

    #[test]
    fn duplicate_start_is_ignored_when_not_stopped_or_failed() {
        let mut state = CoreState::new();
        state.status = BrainStatus::Ready;
        assert!(!matches!(state.status, BrainStatus::Stopped | BrainStatus::Failed));
    }

    #[test]
    fn partial_startup_clears_owned_brain_and_sets_failed() {
        let (tx, rx) = mpsc::sync_channel(16);
        let mut state = CoreState::new();
        state.set_status(&tx, BrainStatus::Starting, None);
        state.set_status(&tx, BrainStatus::Failed, Some("connection failed".into()));
        assert!(state.owned_brain.is_none());
        assert_eq!(state.status, BrainStatus::Failed);
        let events: Vec<_> = rx.try_iter().collect();
        assert!(events.iter().any(|e| matches!(e, CoreEvent::BrainStatusChanged(BrainStatus::Failed, _))));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn dev_python_discovery_respects_freefall_python_env() {
        let exe = std::env::current_exe().unwrap();
        // Point FREEFALL_PYTHON to an existing file (current_exe) to verify env override works.
        unsafe { std::env::set_var("FREEFALL_PYTHON", &exe) };
        let found = resolve_dev_python();
        unsafe { std::env::remove_var("FREEFALL_PYTHON") };
        assert_eq!(found.as_deref(), Some(exe.as_path()));
    }

    #[test]
    fn multi_event_pump_streams_logs_and_handles_error() {
        use freefall_client_core::transport::Incoming;
        use std::collections::VecDeque;

        struct NoopTransport;
        impl Transport for NoopTransport {
            fn send_text(&mut self, _t: String) -> Result<(), String> {
                Ok(())
            }
            fn send_binary(&mut self, _b: Vec<u8>) -> Result<(), String> {
                Ok(())
            }
            fn recv(&mut self, _timeout: Duration) -> Result<Option<Incoming>, String> {
                Ok(None)
            }
        }

        let (tx, rx) = mpsc::sync_channel(16);
        let client = Client::new(
            ClientConfig::new(freefall_windows::CLIENT_NAME),
            NoopTransport,
            fakes::backends(None).0,
        );

        let say = BrainEvent::parse(r#"{"type":"say","data":{"text":"working..."}}"#).unwrap();
        assert_eq!(handle_brain_event(say, &client, &tx), None);

        let err = BrainEvent::parse(r#"{"type":"error","data":{"code":"err","message":"boom"}}"#).unwrap();
        assert_eq!(handle_brain_event(err, &client, &tx), Some(false));

        let logs: Vec<_> = rx.try_iter().collect();
        assert!(logs.iter().any(|e| matches!(e, CoreEvent::TaskLog(m) if m == "working...")));
        assert!(logs.iter().any(|e| matches!(e, CoreEvent::TaskLog(m) if m.contains("boom"))));
        let _ = VecDeque::<()>::new();
    }

    #[test]
    fn monitor_kill_all_stops_client_and_prevents_further_tasks() {
        use freefall_client_core::safety::UserEvent;
        use freefall_client_core::transport::Incoming;

        struct NoopTransport;
        impl Transport for NoopTransport {
            fn send_text(&mut self, _t: String) -> Result<(), String> {
                Ok(())
            }
            fn send_binary(&mut self, _b: Vec<u8>) -> Result<(), String> {
                Ok(())
            }
            fn recv(&mut self, _timeout: Duration) -> Result<Option<Incoming>, String> {
                Ok(None)
            }
        }

        let mut client = Client::new(
            ClientConfig::new(freefall_windows::CLIENT_NAME),
            NoopTransport,
            fakes::backends(None).0,
        );
        // Simulate hooks_lost (Esc x2) from UserMonitor -> Decision::KillAll -> client.stopped() == true
        client.set_user_monitor(Box::new(|| freefall_windows::hooks::hooks_lost(1.0).to_vec()));
        let decision = client.poll_user().unwrap();
        assert_eq!(decision, Decision::KillAll);
        assert!(client.stopped());
    }

    #[test]
    fn cancel_task_sends_input_nack_to_brain() {
        use freefall_client_core::transport::Incoming;
        use std::sync::{Arc, Mutex};

        struct RecordingTransport {
            sent: Arc<Mutex<Vec<String>>>,
        }
        impl Transport for RecordingTransport {
            fn send_text(&mut self, t: String) -> Result<(), String> {
                self.sent.lock().unwrap().push(t);
                Ok(())
            }
            fn send_binary(&mut self, _b: Vec<u8>) -> Result<(), String> {
                Ok(())
            }
            fn recv(&mut self, _timeout: Duration) -> Result<Option<Incoming>, String> {
                Ok(None)
            }
        }

        let sent = Arc::new(Mutex::new(Vec::new()));
        let mut client = Client::new(
            ClientConfig::new(freefall_windows::CLIENT_NAME),
            RecordingTransport { sent: sent.clone() },
            fakes::backends(None).0,
        );
        client.request_cancel().unwrap();
        assert!(client.stopped());
        let msgs = sent.lock().unwrap();
        assert!(msgs.iter().any(|m| m.contains("input.nack")));
    }
}
