# CapturaX — Agent Guide

CapturaX is a desktop app (Windows and Linux) to watch and hear capture cards with the lowest
possible latency, capture screens and windows, take screenshots, record, and stream to friends
by link. Read [the constitution](.specify/memory/constitution.md) before doing anything: it
defines the principles, scope and workflow, and it overrides this guide.

## Status

Early rewrite. The application shell (spec `20261104-112852-app-shell`) is built: window,
settings, tray, autostart, single instance and a test video. The device preview (spec
`20261106-170507-device-preview`) is built: capture cards and webcams in their
native mode, with device notices and the Linux NVIDIA performance request. The preview audio
(spec `20261113-103922-preview-audio`) is built: the paired input on a chosen output with
volume and mute, WASAPI on Windows (with exclusive mode) and PipeWire on Linux. Screenshots
(spec `20261121-134830-screenshot`) are built: PNG to a folder and the clipboard, outline flash
and capture sound, and the global hotkey framework (Ctrl+Shift+F8, Hotkeys and Folders categories).
The preview extras (spec `20261123-213544-preview-extras`) are built: ambient light with its
intensity, hiding the preview (video and audio, device released, kept across restarts), and info
bubbles that can be dragged to any corner and pinned. Recording (spec `20261126-171330-recording`)
is built and accepted: the Record panel (devices, Windows screens and windows, the
Linux portal; System and per-app audio tracks through process loopback and PipeWire; Quality),
crash-safe fragmented MP4 copied to plain MP4, the Record and recording screenshot keys (shared
keys), and the tray and taskbar status. The direct link live (spec
`20261210-141616-direct-link`) is built, its last measurements and acceptance pending: the Stream
panel (Source, Audio, Quality, Access), the PC's own hardened server and viewer page (`viewer/`,
TypeScript, its compiled `dist` committed), UPnP, STUN and IPv6 links, password and viewer limit,
Apply during a live, the Live and live screenshot keys, and the tray and taskbar status.
Build and run instructions are in the [README](README.md). The previous version lives in the
[CapturaX-old](https://github.com/Onutirachi/CapturaX-old) repository and is reference only.

## Starting a session

1. Read the constitution. Features are listed with IDs in [docs/product.md](docs/product.md)
   and the order of specs is in [docs/roadmap.md](docs/roadmap.md); open them when the task
   needs them.
2. Find the spec you are working on in `specs/<timestamp>-<slug>/` (the branch name
   `feat/<timestamp>-<slug>` points to it).
3. Read its `handoff.md` first, then `spec.md`, `plan.md` and `tasks.md` as needed. Do not read
   other specs unless the handoff says so.
4. At the end of the session, update `handoff.md` (template:
   `.specify/templates/handoff-template.md`).

## Rules that are easy to break

- **No code before the spec is approved** by the maintainer. Ask for explicit confirmation
  before writing any implementation code.
- **Never commit without the maintainer validating the change**, and **never push** unless
  asked. Show what changed and wait.
- Conventional Commits. **No `Co-Authored-By` or any AI attribution trailer.**
- Everything in the repository is in English. Talk to the maintainer in the language they
  use (currently Portuguese).
- A correction to an unmerged commit is folded into it (amend or fixup), not added as a new
  "fix" commit and never reverted.
- **Look for a proven solution before making one.** Before choosing a technique (in research.md, or
  for a fix that needs one), search the web and read how similar open source programs solve it
  (OBS Studio, Chromium, Firefox, FFmpeg, GStreamer, Sunshine and others close to the problem), and
  the system's own API for it. Prefer a tested technique to one of our own; write in research.md what
  each does, with the source, and why ours differs when it does. Read for the technique: copy code
  only when its license fits GPL-3.0-only. Not for small, obvious changes. A review of existing code
  does the same with the techniques already in use: is ours correct, and is there a more robust one?
- If a decision changes during implementation, update the spec before the code.
- Experiments stay on their own branch; their code is not merged unless a spec adopts it.

## Spec workflow (Spec Kit)

| Step | Skill | Output |
|---|---|---|
| Create the spec and its branch | `/speckit-specify` | `spec.md`, branch `feat/<timestamp>-<slug>` |
| Resolve open questions | `/speckit-clarify` | updated `spec.md` |
| Technical design | `/speckit-plan` | `plan.md` (+ research, data model, contracts) |
| Break into tasks | `/speckit-tasks` | `tasks.md` |
| Check consistency | `/speckit-analyze` | report |
| Implement (only after approval) | `/speckit-implement` | code |

Spec Kit auto-commit hooks are disabled on purpose; commits happen only after validation.
