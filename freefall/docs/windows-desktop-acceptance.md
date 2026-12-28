# SkyPilot — Windows Desktop Acceptance Checklist (W4.7)

- **Baseline Commit**: `1f002b4324009c5ab8632d7c0649e4be8cd14788`
- **Environment**: Windows 11, Python 3.12.10 (`.venv312`), Rust `freefall-desktop`

| # | Test Name | Command / Action | Expected Result | Actual Result | Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | Rust build & unit tests | `cargo check -p freefall-desktop -p freefall-windows && cargo test -p freefall-desktop` | 0 errors; 11/11 unit tests pass | 0 errors; 11/11 passed | **PASS** |
| 2 | GUI & overlay launch | `cargo run -p freefall-desktop` | Main window (`640×440`) and floating overlay (`320×110`) appear | — | **NOT TESTED** |
| 3 | Tray & close-to-tray | Close main window; click tray `Show FreeFall` / `Toggle Overlay` / `Exit FreeFall` | Close minimizes to tray; `Show` restores; `Toggle Overlay` hides/shows; `Exit` closes both windows | — | **NOT TESTED** |
| 4 | Live Brain handshake (`desktop`) | Start `.\.venv312\Scripts\python.exe -m freefall.cli serve --host 127.0.0.1 --port 8765`, then click `Start Brain` in `freefall-desktop` | Transitions `Stopped -> Starting -> Connecting -> Authenticating -> Ready` | — | **NOT TESTED** |
| 5 | External Brain ownership | Exit `freefall-desktop` after connecting to externally started Brain | External Python Brain remains running | Verified with `freefall-windows --fake`; `freefall-desktop` pending | **PARTIAL** |
| 6 | Live task & cancellation | Submit harmless task from overlay; test `Cancel` | `TaskState` updates (`Queued -> Submitted -> Running -> Completed/Cancelled`), logs stream | — | **NOT TESTED** |
| 7 | Live Drive-mode consent | Submit `drive` task; test `Deny` and `Approve`; hide/reopen overlay while pending | Pending consent persists while hidden; `Deny`/`Approve` resolves authoritatively | — | **NOT TESTED** |
| 8 | Multi-monitor, DPI & focus | Test at 100%/125%/150%/200% DPI and across monitors | No clipped text, no focus stealing, position restores/clamps | — | **NOT TESTED** |
