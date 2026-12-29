//! Shared SkyPilot desktop backend library (`contracts`, `state`, `worker`).
//!
//! Exposes the existing desktop worker without duplicating execution logic so
//! both the `egui` binary and the W8 Tauri 2 frontend share one implementation.

pub mod contracts;
pub mod state;
pub mod worker;
