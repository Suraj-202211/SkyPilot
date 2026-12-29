#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use freefall_desktop::contracts::{
    BrainStatus, CoreEvent, TaskState, UiCommand, BOUNDED_QUEUE_CAP,
};
use freefall_desktop::state::DesktopSettings;
use freefall_desktop::worker::spawn_core_worker;
use serde::Serialize;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WireCoreEvent {
    BrainStatusChanged {
        status: BrainStatus,
        note: Option<String>,
    },
    TaskStateChanged {
        task_id: u64,
        state: TaskState,
        note: Option<String>,
    },
    TaskLog {
        line: String,
    },
    ConsentRequested {
        id: String,
        title: String,
        details: String,
        mode: String,
    },
    ConsentResolved {
        id: String,
        approved: bool,
    },
    TaskFinished {
        ok: bool,
        summary: String,
    },
}

#[derive(Debug, Clone, Serialize)]
struct AppSnapshot {
    brain_status: BrainStatus,
    brain_note: Option<String>,
    active_mode: String,
    private_mode: bool,
    brain_addr: String,
}

struct BackendState {
    cmd_tx: Sender<UiCommand>,
    snapshot: Arc<Mutex<AppSnapshot>>,
    settings: Mutex<DesktopSettings>,
}

fn send_cmd(state: &State<'_, BackendState>, cmd: UiCommand) -> Result<(), String> {
    state
        .cmd_tx
        .send(cmd)
        .map_err(|e| format!("worker channel closed: {e}"))
}

#[tauri::command]
fn get_state(state: State<'_, BackendState>) -> Result<AppSnapshot, String> {
    state
        .snapshot
        .lock()
        .map(|s| s.clone())
        .map_err(|_| "snapshot lock poisoned".to_string())
}

#[tauri::command]
fn start_brain(state: State<'_, BackendState>, brain_addr: Option<String>) -> Result<(), String> {
    let addr = match brain_addr {
        Some(a) if !a.trim().is_empty() => a,
        _ => state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?
            .brain_addr
            .clone(),
    };
    send_cmd(&state, UiCommand::StartBrain { brain_addr: addr })
}

#[tauri::command]
fn stop_brain(state: State<'_, BackendState>) -> Result<(), String> {
    send_cmd(&state, UiCommand::StopBrain)
}

#[tauri::command]
fn submit_task(
    state: State<'_, BackendState>,
    prompt: String,
    mode: String,
    private: bool,
) -> Result<(), String> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("prompt cannot be empty".to_string());
    }
    send_cmd(
        &state,
        UiCommand::SubmitTask {
            prompt: trimmed.to_string(),
            mode,
            private,
        },
    )
}

#[tauri::command]
fn cancel_task(state: State<'_, BackendState>) -> Result<(), String> {
    send_cmd(&state, UiCommand::CancelTask)
}

#[tauri::command]
fn respond_consent(
    state: State<'_, BackendState>,
    id: String,
    approved: bool,
) -> Result<(), String> {
    send_cmd(&state, UiCommand::RespondConsent { id, approved })
}

#[tauri::command]
fn save_settings(
    state: State<'_, BackendState>,
    brain_addr: String,
    default_mode: String,
    private_by_default: bool,
) -> Result<(), String> {
    let mut settings = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?;
    settings.brain_addr = brain_addr.clone();
    settings.default_mode = default_mode.clone();
    settings.private_by_default = private_by_default;
    settings.save()?;
    if let Ok(mut snap) = state.snapshot.lock() {
        snap.brain_addr = brain_addr;
        snap.active_mode = default_mode;
        snap.private_mode = private_by_default;
    }
    Ok(())
}

fn spawn_event_forwarder(
    app: AppHandle,
    evt_rx: mpsc::Receiver<CoreEvent>,
    snapshot: Arc<Mutex<AppSnapshot>>,
) {
    thread::spawn(move || {
        while let Ok(evt) = evt_rx.recv() {
            let wire = match evt {
                CoreEvent::BrainStatusChanged(status, note) => {
                    if let Ok(mut snap) = snapshot.lock() {
                        snap.brain_status = status;
                        snap.brain_note = note.clone();
                    }
                    WireCoreEvent::BrainStatusChanged { status, note }
                }
                CoreEvent::TaskStateChanged {
                    task_id,
                    state,
                    note,
                } => WireCoreEvent::TaskStateChanged {
                    task_id,
                    state,
                    note,
                },
                CoreEvent::TaskLog(line) => WireCoreEvent::TaskLog { line },
                CoreEvent::ConsentRequested(p) => WireCoreEvent::ConsentRequested {
                    id: p.id,
                    title: p.title,
                    details: p.details,
                    mode: p.mode,
                },
                CoreEvent::ConsentResolved { id, approved } => {
                    WireCoreEvent::ConsentResolved { id, approved }
                }
                CoreEvent::TaskFinished { ok, summary } => {
                    WireCoreEvent::TaskFinished { ok, summary }
                }
            };
            let _ = app.emit("skypilot://event", wire);
        }
    });
}

fn main() {
    let settings = DesktopSettings::load();
    let initial_snapshot = Arc::new(Mutex::new(AppSnapshot {
        brain_status: BrainStatus::Stopped,
        brain_note: None,
        active_mode: settings.default_mode.clone(),
        private_mode: settings.private_by_default,
        brain_addr: settings.brain_addr.clone(),
    }));
    let (cmd_tx, cmd_rx) = mpsc::channel::<UiCommand>();
    let (evt_tx, evt_rx) = mpsc::sync_channel::<CoreEvent>(BOUNDED_QUEUE_CAP);

    // Single authoritative backend worker reused from `freefall_desktop`.
    spawn_core_worker(cmd_rx, evt_tx);

    let backend_state = BackendState {
        cmd_tx,
        snapshot: initial_snapshot.clone(),
        settings: Mutex::new(settings),
    };

    tauri::Builder::default()
        .manage(backend_state)
        .setup(move |app| {
            spawn_event_forwarder(app.handle().clone(), evt_rx, initial_snapshot.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if window.label() == "main" {
                    if let Some(state) = window.try_state::<BackendState>() {
                        let _ = state.cmd_tx.send(UiCommand::Shutdown);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            start_brain,
            stop_brain,
            submit_task,
            cancel_task,
            respond_consent,
            save_settings,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SkyPilot Tauri shell");
}
