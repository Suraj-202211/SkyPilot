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
            BrainStatus::Stopped => ("Not connected", components::StatusTone::Disconnected),
            BrainStatus::Starting => ("Starting", components::StatusTone::Working),
            BrainStatus::Connecting => ("Connecting", components::StatusTone::Working),
            BrainStatus::Authenticating => ("Authenticating", components::StatusTone::Working),
            BrainStatus::Ready => ("Ready", components::StatusTone::Success),
            BrainStatus::RunningTask => ("Working", components::StatusTone::Working),
            BrainStatus::Cancelling => ("Cancelling", components::StatusTone::Warning),
            BrainStatus::Stopping => ("Stopping", components::StatusTone::Warning),
            BrainStatus::Failed => ("Not reachable", components::StatusTone::Error),
        };

        // FreeFall PopoverView header: identity + status dot on left, Start/Stop on right.
        egui::TopBottomPanel::top("popover_header")
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_MAIN)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    components::character_companion(ui, status_tone, 20.0);
                    ui.label(
                        egui::RichText::new("SkyPilot")
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    let (dot_rect, _) =
                        ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot_rect.center(), 3.5, status_tone.color());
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
                        } else if components::secondary_button(ui, "Stop", true).clicked() {
                            let _ = self.cmd_tx.send(UiCommand::StopBrain);
                        }
                    });
                });
            });

        // FreeFall PopoverView footer: pinned navigation links separated by a hairline.
        egui::TopBottomPanel::bottom("popover_footer")
            .frame(
                egui::Frame::new()
                    .fill(theme::SURFACE_MAIN)
                    .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    for (tab, label) in [
                        (AppTab::Session, "Ask"),
                        (AppTab::History, "Activity"),
                        (AppTab::Settings, "Settings"),
                        (AppTab::Onboarding, "Safety"),
                    ] {
                        let selected = self.tab == tab;
                        let text = if selected {
                            egui::RichText::new(label)
                                .small()
                                .strong()
                                .color(theme::ACCENT_PRIMARY)
                        } else {
                            egui::RichText::new(label)
                                .small()
                                .color(theme::TEXT_SECONDARY)
                        };
                        if ui.selectable_label(selected, text).clicked() {
                            self.tab = tab;
                        }
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(note) = &self.brain_note {
                ui.label(egui::RichText::new(note).small().color(theme::TEXT_SECONDARY));
            }
            if let Some(banner) = &self.status_banner {
                components::banner(ui, "Status", banner, components::StatusTone::Working);
                ui.add_space(theme::SPACE_SM);
            }

            match self.tab {
                AppTab::Session => {
                    ui.add_space(theme::SPACE_XS);
                    if matches!(
                        self.brain_status,
                        BrainStatus::RunningTask | BrainStatus::Cancelling | BrainStatus::Stopping
                    ) {
                        components::card(ui, |ui| {
                            let heading = match self.brain_status {
                                BrainStatus::Cancelling => "Cancelling...",
                                BrainStatus::Stopping => "Stopping...",
                                _ => "Now",
                            };
                            ui.label(
                                egui::RichText::new(heading)
                                    .small()
                                    .strong()
                                    .color(theme::ACCENT_PRIMARY),
                            );
                            if let Some(active) = &self.active_task_prompt {
                                ui.label(egui::RichText::new(active).color(theme::TEXT_PRIMARY));
                            }
                            ui.add_space(theme::SPACE_SM);
                            if let Some(last) = self.history.last() {
                                ui.label(
                                    egui::RichText::new(last)
                                        .small()
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(theme::SPACE_SM);
                            }
                            let can_cancel = self.brain_status == BrainStatus::RunningTask;
                            if components::secondary_button(ui, "Stop (Esc ×2)", can_cancel)
                                .clicked()
                            {
                                self.cancel_task_from_ui();
                            }
                        });
                    } else {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.prompt_input)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("Ask SkyPilot..."),
                        );
                        ui.add_space(theme::SPACE_SM);
                        // Compact segmented mode row matching FreeFall PopoverView
                        egui::Frame::new()
                            .fill(theme::SURFACE_ELEVATED)
                            .corner_radius(egui::CornerRadius::same(theme::RADIUS_MD))
                            .inner_margin(egui::Margin::same(3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for mode in ["background", "guide", "dry-run", "drive"] {
                                        let active = self.selected_mode == mode;
                                        let label = if active {
                                            egui::RichText::new(mode)
                                                .small()
                                                .strong()
                                                .color(theme::TEXT_PRIMARY)
                                        } else {
                                            egui::RichText::new(mode)
                                                .small()
                                                .color(theme::TEXT_SECONDARY)
                                        };
                                        if ui.selectable_label(active, label).clicked() {
                                            self.selected_mode = mode.to_string();
                                        }
                                    }
                                });
                            });
                        ui.add_space(theme::SPACE_SM);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.private_mode, "Private");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let can_send = self.can_submit_task();
                                if components::primary_button(ui, "Run", can_send).clicked() {
                                    self.submit_task_from_ui();
                                }
                            });
                        });
                    }
                    ui.add_space(theme::SPACE_SM);
                    ui.separator();
                    ui.add_space(theme::SPACE_XS);
                    ui.label(
                        egui::RichText::new("Recent")
                            .small()
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    if self.history.is_empty() {
                        ui.label(
                            egui::RichText::new("No tasks yet. Press Esc twice to stop a running task.")
                                .small()
                                .color(theme::SEMANTIC_MUTED),
                        );
                    } else {
                        for entry in self.history.iter().rev().take(5) {
                            ui.label(
                                egui::RichText::new(entry)
                                    .small()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                    }
                }
                AppTab::History => {
                    components::card(ui, |ui| {
                        ui.label(egui::RichText::new("Activity").heading().color(theme::TEXT_PRIMARY));
                        ui.label(
                            egui::RichText::new("Chronological record of tasks and Brain events.")
                                .small()
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(theme::SPACE_SM);
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if self.history.is_empty() {
                                components::banner(
                                    ui,
                                    "No activity yet",
                                    "Run a task from New Task to see live steps and outcomes here.",
                                    components::StatusTone::Disconnected,
                                );
                            } else {
                                for item in &self.history {
                                    ui.label(egui::RichText::new(item).color(theme::TEXT_PRIMARY));
                                    ui.add_space(theme::SPACE_XS);
                                }
                            }
                        });
                    });
                }
                AppTab::Settings => {
                    components::card(ui, |ui| {
                        ui.label(egui::RichText::new("Settings").heading().color(theme::TEXT_PRIMARY));
                        ui.add_space(theme::SPACE_SM);
                        ui.label(egui::RichText::new("Connection").strong().color(theme::ACCENT_PRIMARY));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Brain WebSocket:").color(theme::TEXT_SECONDARY));
                            ui.text_edit_singleline(&mut self.settings.brain_addr);
                        });
                        ui.add_space(theme::SPACE_SM);
                        ui.label(egui::RichText::new("Privacy & Window").strong().color(theme::ACCENT_PRIMARY));
                        ui.checkbox(&mut self.settings.private_by_default, "Private mode by default");
                        ui.checkbox(
                            &mut self.settings.minimize_to_tray_on_close,
                            "Minimize to tray on window close",
                        );
                        ui.checkbox(&mut self.settings.overlay_enabled, "Show floating companion");
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Default mode:").color(theme::TEXT_SECONDARY));
                            egui::ComboBox::from_id_salt("default_mode_select")
                                .selected_text(&self.settings.default_mode)
                                .show_ui(ui, |ui| {
                                    for m in ["background", "guide", "dry-run", "drive"] {
                                        ui.selectable_value(
                                            &mut self.settings.default_mode,
                                            m.to_string(),
                                            m,
                                        );
                                    }
                                });
                        });
                        ui.add_space(theme::SPACE_MD);
                        if components::primary_button(ui, "Save Settings", true).clicked() {
                            match self.settings.save() {
                                Ok(()) => {
                                    self.private_mode = self.settings.private_by_default;
                                    self.selected_mode = self.settings.default_mode.clone();
                                    self.status_banner = Some("Settings saved.".into());
                                }
                                Err(e) => self.status_banner = Some(format!("Save failed: {e}")),
                            }
                        }
                    });
                }
                AppTab::Onboarding => {
                    components::card(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Setup & Safety")
                                .heading()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(theme::SPACE_SM);
                        components::banner(
                            ui,
                            "1. Local Brain Connection",
                            "SkyPilot connects to the local Python Brain over loopback (ws://127.0.0.1:8765) with owner-token authentication.",
                            components::StatusTone::Working,
                        );
                        ui.add_space(theme::SPACE_SM);
                        components::banner(
                            ui,
                            "2. Safety & Privacy",
                            "SafetyGate and FrameGuard require explicit confirmation for sensitive actions and protect private windows.",
                            components::StatusTone::Success,
                        );
                        ui.add_space(theme::SPACE_SM);
                        components::banner(
                            ui,
                            "3. Emergency Stop",
                            "Press Esc twice at any time to immediately stop the active task and detach.",
                            components::StatusTone::Warning,
                        );
                        ui.add_space(theme::SPACE_MD);
                        if components::primary_button(ui, "Complete Onboarding", true).clicked() {
                            self.settings.onboarding_complete = true;
                            let _ = self.settings.save();
                            self.tab = AppTab::Session;
                        }
                    });
                }
            }
        });

        if let Some(consent) = self.pending_consent.clone() {
            egui::Window::new(&consent.title)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&consent.details);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let enabled = !self.consent_submitted;
                        if ui.add_enabled(enabled, egui::Button::new("Deny")).clicked() {
                            self.respond_consent_from_ui(false);
                        }
                        if ui.add_enabled(enabled, egui::Button::new("Approve")).clicked() {
                            self.respond_consent_from_ui(true);
                        }
                        if self.consent_submitted {
                            ui.small("Awaiting resolution...");
                        }
                    });
                });
        }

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
            .with_inner_size([360.0, 520.0])
            .with_min_inner_size([340.0, 380.0])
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
