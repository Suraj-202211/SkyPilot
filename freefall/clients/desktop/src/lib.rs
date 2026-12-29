//! Shared SkyPilot desktop backend library (`contracts`, `state`, `worker`).
//!
//! Exposes the desktop worker, contracts, and persisted settings as a library
//! target alongside the `freefall-desktop` binary.

pub mod contracts;
pub mod state;
pub mod worker;
