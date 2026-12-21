# Feature Specification: Hardening

**Feature Branch**: `feat/20261215-012231-hardening`

**Created**: 2026-12-15

**Status**: Approved (the maintainer, 2026-12-15: "faz tudo que eles fazem pra ter algo robusto,
confiável e funcional", with the agent's split of what goes here and what waits)

**Input**: User description: "Hardening (roadmap: after Direct link): make the existing capture,
audio, recording and live paths as robust as OBS Studio and Sunshine, from the read-only code
comparison in specs/20261210-141616-direct-link/reference-comparison.md."

## Context

On 2026-12-15 the code of OBS Studio and Sunshine was read side by side with ours in five areas
([reference-comparison.md](../20261210-141616-direct-link/reference-comparison.md)). The direct
link spec took what belonged to it (the feeder on grid deadlines, the live's frame size, each
viewer's send buffer: its T086–T088). What is left are faults that both projects survive and
CapturaX does not, in features that are already built: a capture card whose signal stops, a
graphics driver that resets, a screen capture that does not start, a monitor that goes to sleep in
the middle of a recording, an app whose sound fails to attach, a Linux screen choice that no
longer exists. None of them adds a feature; each one turns a silent stop or a frozen picture into
something that recovers by itself or says what happened.

This spec is built on its own branch, started from the direct link branch (it changes code that
spec brought: the screen hub, the feeder), and merges after it.

## Clarifications

### Session 2026-12-15

- Q: What goes into this spec and what waits? → A: The agent's split, accepted by the maintainer
  ("pode fazer na ordem que achar melhor, e separar pra outras specs se achar que faz sentido"):
  faults with a clear fix go here; larger designs and anything not yet proven wait (Out of scope).
- Q: Should Auto color range switch back to Limited, as the comparison suggested? → A: No. A
  full-range source (the ezcap with the PS5) shows no value below 16 in a bright scene, so
  switching back would undo the right choice; nothing shows the current rule failing, and its
  switch is already in the log. Left as it is.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A capture card that loses its signal comes back by itself (Priority: P1)

The user watches, records or streams the PS5 through the capture card. The console restarts, the
HDMI cable is pulled for a moment, or the card stops sending frames while it stays plugged in. Today
the picture freezes with no notice and stays frozen until the user picks the device again. Now the
preview says **No signal** and the app keeps trying; when the signal returns the picture returns
by itself, and a recording or a live running meanwhile goes on.

**Why this priority**: it is the app's core use (watching the console), and a frozen picture with no
notice is the worst failure: the user does not know whether the app, the card or the console is at
fault.

**Independent Test**: with the card in the preview and a recording running, pull the HDMI cable at
the card for 10 s and plug it back; then turn the console off and on.

**Acceptance Scenarios**:

1. **Given** the card shows the console, **When** its frames stop (the cable pulled at the card,
   the console off), **Then** the preview shows **No signal** within 3 s of the last frame.
2. **Given** **No signal** after frames stopped, **When** the signal returns, **Then** the picture
   returns within 6 s with no action from the user, in the same mode.
3. **Given** a recording or a live of the card, **When** the signal stops and returns, **Then** the
   recording or the live keeps going (the last frame while there is no signal) and shows the card
   again once its frames return.
4. **Given** a card that opens but never sends a frame (no source connected), **When** **No
   signal** shows, **Then** the app keeps trying and the picture appears by itself once a source is
   connected.

---

### User Story 2 - Screen and window capture survive what Windows does (Priority: P1)

The user records or streams a screen or a window on Windows. A graphics driver update or reset
happens, a screen capture fails to start, or the window chosen is minimized when the capture
starts. Today the capture stops in silence or never starts. Now it reopens by itself, or uses the
other capture method, or starts once the window is restored. The captured window shows the mouse
pointer only while its app is in front, and the picture never mixes two frames.

**Why this priority**: recording and streaming a game window is the main use for users without a
card; a capture that dies silently loses the recording.

**Independent Test**: record a window and a screen while the graphics driver restarts (Win + Ctrl +
Shift + B); start a window capture with the window minimized, then restore it; record a fast
moving picture at 144 fps and look for frames that mix two pictures.

**Acceptance Scenarios**:

1. **Given** a screen or window capture running, **When** the graphics driver restarts, **Then**
   the capture reopens by itself within 5 s and the recording or the live goes on (the last frame
   meanwhile).
2. **Given** a screen whose capture cannot start the usual way, **When** the user records or
   streams it, **Then** the app captures it with the other method and logs why.
3. **Given** a window minimized when its capture starts, **When** the user restores it, **Then**
   the capture shows it within 2 s.
4. **Given** a window capture, **When** the user works in another app, **Then** the mouse pointer
   does not show in the captured window; **When** the captured window's app is in front, **Then** it
   shows.
5. **Given** a recording of a fast moving picture at 144 fps for 60 s, **When** its frames are
   checked, **Then** no frame mixes two pictures.
6. **Given** a window (or screen) whose picture does not change, **When** the user starts recording
   or streaming it, **Then** it starts at once with the picture it shows, without waiting for the
   picture to change.

---

### User Story 3 - The screen stays on while the app records, streams or previews (Priority: P2)

The user leaves the console's picture in the preview, or a recording or a live running, without
touching the mouse or keyboard. Today Windows (or the Linux desktop) turns the screens off after its
idle time, and a screen capture stops with them. Now the screens stay on while the preview shows a
device, a recording runs or a live runs, and the system's idle rules return when none of them is
left.

**Why this priority**: an idle screen turning off during a stream ends the stream's picture; less
common than the faults above because users usually play while streaming.

**Independent Test**: set the system's screen-off time to 1 minute; keep a preview, then a
recording, then a live running for 3 minutes each without input; then close them and wait.

**Acceptance Scenarios**:

1. **Given** the screen-off time set to 1 minute, **When** a device shows in the preview, a
   recording runs or a live runs, **Then** the screens stay on.
2. **Given** none of them is left (the preview hidden or empty, no recording, no live), **When**
   the idle time passes, **Then** the screens turn off as usual.

---

### User Story 4 - App and device sound survive faults (Priority: P2)

The user records or streams with System on, apps chosen and a microphone. An app's sound fails to
attach when it starts (the system is busy), or a device reports a bad time for a moment. Today the
app's sound is missing until it restarts, and a bad time can cut real sound. Now the app keeps
trying to attach that app's sound, a device's bad times are ignored, and any sound cut is written
in the log.

**Why this priority**: losing a game's or a friend's voice in a recording is serious but rare; the
fix is small.

**Independent Test**: automated: a per-app capture made to fail at first attaches on a later try;
a stream of packets with a bad time keeps its sound; a cut is logged.

**Acceptance Scenarios**:

1. **Given** System or an app source on, **When** an app's sound fails to attach, **Then** the app
   tries again every 3 s, up to 5 times, and the app's sound joins when an attempt works.
2. **Given** a device or app capture, **When** the system marks a packet's time as wrong or reports
   a gap, **Then** the packet is placed by when it arrived and no sound before it is cut.
3. **Given** a source whose sound came more than the mix's margin late, **When** real sound is cut,
   **Then** the log says which source, when and how much.

---

### User Story 5 - A Linux screen choice that no longer exists asks again (Priority: P3)

On Linux the system remembers the screen or window chosen in its picker. When that choice gives
nothing (the window was closed, the monitor removed), today recording or going live fails. Now the
app forgets the old choice and opens the system's picker once.

**Why this priority**: only on Linux and only after a remembered choice goes away.

**Independent Test**: on CachyOS, choose a window in the picker, close that window, start a
recording.

**Acceptance Scenarios**:

1. **Given** a remembered choice that gives no stream, **When** the user records or goes live,
   **Then** the system's picker opens once and the new choice is used and remembered.
2. **Given** the user cancels that picker, **Then** the start fails with the existing "not
   available" state, as when the user cancels a first pick.

---

### User Story 6 - Recordings keep more detail at the same size (Priority: P3)

The user records with an NVIDIA graphics card. Dark scenes and fine textures lose detail at the
chosen bitrate. Now the recording spends its bits where the eye sees them (adaptive quantization,
as OBS does by default), at the same file size.

**Why this priority**: a quality gain at no cost, not a fault.

**Independent Test**: record the same 30 s clip before and after; compare file sizes and a quality
measure against the source.

**Acceptance Scenarios**:

1. **Given** an NVIDIA encoder, **When** the user records, **Then** adaptive quantization is on, the
   file's size stays within 5% of the bitrate's, and the recording keeps real time at the highest
   mode the app offers (2160p60 or 1440p144 on the maintainer's PC).

### Edge Cases

- The signal stops during a mode change or a device reopen: the watchdog starts counting only once
  frames flowed; a device reopening is not "no signal".
- The card is unplugged (not only its signal): the existing Disconnected state and reconnect rule
  win over the watchdog.
- A capture card that sends frames only when the picture changes: none does over USB (UVC sends
  every frame); if one did, its stillness would read as no signal after 3 s, and its next frame
  would bring it back.
- The graphics driver restarts while the preview shows a device: the preview's own handling is
  unchanged (the app shell's device loss); only screen and window captures are in scope here.
- The driver keeps failing after a reset: the capture tries again every second and shows the existing
  missing-screen state meanwhile.
- The screen-off rule while the app is minimized: the preview counts only when it is visible; a
  recording or a live counts in any case.
- An app that exits during its retries: the retries stop.
- A packet with a bad time on the first packet of a capture: it starts the capture at its arrival.

## Requirements *(mandatory)*

### Functional Requirements

**Capture devices**

- **FR-001**: Once a device session has delivered frames, no frame for 3 s MUST put it in the **No
  signal** state (the existing text), for the preview and for a recording or a live holding it.
- **FR-002**: In **No signal** (after frames or before the first one), the app MUST reopen the
  device in the same mode every 5 s until frames come; a reopen that works returns the preview, the
  recording and the live to the device's picture without user action.
- **FR-003**: A recording or a live of a device in **No signal** MUST go on with the last frame
  (recording FR-013a) and take the device's frames again once they return.
- **FR-004**: The watchdog MUST NOT add work per frame beyond noting the time (no latency added:
  the preview's budget, device preview SC-001, is unchanged).

**Windows screens and windows**

- **FR-005**: The copy of each captured picture into the frames handed to the encoder MUST be
  complete before the encoder reads it, and a frame MUST NOT be overwritten while it is still read
  (no picture mixing two captures). A probe first shows whether today's path mixes pictures.
- **FR-006**: When the graphics device used by a screen or window capture is lost (driver reset or
  update), the capture MUST end as a missing source and reopen by itself, as a screen that left
  does today, within 5 s of the device being usable again.
- **FR-007**: A screen whose full-rate capture fails to start MUST be captured with desktop
  duplication instead, with the reason in the log.
- **FR-008**: A window capture MUST show the mouse pointer only while the window's app is the one in
  front (checked at the hub's window check, every 250 ms).
- **FR-009**: The app MUST ask Windows once for capture without the yellow border, and log when
  Windows refuses or the border cannot be turned off.
- **FR-010**: A window minimized when its capture starts MUST be captured once restored, within 2 s.
- **FR-010a**: A recording or a live of a source whose picture does not change MUST begin with the
  last picture the source gave, not wait for its next one, and **View in preview** MUST show that
  picture at once (both found in the maintainer's validation, 2026-12-15: a recording of Chrome
  began only when the pointer passed over it, and its view stayed empty).
- **FR-010b**: A window minimized at Start MUST be recorded at the size it restores to, its maximized
  size when it restores maximized; and a window minimized while captured MUST keep its last picture
  (recording FR-013), never its minimized caption (both found in the same validation).

**The display**

- **FR-011**: While a device shows in a visible preview, a recording runs or a live runs, the app
  MUST keep the screens from turning off for inactivity (Windows and Linux), and release that hold
  when none is left.

**Audio**

- **FR-012**: A per-app sound capture (Windows) that fails to start MUST be tried again every 3 s,
  up to 5 attempts, while the app runs.
- **FR-013**: A captured packet whose time the system marks as wrong, or that follows a gap the
  system reports, MUST be timed by its arrival, and MUST NOT make the mix cut sound already placed.
- **FR-014**: When real sound of a source is cut because it came later than the mix's margin, the
  log MUST say which source, when and how many milliseconds.

**Linux portal**

- **FR-015**: A remembered screen choice that gives no stream MUST be forgotten and the system's
  picker opened once; its result is used and remembered as a first pick is.

**Recording quality**

- **FR-016**: An NVIDIA recording MUST use spatial and temporal adaptive quantization; the live
  keeps its low-delay settings without it unless a check shows no added delay.

### Key Entities

- **Watchdog**: per device session, the time of the last frame and whether frames flowed; turns a
  stall into **No signal** and schedules reopens.
- **Display hold**: who asks the screens to stay on (preview, recording, live); held while any of
  them asks.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With the card's cable pulled for 10 s during a recording, the preview shows **No
  signal** within 3 s and the picture returns within 6 s of plugging it back, in 5 of 5 tries; the
  recording keeps going and plays through the gap.
- **SC-002**: After a graphics driver restart during a screen recording and during a window
  recording, the capture is back within 5 s in 3 of 3 tries, and the recording plays through.
- **SC-003**: A 60 s recording of a fast moving picture at 144 fps has no frame that mixes two
  pictures.
- **SC-004**: With the screen-off time at 1 minute, the screens stay on through 3 minutes of
  preview, recording and live without input, and turn off within 2 minutes of all of them ending.
- **SC-005**: A per-app capture that fails at first joins the mix within 15 s; no real sound is cut
  by a wrong packet time (automated tests).
- **SC-006**: On CachyOS, a remembered window that was closed leads to the picker once, and the new
  choice records.
- **SC-007**: An NVIDIA recording with adaptive quantization stays within 5% of the bitrate's size
  and in real time at the highest mode offered.

## Assumptions

- The ezcap and the PS5 are on the Windows PC. The ezcap never stops sending frames: without a
  signal it sends its own "no signal" picture as video (the maintainer, 2026-12-15), so US1 cannot
  be triggered with it. US1 and SC-001 are checked with the simulated capture device on CachyOS
  (as the direct link's T043); the rule matters for cards that do stop.
- Win + Ctrl + Shift + B restarts the graphics driver on Windows and counts as a device loss.
- The Linux desktop's idle inhibition is asked through the system's standard interface (the
  freedesktop screen saver inhibit or the portal's).
- 3 s without a frame is long enough for a mode change or an HDMI resync on the cards in use (the
  ezcap resyncs in under 1 s), and short enough to tell the user.

## Out of Scope

Each item needs a design of its own or a measurement first
([reference-comparison.md](../20261210-141616-direct-link/reference-comparison.md)):

- Linux portal capture on the GPU (DMA-BUF, a native PipeWire stream), and scaling the second
  consumer on the GPU on Linux: a spec of its own.
- Finishing a recording in place instead of copying it (OBS's soft remux): custom MP4 code.
- AMF without the CPU download; fractional frame rates (59.94); HDR capture; deinterlacing;
  DirectShow-only devices; a better resampler when the input and output rates differ.
- A per-device audio/video offset: measure the card's offset first.
- The 5-minute audio resync (preview audio R16): prove whether the growth is Voicemeeter's first.
- Auto color range switching back (Clarifications).
