# Quickstart: checking Source Fixes

Output of builds and tests to files; read only the result. Values: [data-model.md](data-model.md).

## 1. Automatic, both systems (no window)

```text
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
cd viewer && npm ci && npx tsc && node --test      # dist unchanged after tsc
```

Every requirement has a test that fails without its fix; research.md names it under each item. SC-002, SC-003 and SC-005 are met here.

## 2. Linux PC, by the agent over SSH

- PipeWire restarted 10 times in one recording with System, an app and an input: each sound back within 10 s, in time (FR-002, SC-001).
- A null source of each class (`Audio/Source/Virtual`, `Audio/Duplex`) with a tone, **another input being the default**: the tone is recorded (FR-013).
- **Browse…** with the portal, with zenity or kdialog only, and with none (FR-015).
- A picture and a text copied just before quitting, X11 and Wayland, read by another program (FR-022).

## 3. Windows, without the maintainer

- An encoder made slow at 4K60: memory of the waiting pictures under 200 MB; 60 s at 1080p60 and 4K60 with the normal encoders against the build of `main` (SC-004).
- How late a recording's and a live's first frame comes (research R17): read from the log.
- One vulnerable version put back in a copy: `cargo deny check advisories` fails (SC-007).

## 4. Windows, foreground, in one session with the maintainer's go

- **First, before any code of FR-011**: the 60 Hz measurement of research R12 on today's build. If the fault is not there, FR-011 is dropped.
- With FR-011 built: old and new alternated, and the preview's medians of SC-006, also while recording.
- A window recorded by our own capture with another in front, the interval switched off (FR-010).
- The page in Chrome and Firefox with the server's places filled, then freed (FR-003, FR-004).

## Listed as not tried (FR-026)

Windows before 11 24H2; an option refused by Windows; a portal with several streams; a sound device with wrong times or refusing exclusive mode; real routers that
answer only when asked directly, or refuse a renewal.
