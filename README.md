# SkyPilot

**Windows Desktop AI Agent** — a dark-first Rust/egui desktop application built on top of the FreeFall Brain and safety architecture.

---

## Overview

SkyPilot provides a native Windows desktop interface for running AI-assisted desktop tasks locally while keeping strict safety, privacy, and human-in-the-loop confirmation boundaries.

- **Desktop UI (`freefall/clients/desktop`):** Built with Rust, `eframe`/`egui`, and `tray-icon` using a custom dark-first design system.
- **Local Python Brain (`freefall/src/freefall`):** Handles planning, safety gating (`SafetyGate`), and action execution over a loopback WebSocket (`ws://127.0.0.1:8765`) secured with per-session owner-token authentication.

---

## Features

- **Windows Desktop Application:** Companion-first interface (`Companion`, `Activity`, `Settings`, `Setup & Safety`) centered around the live SkyPilot Orb and tactile mode chips.
- **Task Execution Modes:** `background`, `guide`, `dry-run`, and `drive` modes, plus Private mode toggle.
- **Activity & History:** Chronological record of submitted tasks and Brain events.
- **Safety & Privacy Controls:** Explicit confirmation prompts for sensitive actions, `FrameGuard` privacy boundaries, and local control-channel token authentication.
- **Floating Companion:** Compact always-on-top overlay showing live Brain/task status (`Ready`, `Working`, `Stopping`, `Error`, `Idle`) with `Hide` and `Open` controls.
- **Emergency Stop:** Press `Esc` twice at any time to immediately stop the active task and detach.

---

## Installation & Build (Windows)

### Prerequisites
- **Rust** (1.85+ / `stable-x86_64-pc-windows-msvc`)
- **Python 3.12** (with `freefall/.venv312` configured)

### Build & Run
```powershell
cargo build --manifest-path freefall/clients/Cargo.toml -p freefall-desktop --locked
.\freefall\clients\target\debug\freefall-desktop.exe
```

---

## Architecture

- **`freefall/clients/desktop/`** — Windows desktop GUI (`main.rs`, `theme.rs`, `components.rs`), worker lifecycle (`worker.rs`), tray integration (`tray.rs`), settings persistence (`state.rs`), and UI/core contracts (`contracts.rs`).
- **`freefall/clients/core/`** — Shared Rust client, WebSocket transport, owner-token handshake, and key-normalization/planning (`plan.rs`, `session.rs`).
- **`freefall/clients/windows/`** — Windows UIA, capture, and input/monitor backends.
- **`freefall/src/freefall/`** — Python Brain, safety gate, and local server.

---

## Development Status & Limitations

- **Verified:** `freefall-desktop` (17/17 tests), `freefall-client-core` (134/134 tests), `freefall-protocol` (9/9 tests), `freefall-gate` (17/17 tests, 3 ignored), `freefall-lines` (28/28 tests), and Python security/safety suites (`test_control_token.py`, `test_no_table_click_asks.py`, `test_gate_terminal_submit_keys.py`, `test_decider_malformed_reply.py`).
- **Known Limitations:**
  - Interactive Windows GUI runtime acceptance screenshots are pending.
  - `freefall-linux` has 1 upstream `atspi_dbus.rs` source-text assertion failure (`atspi::tests::names_are_read_one_at_a_time_and_only_as_far_as_needed`).

---

## Testing

```powershell
# Desktop unit & lifecycle tests
cargo test --manifest-path freefall/clients/Cargo.toml -p freefall-desktop --locked

# Core client & protocol tests
cargo test --manifest-path freefall/clients/Cargo.toml -p freefall-client-core -p freefall-protocol --locked
```

---

## License & Acknowledgements

- Licensed under the [MIT License](LICENSE).
- Built on the [FreeFall](https://github.com/walidboulanouar/freefall) project (`walidboulanouar/freefall`). SkyPilot is an independent Windows desktop project and is not an official FreeFall release.
