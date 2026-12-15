# Quickstart: Hardening checks

Build: `cargo build --release`. Logs: the app's log file (Settings → About → Open log folder).

## Automated

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
(Windows and, over SSH, CachyOS).

## Probes (agent)

| Probe | Where | Pass |
|---|---|---|
| Torn frames (FR-005) | `target/h-torn/` | 60 s at 144 fps, no frame with two gray levels |
| Window minimized at start (FR-010) | `target/h-min/` | frames within 2 s of the restore |
| AQ cost (FR-016) | `target/h-aq/` | 2160p60 in real time with AQ; size within 5% |
| Device lost (FR-006) | Win + Ctrl + Shift + B during a screen and a window recording | `screens: … back` within 5 s; the file plays through |

## Manual (maintainer)

1. **Card signal (US1)**: preview the PS5, start a recording; pull the HDMI at the card for 10 s;
   **No signal** within 3 s; plug back: the picture within 6 s; the recording plays through.
   Turn the console off and on: the same.
2. **Cursor (US2)**: record a window; move the mouse over it while another app is in front: no
   pointer in the file; click the window: the pointer shows.
3. **Screens on (US3)**: Windows screen-off at 1 minute; preview 3 minutes without input: the
   screen stays on; hide the preview: it turns off.
4. **Audio (US4)**: record with System and an app; the log shows no `cut` line in normal use.
5. **Portal (US5, CachyOS)**: pick a window, close it, record: the picker opens once.
