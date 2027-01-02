#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod contracts;
mod onboarding;
mod state;
mod theme;
mod tray;
mod worker;

use contracts::{AppTab, BrainStatus, ConsentPrompt, CoreEvent, TaskState, UiCommand, BOUNDED_QUEUE_CAP};
use eframe::egui;
use state::{clamp_overlay_pos, DesktopSettings};
use std::sync::mpsc::{self, Receiver, Sender};
use tray::{DesktopTray, TrayAction};
use worker::spawn_core_worker;

struct DesktopApp {
    tab: AppTab,
    onboarding: onboarding::OnboardingState,
    settings: DesktopSettings,
    brain_status: BrainStatus,
    brain_note: Option<String>,
    prompt_input: String,
    active_task_prompt: Option<String>,
    selected_mode: String,
    private_mode: bool,
    history: Vec<String>,
    active_task_id: Option<u64>,
    latest_task_log: Option<String>,
    task_state: Option<TaskState>,
    pending_consent: Option<ConsentPrompt>,
    consent_submitted: bool,
    status_banner: Option<String>,
    window_size_initialized: bool,
    exiting: bool,
    cmd_tx: Sender<UiCommand>,
    evt_rx: Receiver<CoreEvent>,
    tray: Option<DesktopTray>,
}

impl DesktopApp {
    fn new(cmd_tx: Sender<UiCommand>, evt_rx: Receiver<CoreEvent>, tray: Option<DesktopTray>) -> Self {
        let settings = DesktopSettings::load();
        let tab = if settings.onboarding_complete {
            AppTab::Session
        } else {
            AppTab::Onboarding
        };
        Self {
            tab,
            onboarding: onboarding::OnboardingState::default(),
            selected_mode: settings.default_mode.clone(),
            private_mode: settings.private_by_default,
            settings,
            brain_status: BrainStatus::Stopped,
            brain_note: None,
            prompt_input: String::new(),
            active_task_prompt: None,
            history: Vec::new(),
            active_task_id: None,
            latest_task_log: None,
            task_state: None,
            pending_consent: None,
            consent_submitted: false,
            status_banner: None,
            window_size_initialized: false,
            exiting: false,
            cmd_tx,
            evt_rx,
            tray,
        }
    }

    fn apply_event(&mut self, evt: CoreEvent) {
        match evt {
            CoreEvent::BrainStatusChanged(status, note) => {
                self.brain_status = status;
                self.brain_note = note;
                if status == BrainStatus::Stopped {
                    self.active_task_id = None;
                    self.latest_task_log = None;
                    self.task_state = None;
                }
            }
            CoreEvent::TaskStateChanged { task_id, state, note } => {
                self.active_task_id = Some(task_id);
                self.task_state = Some(state);
                if state == TaskState::Queued {
                    self.latest_task_log = None;
                }
                let msg = match note {
                    Some(n) => format!("Task #{task_id} -> {state:?}: {n}"),
                    None => format!("Task #{task_id} -> {state:?}"),
                };
                self.history.push(msg);
            }
            CoreEvent::TaskLog(line) => {
                self.latest_task_log = Some(line.clone());
                self.history.push(line);
            }
            CoreEvent::ConsentRequested(prompt) => {
                self.pending_consent = Some(prompt);
                self.consent_submitted = false;
            }
            CoreEvent::ConsentResolved { id, approved } => {
                self.history.push(format!("Consent resolved ({id}): approved={approved}"));
                if self.pending_consent.as_ref().map(|c| c.id.as_str()) == Some(id.as_str()) {
                    self.pending_consent = None;
                    self.consent_submitted = false;
                }
            }
            CoreEvent::TaskFinished { ok, summary } => {
                let prefix = if ok { "[OK]" } else { "[ERR]" };
                self.latest_task_log = Some(summary.clone());
                self.history.push(format!("{prefix} {summary}"));
            }
        }
    }

    fn drain_events(&mut self) {
        while let Ok(evt) = self.evt_rx.try_recv() {
            self.apply_event(evt);
        }
    }

    fn can_submit_task(&self) -> bool {
        self.brain_status == BrainStatus::Ready
            && self.task_state != Some(TaskState::Uncertain)
            && !self.prompt_input.trim().is_empty()
    }

    fn submit_task_from_ui(&mut self) -> bool {
        if !self.can_submit_task() {
            return false;
        }
        let prompt = self.prompt_input.trim().to_string();
        match self.cmd_tx.send(UiCommand::SubmitTask {
            prompt: prompt.clone(),
            mode: self.selected_mode.clone(),
            private: self.private_mode,
        }) {
            Ok(()) => {
                self.active_task_prompt = Some(prompt);
                self.prompt_input.clear();
                self.status_banner = None;
                true
            }
            Err(_) => {
                self.status_banner = Some("Failed to send task command: worker disconnected.".into());
                false
            }
        }
    }

    fn cancel_task_from_ui(&mut self) -> bool {
        if self.brain_status != BrainStatus::RunningTask {
            return false;
        }
        self.cmd_tx.send(UiCommand::CancelTask).is_ok()
    }

    fn respond_consent_from_ui(&mut self, approved: bool) -> bool {
        if self.consent_submitted {
            return false;
        }
        let Some(consent) = &self.pending_consent else {
            return false;
        };
        if self
            .cmd_tx
            .send(UiCommand::RespondConsent {
                id: consent.id.clone(),
                approved,
            })
            .is_ok()
        {
            self.consent_submitted = true;
            true
        } else {
            self.status_banner = Some("Failed to send consent response: worker disconnected.".into());
            false
        }
    }
}

impl eframe::App for DesktopApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::apply_skypilot_theme(ctx);
        if !self.window_size_initialized {
            self.window_size_initialized = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
            let (w, h, top_y) = if self.tab == AppTab::Onboarding {
                (onboarding::ONBOARDING_WIDTH, onboarding::ONBOARDING_HEIGHT, None)
            } else {
                (620.0, 118.0, Some(18.0))
            };
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(w, h)));
            if let Some(monitor_size) = ctx.input(|i| i.viewport().monitor_size) {
                let x = ((monitor_size.x - w) * 0.5).max(0.0);
                let y = top_y.unwrap_or_else(|| ((monitor_size.y - h) * 0.5).max(0.0));
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
        }
        self.drain_events();

        if let Some(tray) = &self.tray {
            if let Some(action) = tray.poll_action() {
                match action {
                    TrayAction::ShowWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    TrayAction::ToggleOverlay => {
                        self.settings.overlay_enabled = !self.settings.overlay_enabled;
                        let _ = self.settings.save();
                    }
                    TrayAction::ExitApp => {
                        self.exiting = true;
                        let _ = self.cmd_tx.send(UiCommand::Shutdown);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.exiting && self.settings.minimize_to_tray_on_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        if self.tab == AppTab::Onboarding {
            let mut consent_decision: Option<bool> = None;
            let mut submitted_prompt: Option<String> = None;
            let outcome = onboarding::render_onboarding(
                ctx,
                &mut self.onboarding,
                &mut self.settings,
                self.brain_status,
                self.brain_note.as_deref(),
                self.pending_consent.as_ref(),
                self.consent_submitted,
                &self.cmd_tx,
                &mut |approved| consent_decision = Some(approved),
                &mut |prompt| {
                    submitted_prompt = Some(prompt.to_string());
                    true
                },
            );
            if let Some(approved) = consent_decision {
                self.respond_consent_from_ui(approved);
            }
            if let Some(prompt) = submitted_prompt {
                self.prompt_input = prompt;
                self.submit_task_from_ui();
            }
            if matches!(outcome, onboarding::OnboardingOutcome::Complete) {
                self.settings.onboarding_complete = true;
                self.private_mode = self.settings.private_by_default;
                let _ = self.settings.save();
                self.tab = AppTab::Session;
                self.window_size_initialized = false;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }

        let (status_label, status_tone) = match self.brain_status {
            BrainStatus::Stopped => ("Disconnected", components::StatusTone::Disconnected),
            BrainStatus::Starting => ("Starting...", components::StatusTone::Working),
            BrainStatus::Connecting => ("Connecting...", components::StatusTone::Working),
            BrainStatus::Authenticating => ("Authenticating...", components::StatusTone::Working),
            BrainStatus::Ready => ("Connected", components::StatusTone::Success),
            BrainStatus::RunningTask => ("Working", components::StatusTone::Working),
            BrainStatus::Cancelling => ("Cancelling...", components::StatusTone::Warning),
            BrainStatus::Stopping => ("Stopping...", components::StatusTone::Warning),
            BrainStatus::Failed => ("Error", components::StatusTone::Error),
        };

        let border_color = if self.pending_consent.is_some() {
            theme::SEMANTIC_WARNING
        } else if self.brain_status == BrainStatus::Failed {
            theme::SEMANTIC_ERROR
        } else {
            theme::BORDER_SUBTLE
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(egui::Color32::TRANSPARENT).inner_margin(egui::Margin::same(2)))
            .show(ctx, |ui| {
                components::panel_frame(border_color).show(ui, |ui| {
                    // Compact draggable top row: Paper-plane icon + SkyPilot + dot + status + ×
                    let header_resp = ui.horizontal(|ui| {
                        components::paper_plane_icon(ui, 18.0, egui::Color32::from_rgb(0x2F, 0x80, 0xFF));
                        ui.label(
                            egui::RichText::new("SkyPilot")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        components::status_dot(ui, status_tone);
                        let status_display = if self.brain_status == BrainStatus::Failed {
                            if let Some(note) = &self.brain_note {
                                let short: String = note.chars().take(52).collect();
                                if note.chars().count() > 52 {
                                    format!("Error — {short}...")
                                } else {
                                    format!("Error — {short}")
                                }
                            } else {
                                status_label.to_string()
                            }
                        } else {
                            status_label.to_string()
                        };
                        ui.label(
                            egui::RichText::new(status_display)
                                .small()
                                .color(if self.brain_status == BrainStatus::Failed {
                                    theme::SEMANTIC_ERROR
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .on_hover_text(self.brain_note.as_deref().unwrap_or(status_label));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(egui::Button::new(egui::RichText::new("×").color(theme::TEXT_SECONDARY)).frame(false))
                                .clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if matches!(self.brain_status, BrainStatus::Stopped | BrainStatus::Failed) {
                                if components::secondary_button(ui, "Start", true).clicked() {
                                    let _ = self.cmd_tx.send(UiCommand::StartBrain {
                                        brain_addr: self.settings.brain_addr.clone(),
                                    });
                                }
                            }
                        });
                    });
                    if header_resp.response.interact(egui::Sense::drag()).drag_started() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }

                    ui.add_space(theme::SPACE_XS);

                    // Approval / consent state (highest priority inside the panel)
                    if let Some(consent) = self.pending_consent.clone() {
                        components::banner(ui, &consent.title, &consent.details, components::StatusTone::Warning);
                        ui.add_space(theme::SPACE_XS);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("Mode: {}", consent.mode))
                                    .small()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let enabled = !self.consent_submitted;
                                if components::primary_button(ui, "Allow", enabled).clicked() {
                                    self.respond_consent_from_ui(true);
                                }
                                if components::secondary_button(ui, "Deny", enabled).clicked() {
                                    self.respond_consent_from_ui(false);
                                }
                                if self.consent_submitted {
                                    ui.label(
                                        egui::RichText::new("Awaiting resolution...")
                                            .small()
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                }
                            });
                        });
                    } else if matches!(
                        self.brain_status,
                        BrainStatus::RunningTask | BrainStatus::Cancelling | BrainStatus::Stopping
                    ) {
                        // Processing / Executing state: active prompt stays visible with real event feedback
                        let heading = match self.brain_status {
                            BrainStatus::Cancelling => "Cancelling...",
                            BrainStatus::Stopping => "Stopping...",
                            _ => "Running instruction",
                        };
                        ui.label(
                            egui::RichText::new(heading)
                                .small()
                                .strong()
                                .color(status_tone.color()),
                        );
                        if let Some(active) = &self.active_task_prompt {
                            ui.label(egui::RichText::new(active).color(theme::TEXT_PRIMARY));
                        }
                        if let Some(log) = &self.latest_task_log {
                            ui.label(
                                egui::RichText::new(log)
                                    .small()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                        ui.add_space(theme::SPACE_XS);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Esc ×2 to cancel")
                                    .small()
                                    .color(theme::SEMANTIC_MUTED),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_cancel = self.brain_status == BrainStatus::RunningTask;
                                if components::stop_button(ui, "Stop", can_cancel).clicked() {
                                    self.cancel_task_from_ui();
                                }
                            });
                        });
                    } else {
                        // Sleek single pill input bar matching reference
                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(0x07, 0x0D, 0x19))
                            .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0x1E, 0x32, 0x54)))
                            .corner_radius(egui::CornerRadius::same(theme::RADIUS_PILL))
                            .inner_margin(egui::Margin::symmetric(12, 6))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let mut submit_now = false;
                                    let avail = (ui.available_width() - 96.0).max(200.0);
                                    let edit = egui::TextEdit::multiline(&mut self.prompt_input)
                                        .desired_rows(1)
                                        .desired_width(avail)
                                        .frame(false)
                                        .hint_text("Ask SkyPilot... (Enter to send, Shift+Enter for newline)");
                                    let resp = ui.add(edit);
                                    if resp.has_focus()
                                        && ctx.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift)
                                    {
                                        submit_now = true;
                                    }
                                    if submit_now && self.can_submit_task() {
                                        self.prompt_input = self.prompt_input.trim_end_matches('\n').to_string();
                                        self.submit_task_from_ui();
                                    }
                                    let can_send = self.can_submit_task();
                                    if components::send_pill_button(ui, "Send", can_send).clicked() {
                                        self.submit_task_from_ui();
                                    }
                                });
                            });
                    }
                });
            });

        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

fn main() -> eframe::Result<()> {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (evt_tx, evt_rx) = mpsc::sync_channel(BOUNDED_QUEUE_CAP);
    spawn_core_worker(cmd_rx, evt_tx);

    let tray = DesktopTray::new().ok();
    let options = eframe::NativeOptions {
        persist_window: false,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([620.0, 118.0])
            .with_min_inner_size([480.0, 104.0])
            .with_max_inner_size([760.0, 260.0])
            .with_maximized(false)
            .with_fullscreen(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_title("SkyPilot"),
        ..Default::default()
    };

    eframe::run_native(
        "SkyPilot",
        options,
        Box::new(move |_cc| Ok(Box::new(DesktopApp::new(cmd_tx, evt_rx, tray)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_to_state_transitions_and_stale_clearing() {
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);

        app.apply_event(CoreEvent::TaskLog("old log".into()));
        assert_eq!(app.latest_task_log.as_deref(), Some("old log"));

        // New queued task clears stale task log.
        app.apply_event(CoreEvent::TaskStateChanged {
            task_id: 2,
            state: TaskState::Queued,
            note: None,
        });
        assert_eq!(app.active_task_id, Some(2));
        assert_eq!(app.task_state, Some(TaskState::Queued));
        assert_eq!(app.latest_task_log, None);

        // Brain stop clears active task state.
        app.apply_event(CoreEvent::BrainStatusChanged(BrainStatus::Stopped, None));
        assert_eq!(app.active_task_id, None);
        assert_eq!(app.task_state, None);
    }

    #[test]
    fn critical_consent_and_uncertain_events_surface_immediately() {
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);

        app.apply_event(CoreEvent::ConsentRequested(ConsentPrompt {
            id: "c1".into(),
            title: "Approve Drive".into(),
            details: "details".into(),
            mode: "drive".into(),
        }));
        assert!(app.pending_consent.is_some());

        app.apply_event(CoreEvent::TaskStateChanged {
            task_id: 3,
            state: TaskState::Uncertain,
            note: Some("lost".into()),
        });
        assert_eq!(app.task_state, Some(TaskState::Uncertain));
    }

    #[test]
    fn submit_task_clears_input_only_on_channel_success() {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);
        app.brain_status = BrainStatus::Ready;
        app.prompt_input = "open notepad".into();

        assert!(app.submit_task_from_ui());
        assert!(app.prompt_input.is_empty());
        assert!(matches!(cmd_rx.try_recv(), Ok(UiCommand::SubmitTask { .. })));

        // Dropped receiver -> input must NOT be cleared and error banner set.
        drop(cmd_rx);
        app.prompt_input = "second task".into();
        assert!(!app.submit_task_from_ui());
        assert_eq!(app.prompt_input, "second task");
        assert!(app.status_banner.is_some());
    }

    #[test]
    fn submit_task_blocked_when_not_ready_or_uncertain() {
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);
        app.prompt_input = "hello".into();

        // Not Ready -> blocked
        assert!(!app.submit_task_from_ui());

        // Ready but Uncertain -> blocked
        app.brain_status = BrainStatus::Ready;
        app.task_state = Some(TaskState::Uncertain);
        assert!(!app.submit_task_from_ui());
    }

    #[test]
    fn cancel_task_sends_command_only_when_running() {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);

        assert!(!app.cancel_task_from_ui());
        app.brain_status = BrainStatus::RunningTask;
        assert!(app.cancel_task_from_ui());
        assert!(matches!(cmd_rx.try_recv(), Ok(UiCommand::CancelTask)));
    }

    #[test]
    fn consent_stays_pending_until_resolved_and_blocks_duplicates() {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);

        app.apply_event(CoreEvent::ConsentRequested(ConsentPrompt {
            id: "c1".into(),
            title: "Approve Drive".into(),
            details: "Click button".into(),
            mode: "drive".into(),
        }));
        assert!(app.respond_consent_from_ui(false));
        // Still pending until ConsentResolved arrives; duplicate response is blocked.
        assert!(app.pending_consent.is_some());
        assert!(!app.respond_consent_from_ui(true));
        assert!(matches!(
            cmd_rx.try_recv(),
            Ok(UiCommand::RespondConsent { id, approved: false }) if id == "c1"
        ));

        app.apply_event(CoreEvent::ConsentResolved {
            id: "c1".into(),
            approved: false,
        });
        assert!(app.pending_consent.is_none());
        assert!(!app.consent_submitted);
    }

    #[test]
    fn hiding_overlay_preserves_pending_consent() {
        let (cmd_tx, _cmd_rx) = mpsc::channel();
        let (_evt_tx, evt_rx) = mpsc::sync_channel(16);
        let mut app = DesktopApp::new(cmd_tx, evt_rx, None);
        app.apply_event(CoreEvent::ConsentRequested(ConsentPrompt {
            id: "c2".into(),
            title: "Approve Drive".into(),
            details: "Click".into(),
            mode: "drive".into(),
        }));
        app.settings.overlay_enabled = false;
        assert!(app.pending_consent.is_some());
    }
}
