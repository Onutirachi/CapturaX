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
`20261210-141616-direct-link`) is built and accepted: the Stream
panel (Source, Audio, Quality, Access), the PC's own hardened server and viewer page (`viewer/`,
TypeScript, its compiled `dist` committed), UPnP, STUN and IPv6 links, password and viewer limit,
Apply during a live, the Live and live screenshot keys, and the tray and taskbar status. The
hardening (spec `20261215-012231-hardening`) is built and accepted: No signal on a device whose
frames stop, lost GPU and window captures reopened, the screens kept on, WASAPI timing faults,
per-app sound retried, still and minimized windows, the Linux saved screen choice, and NVENC
adaptive quantization for recordings. The code structure (spec
`20261221-204822-code-structure`) is built and accepted, with no change in behavior: `App`
(`app/src/app.rs`) is a thin router, each feature lives in `app/src/features/<name>/` (pure `logic`,
`io` for its effects, `ui`) and follows `handle(event, &Ctx) -> Vec<Out>`
([contract](specs/20261221-204822-code-structure/contracts/feature.md)), shared services are in
`app/src/services/`, and `app/tests/feature_boundary.rs` guards the boundaries. The reliability
fixes (spec `20261225-232827-reliability`) are built and accepted: a device that fails while listed
and a reset Windows audio device reopen by themselves (**Reconnecting**), a file recording waits up
to 100 ms for a late frame, panics reach the log, an encoder is left out only for a failure that
repeats, the live's server counts IPv6 clients by /64 and keeps places for valid keys, blocked
cameras and a missing PipeWire are shown on Linux, the Windows tray has its own thread, only a real
sleep counts as one, and the sync tests run on simulated time. The compatibility fixes (spec
`20261227-105904-compatibility`) are built and accepted: a size the encoder does not take is reduced
and told, every hardware encoder and both graphics cards are used, HDR screens become standard range,
cameras of the older Windows interface and devices with size ranges open, **Color standard** per
device, surround placed by position and a windowed sinc resampler, the viewer page's delay follows the
network, the router is chosen and its openings kept during a live, and the Linux tray, display hold,
folder picker and hotkeys have fallbacks or say what is missing. The source fixes (spec
`20261229-141010-source-fixes`) are built: the viewer page asks again when refused for a passing reason, a
settings file in use is left as it is and saved again later, one CapturaX per settings file whatever the second
start does, System and app sound back after PipeWire restarts, a capture option Windows refuses told and not fatal,
windows always through our own capture, the newest frame taken in **Lowest latency**, raw pictures waiting for the
encoder limited, higher automatic bitrates at 1440p and 4K, partial copies of a crash removed, and the CI checking
published advisories. The design system (spec `20261229-220534-design-system`) is built, with no new feature: every
control comes from `app/ui/elements/`, every color and measure from `app/ui/theme.slint`, the viewer page has the same
values, and tests fail on one written by hand or on a color pair hard to read; the screens' own arrangement is the UI
review's (#17 in the roadmap). The crash in the recording tests (spec `20261230-091531-recording-crash`) was not found in
1,500 runs on GitHub's machines; the CI now keeps the record of a test that crashes on Windows, and a failed run with a
`crash-*` artifact is read by the README and the roadmap's #23, not only rerun.
Build and run instructions are in the [README](README.md). The previous version lives in the
[CapturaX-old](https://github.com/Onutirachi/CapturaX-old) repository and is reference only.

## Starting a session

1. Features are listed with IDs in [docs/product.md](docs/product.md) and the order of specs is
   in [docs/roadmap.md](docs/roadmap.md); open them when the task needs them.
2. Find the spec you are working on in `specs/<timestamp>-<slug>/` (the branch name
   `feat/<timestamp>-<slug>` points to it).
3. Read its `handoff.md` first, then only the parts of `spec.md`, `plan.md` and `tasks.md` the next
   step needs. Do not read other specs unless the handoff says so.
4. At the end of the session, update `handoff.md` (template:
   `.specify/templates/handoff-template.md`). When it grows past a page, move the finished
   sessions to `handoff-history.md` in the same folder.

## Spec workflow (Spec Kit)

| Step | Skill | Output |
|---|---|---|
| Create the spec and its branch | `/speckit-specify` | `spec.md`, branch `feat/<timestamp>-<slug>` |
| Resolve open questions | `/speckit-clarify` | updated `spec.md` |
| Technical design | `/speckit-plan` | `plan.md` (+ research, data model, contracts) |
| Break into tasks | `/speckit-tasks` | `tasks.md` |
| Check consistency | `/speckit-analyze` | report |
| Implement (only after approval) | `/speckit-implement` | code |

Spec Kit auto-commit hooks are disabled on purpose; the agent commits by hand, following the
working rules.

## Working rules

<!-- Copied from the maintainer's kit, https://github.com/Onutirachi/project-kit (rules.md).
Change them there for the projects started with the kit later; change them here for this
project. -->

These are my rules for any coding agent, in the projects where I set them up. A project's own
instruction files (a constitution, project rules) add to them and win where they disagree.

### Talking to me

- Talk to me in the language I use, in its variant (currently Brazilian Portuguese: never
  European Portuguese words or grammar). What goes into the repository (code, comments, commits,
  docs) follows the project's language, English when it says nothing.
- Explain results, measurements and diagnoses in plain words, without jargon: what happened,
  why, and what it means for the work. Technical detail goes into the files, not the chat.
- When a spec, plan or design is ready for my approval, do not send me to read the files. Write
  in the chat a short summary (what it does, what is left out, the main decisions) and every
  open question as a multiple-choice question, the recommended option first. Point to the files
  only for detail.
- When a decision is visual (a layout, colors, a menu, an animation), show it before writing it
  into the spec: a small HTML mockup with real data (the project's real values, its palette, both
  themes when it has them) in a `mockups/` folder that git ignores, for me to open in the
  browser. Only for visual decisions, and only as large as the choice needs.
- No implementation code before I approve the spec or plan, when the project works from specs.

### Scope

- Guard the scope of the current work; do not split it by size. A spec or task is as big as its
  outcome needs, but it takes on nothing its own acceptance does not need. Whenever something
  new comes in (a clarification, a finding, a request during implementation), ask: is the
  outcome unacceptable without it? If not, and it is its own outcome (a new screen or
  experience, a rework of a subsystem, a change to how an earlier feature behaves), recommend
  where it belongs (a planned spec or a new one) and let me decide.
- Triage a bug before fixing it. When I report a problem, say where the fix belongs before
  touching code: the current work (it breaks something this work builds or changes), a planned
  spec, or a new one. Do not force a fix outside the current scope or timing; if unsure, ask
  with your recommendation.
- When I decide on a new spec, or on something for a planned one, write it into the roadmap at
  once: a new entry (what it delivers, what it depends on, its place in the order, the message
  that starts it), or the planned spec's entry. A handoff may point to it, but never be the only
  place it is written. The same for a fault or a doubt left for later: at that moment it becomes a
  task or a roadmap entry, never only a note.
- If a decision changes during implementation, update the spec before the code.
- Experiments stay on their own branch; their code is not merged unless a spec adopts it.

### Solutions

- Look for a proven solution before making one. When planning, before implementing, and before
  trying to fix a bug whose cause or fix is not obvious, search how established open source
  projects close to the problem solve it, and the platform's own API for it. Do it first, not
  after several failed attempts. Prefer a tested technique to one of our own, write down what
  each does with the source and why ours differs when it does, and copy code only when its
  license fits the project's. A small, obvious change may skip this. Never obvious: a constant or
  a limit, an error code, a protocol or file format, and how a device, a driver, a library or
  another program behaves.
- Everything of that kind has one of three states, written beside it in the research:
  - **source**: opened during this work, with the project's file, line and version (or the
    documentation's address) and a short quote;
  - **measured**: the command or test, and its result;
  - **assumed**: neither yet.

  Memory, an earlier spec's notes, a comment in the code and another agent's conclusion are
  leads, never proof: open what they point to. Saving context is no reason to skip it.
- Tell me what is assumed; do not pass it off as decided. The summary I approve lists it, with
  what goes wrong if it is false and how it could be proven. A decision you took by yourself says
  which of the three it is.
- Test data that stands for another program's or device's answer (a router's reply, a driver's
  error, a network's delays) names where it was taken from, or says it is invented. A test that
  passes on invented data shows only that the code does what we imagined.
- Before marking a task done, compare the finished code with the source again, not with the plan
  or the notes: the cases the source handles and ours does not are the usual fault.
- Before the pull request, open the sources again for what the work built, everything assumed
  first, preferably with an agent that did not write it and gets the code and no conclusions.
  What stays assumed goes into the pull request's text.
- When reviewing existing code, do the same with the techniques already in use: is ours
  correct, and is there a more robust one?
- When a problem is proven to come from outside the project (a device, a driver, another
  program, the test source), do not compensate for it in the code. Prove where it is first (a
  reference run without the project, on the same source), write it down, judge the work on what
  the project adds, and explain it to me.

### Spend context where it matters

- Read the handoff (or notes) in full, then only the parts the next step needs: find the task,
  requirement or section by its ID or heading and read that part, not the whole file. Read a
  whole file when the work changes it, when you judge scope against it, or when the parts you
  read point elsewhere and you are not sure; when in doubt, read more.
- When your tool has subagents, send broad searches (many files, naming conventions, "where is X
  used") to a search subagent and take back only its conclusions and the paths.
- Run builds and tests with their output saved to a file. Read only the result and the errors
  (the end of the log, or the lines with error, warning, failed, panic). Open more of the log
  only when that does not explain the failure, and then only the part around it.
- Task lists say what to do, not what happened. When a task is done, mark it and leave at most
  one line pointing to where its results are written (handoff history, research, measurements).
  Findings, numbers and decisions go there, not into the task.
- When your tool lets you choose a subagent's model, use a lighter one only for mechanical
  work (searching, collecting files, running checks and summarizing logs). Specs, plans, design, debugging, reviews and code stay
  on the main model.

### Run tests yourself, warn before foreground ones

Run every test you can yourself (unit tests, probes, builds, anything that runs in the
background) instead of asking me to run it. Leave to me only what truly needs a person
(looking, listening, moving hardware).

Before any foreground test (one that opens a window, takes focus, plays sound, captures the
screen, or uses the mouse, keyboard, clipboard or global shortcuts), tell me what it will do and
wait for my go, so I can arrange my things and it does not collide with what I am doing on the
PC. Group such tests so I am interrupted once.

Keep long tests (timed runs, drift, stability, long files) as short as the measurement allows
without weakening the result: when the duration is what is measured, keep it whole. Script them
so they run without me, let one run serve several criteria when it can, and batch them into one
unattended block, apart from the short part that needs me. When a script needs me at a given
moment, cue me with a sound from the script, not with a time.

### Git

- Commit at the end of each task, on the work's branch, without waiting for my validation, in
  small Conventional Commits. They are local save points. No `Co-Authored-By` or any AI
  attribution trailer.
- Fold a correction into the commit it corrects (amend, or `fixup` + autosquash) while that
  commit has not been pushed: never a new "fix" or "refactor" commit for unpushed work, never a
  revert. A `fixup!` commit never leaves the machine.
- Push only when the whole work (the spec) is done and its pull request is about to open. Until
  then the branch stays local. Never force-push. Once pushed, a correction is a real fix: a new
  `fix:` commit.
- My approval is the pull request: I review its whole diff before it is merged. Never merge it
  yourself, and never commit directly to the main branch.
- Never run a command that discards uncommitted changes (`git checkout -- <file>`, `git restore`,
  `git reset --hard`, `git clean`, `git stash drop`) without asking me first.

### Checks on the server (CI)

When the project has them (GitHub Actions or similar):

- After every merge, follow the main branch's own run to its end. A red main branch is a problem to
  solve or to report before new work, even when the pull request was green.
- A check that fails by chance is a bug. Rerun it once at most to unblock the work, read why it failed,
  and give the fix a place (the current work, or the roadmap). Never call it luck and move on.
- Try a change to the checks, or a test that needs something new on the machine, on the same system
  the server uses (a container, WSL, a virtual machine) before pushing. Say the cause is proven only
  when the exact fix has passed there.
- Never open a pull request or push a branch only to try something in the project's repository: its
  number and its failed run stay in the history. Prove that a check blocks a fault locally or in a
  throwaway repository.
- Do not push again while a run you still need is going: it may cancel it. Gather the corrections.
- Keep the checks fast: independent parts as jobs side by side, the main branch's cache saved even when
  a test fails, a time limit well above a run with no cache. When a run gets much slower, find out
  why before raising the limit.

### Suggest a new conversation at good points

Tell me when it is a good moment to start a new conversation, in one line at the end of the
reply:

- after a task is finished (and committed, when the project uses commits) and the project's
  handoff or notes file is up to date, if it has one;
- or when the conversation has grown long (many files read, large diffs, long debugging), even
  in the middle of a task.

You may suggest it in the middle of a task, but only after the next conversation can continue
exactly where this one stops: commit what is done, and write in the handoff (or notes) where the
work stands, every decision taken here, and the next step. Nothing may exist only in this
conversation.

When you suggest it, also give me the first message for the new conversation in a code block,
so I can copy it and paste it there. The conversation title is generated from that first
message, so make it name the next task, for example:

```text
Vamos seguir: device-preview · T064 medição C920
```

Use the short spec slug, the task ID when there is one, and a few words about the work, in the
language we are talking in. When the new conversation starts with "Vamos seguir: <title>",
read the handoff as usual and continue from its next step; the title is only a label.

## Project rules

Rules only CapturaX needs. They add to the working rules and win where they disagree.

### Interface

- Read [the design system](docs/design-system.md) before drawing anything in `app/ui/` or `viewer/`: which element for
  which need, what each color means, and how to add an element or an exception. The tests fail on a value or a control
  written by hand.

### Solutions

- The open source projects to study before choosing a technique: OBS Studio, Chromium, Firefox,
  FFmpeg, GStreamer, Sunshine, and others close to the problem. Write in the spec's `research.md`
  what each does, with the source, and why ours differs when it does. Copy code only when its
  license fits GPL-3.0-only.

### Test hardware

- The capture card (ezcap Live Gamer Ultra) is an **internal PCI Express card**, though the
  system lists it as a USB device. It cannot be unplugged while running, and moving it between
  the Windows PC and the Linux PC means opening both cases: never ask to unplug it or to pull a
  cable. Unplug and "no signal" tests use the Logitech C920 webcam.
- Plan the whole remaining spec around where the card is: before proposing a move, finish every
  open check that still needs it on the PC it is on now, build what does not need it on the other
  PC meanwhile, and move it once. Split an acceptance task that covers both systems into one half
  per system, and write that order into the handoff's next step.
- The Linux PC (CachyOS) is for tests only. The agent does everything there over SSH itself:
  runs, closes and tests the app, clicks and types, changes settings, restarts its audio
  services. Only moving the card and turning the PC on need the maintainer. Clean up after a
  test, and still ask before anything destructive outside the test.
- Close any running `capturax.exe` (or a spike's binary) when it blocks a build or a test, even
  one the maintainer opened, without asking and without working around it; say so in the reply.
  A live or a recording running in it is lost, so do it only when the test no longer needs it.

### Disk space

- The build folders grew to about 500 GB in two months and filled the disk. When a spec is merged, delete
  its build folders in `target/` (those with `debug/` or `release/`, and what a `--target-dir` made).
  First move what a build does not make again (settings, logs, captures) to `target/kept/`; keep
  `target/capturax.bundle` and the binaries the current spec compares with. Then build the current
  version again.
- Use few build folders: the default one and the ones the check scripts already have, not a new one per
  test. Check the free space before a full build; under 30 GB, build on another disk
  (`CARGO_TARGET_DIR`), which the maintainer allows, and say so.

### Measurements

- Measure on the path the maintainer really uses. Windows audio: the output `Voicemeeter VAIO3
  Input`, recorded from bus B3; a lower-latency endpoint only as a side figure.

### Interface text

- Write UI texts (labels, tooltips, notices, cards) short, direct and impersonal, not
  conversational: "Manual forwarding of port 8787 required", not "Port 8787 must be opened by
  hand on the router".

### Pull requests

- When the maintainer asks, the agent opens the pull request and, after CI is green, merges it
  with squash: subject `feat: add the <spec name> (#N)`, empty body. A Windows job that fails on
  timing or a download may be rerun. The agent cannot approve the pull request: it runs as the
  maintainer's own account, the author, and GitHub refuses that; say so instead of trying.
