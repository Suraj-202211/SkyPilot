#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod components;
mod contracts;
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        theme::apply_skypilot_theme(ctx);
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

        let (status_label, status_tone) = match self.brain_status {
            BrainStatus::Stopped => ("Disconnected", components::StatusTone::Disconnected),
            BrainStatus::Starting => ("Starting...", components::StatusTone::Working),
            BrainStatus::Connecting => ("Connecting...", components::StatusTone::Working),
            BrainStatus::Authenticating => ("Authenticating...", components::StatusTone::Working),
            BrainStatus::Ready => ("Ready", components::StatusTone::Success),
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
            .frame(egui::Frame::new().fill(theme::BG_BASE).inner_margin(egui::Margin::same(theme::SPACE_SM as i8)))
            .show(ctx, |ui| {
                components::panel_frame(border_color).show(ui, |ui| {
                    // Compact top row: SkyPilot identity + status dot + Start/Stop
                    ui.horizontal(|ui| {
                        components::status_dot(ui, status_tone);
                        ui.label(
                            egui::RichText::new("SkyPilot")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(status_label)
                                .small()
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if matches!(self.brain_status, BrainStatus::Stopped | BrainStatus::Failed) {
                                if components::primary_button(ui, "Start", true).clicked() {
                                    let _ = self.cmd_tx.send(UiCommand::StartBrain {
                                        brain_addr: self.settings.brain_addr.clone(),
                                    });
                                }
                            } else if components::secondary_button(ui, "Stop Brain", true).clicked() {
                                let _ = self.cmd_tx.send(UiCommand::StopBrain);
                            }
                        });
                    });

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
                        // Default / idle / text-entry state
                        let mut submit_now = false;
                        let edit = egui::TextEdit::multiline(&mut self.prompt_input)
                            .desired_rows(2)
                            .desired_width(f32::INFINITY)
                            .hint_text("Ask SkyPilot to do something... (Enter to send, Shift+Enter for newline)");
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

                        ui.add_space(theme::SPACE_XS);
                        ui.horizontal(|ui| {
                            if let Some(note) = &self.brain_note {
                                ui.label(
                                    egui::RichText::new(note)
                                        .small()
                                        .color(if self.brain_status == BrainStatus::Failed {
                                            theme::SEMANTIC_ERROR
                                        } else {
                                            theme::TEXT_SECONDARY
                                        }),
                                );
                            } else if let Some(banner) = &self.status_banner {
                                ui.label(
                                    egui::RichText::new(banner)
                                        .small()
                                        .color(theme::SEMANTIC_WARNING),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(&self.selected_mode)
                                        .small()
                                        .color(theme::SEMANTIC_MUTED),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_send = self.can_submit_task();
                                if components::primary_button(ui, "Send", can_send).clicked() {
                                    self.submit_task_from_ui();
                                }
                            });
                        });
                    }
                });
            });

        if self.settings.overlay_enabled && !self.exiting {
            self.render_overlay(ctx);
        }

        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
}

impl DesktopApp {
    fn render_overlay(&mut self, ctx: &egui::Context) {
        let id = egui::ViewportId::from_hash_of("freefall_overlay");
        let height = if matches!(
            self.brain_status,
            BrainStatus::Ready
                | BrainStatus::RunningTask
                | BrainStatus::Cancelling
                | BrainStatus::Stopping
        ) || self.pending_consent.is_some()
        {
            140.0
        } else {
            76.0
        };
        let size = [320.0, height];
        let mut builder = egui::ViewportBuilder::default()
            .with_title("SkyPilot Overlay")
            .with_always_on_top()
            .with_decorations(false)
            .with_inner_size(size)
            .with_active(false);
        if let Some(saved) = self.settings.overlay_pos {
            let monitor = ctx.input(|i| i.viewport().monitor_size);
            let area = monitor
                .map(|m| [0.0, 0.0, m.x, m.y])
                .unwrap_or([0.0, 0.0, 1920.0, 1080.0]);
            let pos = clamp_overlay_pos(saved, size, &[area]);
            builder = builder.with_position(egui::pos2(pos[0], pos[1]));
        }

        ctx.show_viewport_immediate(id, builder, |ov_ctx, _class| {
            theme::apply_skypilot_theme(ov_ctx);
            if let Some(rect) = ov_ctx.input(|i| i.viewport().outer_rect) {
                let pos = [rect.min.x, rect.min.y];
                if pos[0].is_finite() && pos[1].is_finite() && self.settings.overlay_pos != Some(pos) {
                    self.settings.overlay_pos = Some(pos);
                }
            }
            egui::CentralPanel::default().show(ov_ctx, |ui| {
                let header = ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("SkyPilot").strong().color(theme::TEXT_PRIMARY));
                    let (ov_label, ov_tone) = match self.brain_status {
                        BrainStatus::Ready => ("Ready", components::StatusTone::Success),
                        BrainStatus::RunningTask => ("Working", components::StatusTone::Working),
                        BrainStatus::Failed => ("Error", components::StatusTone::Error),
                        BrainStatus::Cancelling | BrainStatus::Stopping => {
                            ("Stopping", components::StatusTone::Warning)
                        }
                        _ => ("Idle", components::StatusTone::Disconnected),
                    };
                    components::status_pill(ui, ov_label, ov_tone);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Hide").clicked() {
                            self.settings.overlay_enabled = false;
                            let _ = self.settings.save();
                        }
                        if ui.small_button("Open").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                    });
                });
                if header.response.interact(egui::Sense::drag()).dragged() {
                    ov_ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.separator();

                // Mode 1: Needs Attention (Consent, Failed, Uncertain)
                if let Some(consent) = self.pending_consent.clone() {
                    ui.colored_label(egui::Color32::YELLOW, format!("Needs Consent: {}", consent.title));
                    ui.small(&consent.details);
                    ui.horizontal(|ui| {
                        let enabled = !self.consent_submitted;
                        if ui.add_enabled(enabled, egui::Button::new("Deny")).clicked() {
                            self.respond_consent_from_ui(false);
                        }
                        if ui.add_enabled(enabled, egui::Button::new("Approve")).clicked() {
                            self.respond_consent_from_ui(true);
                        }
                        if self.consent_submitted {
                            ui.small("Awaiting...");
                        }
                    });
                } else if self.brain_status == BrainStatus::Failed
                    || matches!(self.task_state, Some(TaskState::Uncertain | TaskState::Failed))
                {
                    let msg = if self.task_state == Some(TaskState::Uncertain) {
                        "Uncertain: connection lost while active (may still be running)"
                    } else {
                        "Needs Attention: Check main window"
                    };
                    ui.colored_label(egui::Color32::RED, msg);
                    if let Some(note) = &self.brain_note {
                        ui.small(note);
                    }
                } else if matches!(
                    self.brain_status,
                    BrainStatus::RunningTask | BrainStatus::Cancelling | BrainStatus::Stopping
                ) {
                    // Mode 2: Working
                    let label = match (self.active_task_id, self.task_state) {
                        (Some(id), Some(st)) => format!("Task #{id}: {st:?}"),
                        _ => format!("Working ({:?})", self.brain_status),
                    };
                    ui.colored_label(egui::Color32::LIGHT_BLUE, label);
                    if let Some(last) = &self.latest_task_log {
                        ui.small(last);
                    }
                    ui.horizontal(|ui| {
                        let can_cancel = self.brain_status == BrainStatus::RunningTask;
                        if ui.add_enabled(can_cancel, egui::Button::new("Cancel")).clicked() {
                            self.cancel_task_from_ui();
                        }
                        ui.small("Esc x2: Emergency Stop");
                    });
                } else {
                    // Mode 3: Idle
                    let color = if self.brain_status == BrainStatus::Ready {
                        egui::Color32::GREEN
                    } else {
                        egui::Color32::GRAY
                    };
                    ui.horizontal(|ui| {
                        ui.colored_label(color, format!("Brain: {:?}", self.brain_status));
                        if matches!(self.brain_status, BrainStatus::Stopped | BrainStatus::Failed) {
                            if ui.small_button("Start Brain").clicked() {
                                let _ = self.cmd_tx.send(UiCommand::StartBrain {
                                    brain_addr: self.settings.brain_addr.clone(),
                                });
                            }
                        }
                    });
                    if self.brain_status == BrainStatus::Ready {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.prompt_input)
                                .desired_rows(2)
                                .hint_text("Describe what SkyPilot should do..."),
                        );
                        let can_send = self.can_submit_task();
                        if ui.add_enabled(can_send, egui::Button::new("Submit")).clicked() {
                            self.submit_task_from_ui();
                        }
                    }
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (evt_tx, evt_rx) = mpsc::sync_channel(BOUNDED_QUEUE_CAP);
    spawn_core_worker(cmd_rx, evt_tx);

    let tray = DesktopTray::new().ok();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 176.0])
            .with_min_inner_size([400.0, 140.0])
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
