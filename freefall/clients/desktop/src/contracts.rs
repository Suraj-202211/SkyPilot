//! Typed command and event contracts between the `egui` desktop UI and the
//! Rust desktop core.

use serde::{Deserialize, Serialize};

pub const BOUNDED_QUEUE_CAP: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppTab {
    Session,
    History,
    Settings,
    Onboarding,
}

/// Explicit W3 connection & task lifecycle states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrainStatus {
    Stopped,
    Starting,
    Connecting,
    Authenticating,
    Ready,
    RunningTask,
    Cancelling,
    Stopping,
    Failed,
}

/// Explicit W3.4 task state machine.
/// `Uncertain` is terminal for automatic retries: never auto-transition `Uncertain` -> `Queued`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskState {
    Queued,
    Submitted,
    Running,
    Cancelling,
    Cancelled,
    Completed,
    Failed,
    Uncertain,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentPrompt {
    pub id: String,
    pub title: String,
    pub details: String,
    pub mode: String,
}

/// Commands sent from the UI to the Rust desktop core.
#[derive(Debug, Clone)]
pub enum UiCommand {
    StartBrain { brain_addr: String },
    StopBrain,
    SubmitTask { prompt: String, mode: String, private: bool },
    CancelTask,
    RespondConsent { id: String, approved: bool },
    Shutdown,
}

/// Events sent from the Rust desktop core back to the UI.
#[derive(Debug, Clone)]
pub enum CoreEvent {
    BrainStatusChanged(BrainStatus, Option<String>),
    TaskStateChanged {
        task_id: u64,
        state: TaskState,
        note: Option<String>,
    },
    TaskLog(String),
    ConsentRequested(ConsentPrompt),
    ConsentResolved { id: String, approved: bool },
    TaskFinished { ok: bool, summary: String },
}
