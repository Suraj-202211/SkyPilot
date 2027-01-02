//! Six-step first-run onboarding experience for SkyPilot (Rust + egui).
//!
//! Completely separate from the floating command panel: once the user clicks
//! "Launch SkyPilot" on Step 6, `settings.onboarding_complete` is persisted
//! and the app transitions to the existing `620 × 118` top-center bar.

use crate::components::{self, StatusTone};
use crate::contracts::{BrainStatus, ConsentPrompt, UiCommand};
use crate::state::DesktopSettings;
use crate::theme;
use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Stroke};
use std::sync::mpsc::Sender;

pub const ONBOARDING_WIDTH: f32 = 700.0;
pub const ONBOARDING_HEIGHT: f32 = 540.0;

pub const STEP_COUNT: u8 = 6;

const STEP_LABELS: [&str; 6] = [
    "Welcome",
    "Preview",
    "Connect",
    "Privacy",
    "First Task",
    "Ready",
];

#[derive(Default)]
pub struct OnboardingState {
    pub step: u8,
    pub show_learn_more: bool,
    pub demo_stage: u8,
    pub first_task_draft: String,
}

impl OnboardingState {
    pub fn next(&mut self) {
        if self.step + 1 < STEP_COUNT {
            self.step += 1;
        }
    }

    pub fn back(&mut self) {
        if self.step > 0 {
            self.step -= 1;
        }
    }
}

pub enum OnboardingOutcome {
    Stay,
    Complete,
}

#[allow(clippy::too_many_arguments)]
pub fn render_onboarding(
    ctx: &egui::Context,
    ob: &mut OnboardingState,
    settings: &mut DesktopSettings,
    brain_status: BrainStatus,
    brain_note: Option<&str>,
    pending_consent: Option<&ConsentPrompt>,
    consent_submitted: bool,
    cmd_tx: &Sender<UiCommand>,
    on_consent: &mut dyn FnMut(bool),
    on_submit_first_task: &mut dyn FnMut(&str) -> bool,
) -> OnboardingOutcome {
    let mut outcome = OnboardingOutcome::Stay;

    egui::CentralPanel::default()
        .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::same(2)))
        .show(ctx, |ui| {
            components::panel_frame(theme::BORDER_SUBTLE).show(ui, |ui| {
                // Draggable top bar with brand + 6-step progress + close
                let header = ui.horizontal(|ui| {
                    components::paper_plane_icon(ui, 18.0, Color32::from_rgb(0x2F, 0x80, 0xFF));
                    ui.label(RichText::new("SkyPilot").strong().color(theme::TEXT_PRIMARY));
                    ui.add_space(theme::SPACE_MD);

                    for (idx, label) in STEP_LABELS.iter().enumerate() {
                        let i = idx as u8;
                        let active = i == ob.step;
                        let done = i < ob.step;
                        let dot_color = if active {
                            theme::ACCENT_PRIMARY
                        } else if done {
                            theme::SEMANTIC_SUCCESS
                        } else {
                            theme::BORDER_SUBTLE
                        };
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), if active { 4.0 } else { 3.0 }, dot_color);
                        if active {
                            ui.label(RichText::new(*label).small().strong().color(theme::TEXT_PRIMARY));
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("×").color(theme::TEXT_SECONDARY)).frame(false))
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.label(
                            RichText::new(format!("Step {} of {}", ob.step + 1, STEP_COUNT))
                                .small()
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                });
                if header.response.interact(egui::Sense::drag()).drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                ui.add_space(theme::SPACE_SM);
                ui.separator();
                ui.add_space(theme::SPACE_MD);

                // Main content area
                let content_h = (ui.available_height() - 48.0).max(200.0);
                egui::ScrollArea::vertical()
                    .max_height(content_h)
                    .show(ui, |ui| match ob.step {
                        0 => render_welcome(ui, ob),
                        1 => render_demo(ui, ob),
                        2 => render_connect(ui, settings, brain_status, brain_note, cmd_tx),
                        3 => render_privacy(ui, settings),
                        4 => render_first_task(
                            ui,
                            ob,
                            brain_status,
                            brain_note,
                            pending_consent,
                            consent_submitted,
                            on_consent,
                            on_submit_first_task,
                        ),
                        _ => render_ready(ui),
                    });

                ui.add_space(theme::SPACE_SM);
                ui.separator();
                ui.add_space(theme::SPACE_SM);

                // Footer navigation
                ui.horizontal(|ui| {
                    if ob.step > 0 && components::secondary_button(ui, "Back", true).clicked() {
                        ob.back();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        match ob.step {
                            0 => {
                                if components::primary_button(ui, "Get Started", true).clicked() {
                                    ob.next();
                                }
                                if components::secondary_button(
                                    ui,
                                    if ob.show_learn_more { "Hide Details" } else { "Learn More" },
                                    true,
                                )
                                .clicked()
                                {
                                    ob.show_learn_more = !ob.show_learn_more;
                                }
                            }
                            1 => {
                                if components::primary_button(ui, "Continue", true).clicked() {
                                    ob.next();
                                }
                                if components::secondary_button(ui, "Skip", true).clicked() {
                                    ob.next();
                                }
                            }
                            5 => {
                                if components::primary_button(ui, "Launch SkyPilot", true).clicked() {
                                    outcome = OnboardingOutcome::Complete;
                                }
                            }
                            _ => {
                                if components::primary_button(ui, "Continue", true).clicked() {
                                    ob.next();
                                }
                            }
                        }
                    });
                });
            });
        });

    outcome
}

fn render_welcome(ui: &mut egui::Ui, ob: &OnboardingState) {
    ui.vertical_centered(|ui| {
        // Minimal vector desktop illustration
        let (rect, _) = ui.allocate_exact_size(egui::vec2(180.0, 96.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(
            rect.shrink2(egui::vec2(18.0, 8.0)),
            CornerRadius::same(10),
            Color32::from_rgb(0x0A, 0x13, 0x24),
        );
        p.rect_stroke(
            rect.shrink2(egui::vec2(18.0, 8.0)),
            CornerRadius::same(10),
            Stroke::new(1.5_f32, Color32::from_rgb(0x2F, 0x80, 0xFF)),
            egui::StrokeKind::Outside,
        );
        // Inner floating command bar silhouette inside monitor
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.top() + 30.0),
            egui::vec2(96.0, 18.0),
        );
        p.rect_filled(bar, CornerRadius::same(9), Color32::from_rgb(0x16, 0x26, 0x42));
        p.circle_filled(egui::pos2(bar.left() + 10.0, bar.center().y), 3.0, theme::ACCENT_PRIMARY);
        // Stand
        p.rect_filled(
            egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.bottom() - 4.0), egui::vec2(52.0, 4.0)),
            CornerRadius::same(2),
            theme::BORDER_SUBTLE,
        );

        ui.add_space(theme::SPACE_SM);
        ui.label(RichText::new("Meet your new desktop companion.").size(22.0).strong().color(theme::TEXT_PRIMARY));
        ui.add_space(4.0);
        ui.label(
            RichText::new("SkyPilot lives quietly as a compact floating bar and helps you complete tasks on Windows while keeping you in control.")
                .color(theme::TEXT_SECONDARY),
        );
    });

    ui.add_space(theme::SPACE_MD);
    for (title, body) in [
        ("Understand natural-language instructions", "Type what you want in plain English without memorizing commands."),
        ("Assist with desktop workflows", "Connects to your local Brain to inspect and act only when asked."),
        ("Keep you in control", "Sensitive actions pause for explicit Allow or Deny approval."),
    ] {
        Frame::new()
            .fill(theme::SURFACE_ELEVATED)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(theme::RADIUS_MD))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(RichText::new(title).strong().color(theme::TEXT_PRIMARY));
                ui.label(RichText::new(body).small().color(theme::TEXT_SECONDARY));
            });
        ui.add_space(6.0);
    }

    if ob.show_learn_more {
        ui.add_space(4.0);
        components::banner(
            ui,
            "How SkyPilot works",
            "After setup, SkyPilot shrinks to a single 620 × 118 floating command bar at the top center of your screen. You can drag it anywhere or press Esc twice to stop an active task.",
            StatusTone::Working,
        );
    }
}

fn render_demo(ui: &mut egui::Ui, ob: &mut OnboardingState) {
    components::banner(
        ui,
        "SIMULATED PREVIEW — No real actions are performed",
        "This walkthrough illustrates how SkyPilot plans a task. Your Brain is not started and nothing on your desktop is touched.",
        StatusTone::Warning,
    );
    ui.add_space(theme::SPACE_MD);
    ui.label(RichText::new("See SkyPilot in Action").size(20.0).strong().color(theme::TEXT_PRIMARY));
    ui.add_space(4.0);
    ui.label(RichText::new("Example instruction: \"Open Calculator and keep it ready.\"").color(theme::TEXT_SECONDARY));
    ui.add_space(theme::SPACE_MD);

    let stages = [
        ("1. Instruction received", "SkyPilot parses your natural-language request."),
        ("2. Execution plan created", "Plan: locate Calculator → request approval if needed → launch."),
        ("3. Safety check", "Confirms whether the action requires explicit user consent."),
        ("4. Simulated complete", "In a real session, SkyPilot reports the outcome right in the bar."),
    ];
    for (i, (title, desc)) in stages.iter().enumerate() {
        let active = i as u8 <= ob.demo_stage;
        let tone = if active { StatusTone::Success } else { StatusTone::Disconnected };
        Frame::new()
            .fill(if active { theme::SURFACE_ELEVATED } else { theme::SURFACE_MAIN })
            .stroke(Stroke::new(1.0_f32, if active { tone.color() } else { theme::BORDER_SUBTLE }))
            .corner_radius(CornerRadius::same(theme::RADIUS_MD))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    components::status_dot(ui, tone);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(*title).strong().color(if active { theme::TEXT_PRIMARY } else { theme::TEXT_SECONDARY }));
                        ui.label(RichText::new(*desc).small().color(theme::TEXT_SECONDARY));
                    });
                });
            });
        ui.add_space(6.0);
    }

    ui.add_space(theme::SPACE_SM);
    ui.horizontal(|ui| {
        if components::primary_button(ui, "Next Stage", ob.demo_stage < 3).clicked() {
            ob.demo_stage = (ob.demo_stage + 1).min(3);
        }
        if components::secondary_button(ui, "Replay", true).clicked() {
            ob.demo_stage = 0;
        }
    });
}

fn render_connect(
    ui: &mut egui::Ui,
    settings: &mut DesktopSettings,
    brain_status: BrainStatus,
    brain_note: Option<&str>,
    cmd_tx: &Sender<UiCommand>,
) {
    ui.label(RichText::new("Connect Your AI Provider").size(20.0).strong().color(theme::TEXT_PRIMARY));
    ui.add_space(4.0);
    ui.label(
        RichText::new("AI provider & API-key storage is not yet implemented in this desktop build. You can configure providers later once that backend flow is available.")
            .color(theme::TEXT_SECONDARY),
    );
    ui.add_space(theme::SPACE_MD);

    components::banner(
        ui,
        "No API keys are collected here",
        "SkyPilot will never ask for and silently discard an API key. Below is the existing local Brain WebSocket connection used by the desktop client.",
        StatusTone::Working,
    );
    ui.add_space(theme::SPACE_MD);

    Frame::new()
        .fill(theme::SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.label(RichText::new("Brain WebSocket endpoint").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);
            ui.text_edit_singleline(&mut settings.brain_addr);
            ui.add_space(theme::SPACE_SM);

            let (label, tone) = match brain_status {
                BrainStatus::Ready => ("Connected", StatusTone::Success),
                BrainStatus::Failed => ("Error", StatusTone::Error),
                BrainStatus::Stopped => ("Disconnected", StatusTone::Disconnected),
                _ => ("Connecting...", StatusTone::Working),
            };
            ui.horizontal(|ui| {
                components::status_dot(ui, tone);
                ui.label(RichText::new(label).small().color(tone.color()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if matches!(brain_status, BrainStatus::Stopped | BrainStatus::Failed) {
                        if components::secondary_button(ui, "Test Connection", true).clicked() {
                            let _ = cmd_tx.send(UiCommand::StartBrain {
                                brain_addr: settings.brain_addr.clone(),
                            });
                        }
                    }
                });
            });
            if let Some(note) = brain_note {
                ui.add_space(4.0);
                ui.label(RichText::new(note).small().color(theme::TEXT_SECONDARY));
            }
        });
}

fn render_privacy(ui: &mut egui::Ui, settings: &mut DesktopSettings) {
    ui.label(RichText::new("Privacy and Permissions").size(20.0).strong().color(theme::TEXT_PRIMARY));
    ui.add_space(4.0);
    ui.label(
        RichText::new("You decide what SkyPilot can see and do. Permissions are never assumed or granted automatically.")
            .color(theme::TEXT_SECONDARY),
    );
    ui.add_space(theme::SPACE_MD);

    Frame::new()
        .fill(theme::SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.checkbox(&mut settings.private_by_default, "Enable Private mode by default");
            ui.label(
                RichText::new("Private mode tells SkyPilot to treat sensitive windows conservatively.")
                    .small()
                    .color(theme::TEXT_SECONDARY),
            );
        });
    ui.add_space(theme::SPACE_SM);

    for (title, desc) in [
        ("Explicit approval for actions", "When a task requires consent, SkyPilot pauses and shows Allow / Deny controls."),
        ("Emergency stop", "Press Esc twice at any time to immediately cancel an active task."),
        ("Local control", "Your desktop settings are saved locally in ~/.freefall/desktop-settings.json."),
    ] {
        Frame::new()
            .fill(theme::SURFACE_MAIN)
            .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(theme::RADIUS_MD))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.label(RichText::new(title).strong().color(theme::TEXT_PRIMARY));
                ui.label(RichText::new(desc).small().color(theme::TEXT_SECONDARY));
            });
        ui.add_space(6.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_first_task(
    ui: &mut egui::Ui,
    ob: &mut OnboardingState,
    brain_status: BrainStatus,
    brain_note: Option<&str>,
    pending_consent: Option<&ConsentPrompt>,
    consent_submitted: bool,
    on_consent: &mut dyn FnMut(bool),
    on_submit_first_task: &mut dyn FnMut(&str) -> bool,
) {
    ui.label(RichText::new("Your First Task").size(20.0).strong().color(theme::TEXT_PRIMARY));
    ui.add_space(4.0);
    ui.label(
        RichText::new("Try a harmless instruction once your Brain backend is connected. You can also continue without running a task.")
            .color(theme::TEXT_SECONDARY),
    );
    ui.add_space(theme::SPACE_MD);

    if let Some(consent) = pending_consent {
        components::banner(ui, &consent.title, &consent.details, StatusTone::Warning);
        ui.add_space(theme::SPACE_SM);
        ui.horizontal(|ui| {
            let enabled = !consent_submitted;
            if components::primary_button(ui, "Allow", enabled).clicked() {
                on_consent(true);
            }
            if components::secondary_button(ui, "Deny", enabled).clicked() {
                on_consent(false);
            }
            if consent_submitted {
                ui.label(RichText::new("Awaiting resolution...").small().color(theme::TEXT_SECONDARY));
            }
        });
        return;
    }

    let connected = brain_status == BrainStatus::Ready;
    if !connected {
        components::banner(
            ui,
            "Backend not connected",
            brain_note.unwrap_or("Start the local Brain backend to run a real task, or click Continue to finish setup."),
            StatusTone::Disconnected,
        );
        ui.add_space(theme::SPACE_SM);
    }

    Frame::new()
        .fill(theme::SURFACE_ELEVATED)
        .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(theme::RADIUS_MD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut ob.first_task_draft)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Describe a harmless test task..."),
            );
            ui.add_space(theme::SPACE_SM);
            ui.horizontal(|ui| {
                let can_run = connected && !ob.first_task_draft.trim().is_empty();
                if components::primary_button(ui, "Run Task", can_run).clicked() {
                    let prompt = ob.first_task_draft.clone();
                    if on_submit_first_task(&prompt) {
                        ob.first_task_draft.clear();
                    }
                }
            });
        });
}

fn render_ready(ui: &mut egui::Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(theme::SPACE_MD);
        components::paper_plane_icon(ui, 44.0, Color32::from_rgb(0x2F, 0x80, 0xFF));
        ui.add_space(theme::SPACE_MD);
        ui.label(RichText::new("You're ready to fly.").size(24.0).strong().color(theme::TEXT_PRIMARY));
        ui.add_space(theme::SPACE_SM);
        ui.label(
            RichText::new("Click Launch SkyPilot to save your setup and open the compact floating command bar.")
                .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(theme::SPACE_MD);
        components::banner(
            ui,
            "Onboarding complete only when you launch",
            "Closing this window before clicking Launch SkyPilot keeps setup incomplete for your next launch.",
            StatusTone::Success,
        );
    });
}
