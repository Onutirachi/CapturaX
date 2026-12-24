# Measurements: Code Structure

The regression pass (SC-001) and the measurements (SC-002), per system: `main` at `8a2fa9d` and the
branch built side by side, the same settings file copied into each (quickstart §3).

## Linux (CachyOS, KDE Plasma Wayland, RTX 3050, the card in the PC)

### Builds (T046)

- 2026-12-24: `main` at `8a2fa9d` in a worktree (`~/Projetos/CapturaX-main`) and the branch at
  `b21ab80` (`~/Projetos/CapturaX`), `cargo build --release -p capturax` one after the other with
  the same target folder (the dependencies built once; each workspace crate built for each path),
  2 min 8 s and 2 min 9 s, no warning. The binaries copied to `~/capx/sbs/main/` and
  `~/capx/sbs/branch/`, each run with its own `capturax.toml` copied from one base file
  (`~/capx/sbs/base.toml`, the settings of the earlier Linux runs: the card at 1920x1080@60,
  presentation Lowest latency, the recording of the preview's device with System and the card's
  input, the live's source the portal screen).
