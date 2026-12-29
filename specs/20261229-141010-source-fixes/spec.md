# Feature Specification: Source Fixes

**Feature Branch**: `feat/20261229-141010-source-fixes`

**Created**: 2026-12-29

**Status**: Approved

**Input**: User description: "Source fixes (see docs/roadmap.md #10f): the faults and small differences of earlier
specs found by comparing our code with established open source projects, listed there by ID with their sources in
specs/20261227-105904-compatibility/source-comparison.md; and the dependencies with known vulnerabilities updated,
with the CI checking advisories. Short spec, no new feature."

## Context

The compatibility spec compared 201 techniques of our code with other projects' code and the systems' documentation.
It fixed what belonged to it; this spec fixes the rest worth fixing, the list of the roadmap's
[#10f](../../docs/roadmap.md#10f-source-fixes). Each requirement names its ID in
[source-comparison.md](../20261227-105904-compatibility/source-comparison.md), which holds the source, our place in the
code and the effect.

Most effects there were **read in the code, not seen happening**. The plan opens each source again and reproduces the
fault where it can be simulated; a requirement whose fault proves not to exist is dropped here first. What works today
stays as it is, the preview's latency first (constitution I).

## Clarifications

### Session 2026-12-29

- Q: The recording's automatic bitrate at 1440p and 4K? → A: 24 Mbps at 1440p60, 40 at 2160p30 and 60 at 2160p60, in
  H.264; the larger files are accepted (FR-018).
- Q: Does a new advisory block a merge? → A: No. A check of its own, red and visible, not required (FR-025).
- Q: From how much is an input's time wrong? → A: 200 ms, where our tracks begin to cut the sound; Chromium's 500 ms would leave
  200 to 500 ms silent (FR-012).
- Q: Windows before 11 24H2 use our own window capture, never tried there. With a way back? → A: Yes, the capture of today when
  ours does not start (FR-010).
- Q: The first app closes or dies while a second start waits? → A: The second opens (FR-007).
- Q: The screenshots' cleanup may delete a recording's copy in one shared folder. Here? → A: Yes; each cleans only its own (FR-017).
- Q: A router back with another control address, and an old opening it calls another's. Here? → A: Yes, both (FR-020).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A passing problem does not end what the user was doing (Priority: P1)

A device, the sound service, the network or a full live fails for a moment. Today some of these leave a preview, a
recording's sound or a viewer's page stopped until someone acts. Now each comes back by itself.

**Why this priority**: a recording or live that stays broken loses what cannot be made again.

**Independent Test**: simulate each failure once, during a preview, a recording and a live, and touch nothing.

**Acceptance Scenarios**:

1. **Given** a recording from a device that showed No signal, **When** its next opening fails with another error and the
   device then works, **Then** the picture comes back in the preview and in the recording.
2. **Given** a Linux recording with System sound, **When** PipeWire restarts, **Then** the sound returns to the same
   track, in time with the picture, with silence in between.
3. **Given** a viewer whose page is refused because the live is full or restarting, **When** there is room again,
   **Then** the page plays without a reload.
4. **Given** a viewer whose page lost its updates and was refused when it asked again, **When** the server accepts it
   again, **Then** the end of the live and an Apply reach the page.

---

### User Story 2 - Settings and the app's single window are safe (Priority: P1)

A backup or antivirus holds the settings file for an instant, or the user clicks the icon twice. Today good settings may
be replaced by the defaults, a change may be lost, or a second CapturaX may open over the same settings.

**Why this priority**: lost settings are the only permanent loss in this list.

**Independent Test**: hold the settings file from another program at start and at a save; start the app several times
while the first start is slow.

**Acceptance Scenarios**:

1. **Given** a good settings file held by another program, **When** the app starts and the file is freed soon after,
   **Then** the user's settings are in use.
2. **Given** the file stays held, **When** the app starts, **Then** it runs with the defaults, says so, and never writes
   over the file or renames it.
3. **Given** a save refused for an instant, **When** the file is free, **Then** the change is in the file.
4. **Given** a first start still loading, **When** the user starts the app again, twice, **Then** one CapturaX runs and
   its window comes to the front.

---

### User Story 3 - Captures and recordings hold what they should (Priority: P2)

The right window is captured, the pointer appears only where it belongs, the sound is in time, the automatic quality is
enough for large pictures, and nothing is left behind on the disk or filling the memory.

**Why this priority**: each case is less common, and most have a way around.

**Independent Test**: one simulated case per requirement FR-008 to FR-018, plus one recording at 1440p and at 4K.

**Acceptance Scenarios**:

1. **Given** Windows before 11 24H2 and a recorded window with another one in front, **When** the user works in the front
   one, **Then** the pointer is not in the recording.
2. **Given** a desktop portal that answers with several streams, **When** the capture starts, **Then** it shows the
   screen or window the user chose.
3. **Given** a virtual microphone on Linux, **When** the audio inputs are listed, **Then** it can be chosen and is heard.
4. **Given** the app died while making a recording's plain copy, **When** it runs again, **Then** the partial copy goes
   and the recording stays.

---

### User Story 4 - The live's link is found on more networks (Priority: P2)

On a network that loses some messages, or whose router restarted, the link still gets its address and its opening.

**Why this priority**: without it nobody outside can watch, but the same networks work on most tries today.

**Independent Test**: simulated routers and lookup servers that lose, refuse or answer only a direct question.

**Acceptance Scenarios**:

1. **Given** a router that answers only when asked directly, **When** the link is shown, **Then** the router is found.
2. **Given** a live with an IPv6 opening, **When** the router refuses to renew it, **Then** a new opening is made.
3. **Given** the first message of the address lookup is lost, **When** the link is shown, **Then** it still has the
   public address.

---

### User Story 5 - No dependency with a known vulnerability (Priority: P2)

The maintainer sees in the project's checks when a library the app uses has a published vulnerability.

**Why this priority**: the app opens ports on personal computers, but no attack through the current ones is known.

**Independent Test**: run the check on the updated project, then with one vulnerable version put back.

**Acceptance Scenarios**:

1. **Given** the updated project, **When** the checks run, **Then** no vulnerability is reported, and every advisory left
   out has its reason written.
2. **Given** a change that brings a vulnerable version, **When** its checks run, **Then** they show the advisory.

### Edge Cases

- A device that keeps failing after No signal: it is tried at the pace the app already uses for a lost device, and
  **Try again** and removing it still work.
- A viewer removed by a password change: refused as today; the page asks again only where waiting can help.
- Many pages refused at once: their waits grow and differ, so they do not all return together.
- The settings file is really damaged: as today, set aside as a copy, with the defaults in use.
- The settings file is freed while the app runs with the defaults: it is still not written in that session.
- PipeWire does not come back: the recording goes on, its track silent.
- Two CapturaX folders, or a recording's copy still being made: a partial copy in use is never removed.
- Exclusive mode refused and shared mode failing too: the error is shown as today.

## Requirements *(mandatory)*

### Functional Requirements

**Coming back by itself**

- **FR-001** (CAP-2): After No signal, a reopening that fails with any passing error MUST be tried again, as for a device
  lost in any other way, for the preview, a recording and a live.
- **FR-002** (AUD-4): On Linux, a recording's or live's System and app sound MUST return by itself when PipeWire
  restarts or its stream fails, as an input's already does. The gap is silence and the sound stays in time with the picture.
- **FR-003** (LIV-3): The viewer page MUST try again, with growing waits, when the stream is refused for a passing reason
  (the server full or restarting), without a reload. **Live full**, the viewer limit, stays asked every 5 s (direct-link FR-017).
- **FR-004** (LIV-29): The viewer page MUST open its updates again, with growing waits, when the server refuses them for
  a passing reason. A refusal for access leads to the password or ended state, as it does for the stream.

**Settings and starting**

- **FR-005** (PLA-2): A settings file that exists but cannot be read (locked, access denied) MUST NOT be taken as
  damaged. The app tries again for a short time; if it still cannot read it, it uses the defaults, shows the notice of
  "Texts", and does not write, rename or remove the file in that session.
- **FR-006** (PLA-3): A failed settings save MUST be tried again after a short wait, and a change not yet saved MUST stay
  marked as such, so that the next save and the one at quit include it.
- **FR-007** (PLA-1, PLA-7): Only one CapturaX MUST run per settings file, whatever a second start does while the first
  is loading, and later starts MUST still raise its window. A second start MUST wait up to 20 s for a busy app,
  and opens itself when the first one closes or dies meanwhile.

**Screen, window and device capture**

- **FR-008** (SCR-4): When the Linux portal answers with several streams, the capture MUST use the one the user chose.
- **FR-009** (SCR-7): A capture option that Windows refuses MUST NOT end the capture; it goes on without it.
  Where the frame rate is lost by it, the existing notice of about 60 FPS appears; a screen, which has another way of capture,
  goes on by that one at the full rate.
- **FR-010** (SCR-6): In a window capture, the pointer MUST appear only while that window is in front, from Windows 10
  2004 on, before 11 24H2 too. Older ones cannot hide it.
  Where this way of capture does not start, the window MUST still be captured as today.
- **FR-011** (CAP-3): In **Lowest latency**, when the source is as fast as the monitor or faster, the frame shown SHOULD
  be the newest at the moment the monitor can take one. It is measured first and built only if SC-006 is met; if not,
  the figures are written down and today's order stays.

**Sound**

- **FR-012** (AUD-3): An input whose times are wrong by more than 200 ms, without saying so, MUST be recorded and streamed
  in time, by the moment its sound arrives.
- **FR-013** (AUD-8): Virtual and duplex PipeWire inputs MUST be listed and work as any other input. Monitors of outputs
  stay out, as today.
- **FR-014** (AUD-9): When exclusive mode is refused for any reason, the preview's sound MUST play in shared mode, with
  the existing notice.
- **FR-015**: On Linux, choosing a program's file for its sound MUST use the same alternatives as choosing a folder when
  the portal has no file dialog. With none, a notice says so (see "Texts").

**Recording**

- **FR-016** (REC-7): The raw pictures waiting for a slow encoder MUST stay under 200 MB at any size, and a live MUST NOT
  run more than 0.25 s behind because of them.
- **FR-017** (REC-10): A partial copy left by a crash MUST be removed later by the app, only when it is the app's own, its
  recording exists and no copy is being made. The recording is never touched.
  The screenshots' cleanup MUST remove only the screenshots' own partial files, also when both use one folder.
- **FR-018** (REC-13): The recording's automatic bitrate at 1440p and 4K MUST follow the published recommendation, in
  H.264: 24 Mbps at 1440p60, 40 at 2160p30 and 60 at 2160p60 (today 20, 25 and 35), and 16 at 1440p30 (today 14). Up to 1080p,
  the live's bitrate and one set by hand stay as they are; the size estimate follows.

**Live**

- **FR-019** (LIV-6): The router search MUST also ask the PC's gateway directly.
- **FR-020** (LIV-7): When the router refuses to renew an IPv6 opening, for any reason, the app MUST make a new one during
  the same live, and still close at the end what it opened. A router that
  stops answering at its control address MUST be searched again during the live. A recorded opening that the router says is
  another's MUST be forgotten, not asked for at every start.
- **FR-021** (LIV-19): A lost message MUST NOT leave the public address unknown when the other server gives none: the lookup repeats its
  question to each server, and ends within 3 s, the system's name lookup apart. When
  it is sent and what it sends do not change (constitution V).

**At exit**

- **FR-022** (PLA-8): On Linux, what the app copied just before quitting MUST be handed to the desktop's clipboard
  manager, where there is one; on Wayland, which has no such hand-over, the app stays long enough to be read. Quitting
  waits at most 1 s for it.

**Dependencies**

- **FR-023**: The dependencies with known vulnerabilities MUST be updated to fixed versions: `serde_json`
  (RUSTSEC-2026-0649, 0650, 0659), `url` (RUSTSEC-2026-0592) and `zbus` 5 and 6
  (RUSTSEC-2026-0724, 0740).
- **FR-024**: Each unmaintained dependency with no safe upgrade (`pin-utils`, `proc-macro-error`, `ttf-parser`,
  `zbus_names`, `zvariant`, `zvariant_derive`) MUST be replaced where the app itself chose it, or listed as ignored with
  the reason and what would let it go.
- **FR-025**: The project's checks MUST look for published advisories on every pull request and on `main`. They do it in
  a check of its own, red when there is one but not required to merge, so that an advisory published any day does not stop
  unrelated work.

**Checks**

- **FR-026**: Every fix MUST have an automated test that fails without it, where the case can be simulated. What was never
  tried on the real system or device MUST be listed as such in the measurements.

**Texts**

| Where | English | Portuguese (Brazil) |
|---|---|---|
| Settings file held: title | Settings will not be kept* | Configurações não serão salvas* |
| Settings file held: detail | Settings file in use by another program. Default settings in use; the file was not changed. | Arquivo de configurações em uso por outro programa. Configurações padrão em uso; o arquivo não foi alterado. |
| No file dialog on Linux | No file picker on this desktop | Sem seletor de arquivos neste ambiente |

\* marks a text that already exists.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Each failure of US1 is simulated 10 times and recovers 10 of 10 with no user action: a device or a sound
  within 10 s of working again, a viewer's page within 15 s of being accepted.
- **SC-002**: In 20 starts with the settings file held (10 freed soon, 10 kept held) and 10 saves refused for an instant, no
  setting is lost and the held file stays the same, byte for byte.
- **SC-003**: In 20 tries of several starts during a slow first one, exactly one CapturaX runs and a later start raises it.
- **SC-004**: With an encoder made too slow at 4K60, the raw pictures waiting stay under 200 MB; with the normal encoders,
  60 s at 1080p60 and at 4K60 lose no more frames than the build before this spec.
- **SC-005**: Each network case of US4 ends with the right link in its automated test, and no opening is left on the
  simulated router after the live.
- **SC-006**: The preview's latency does not grow: the medians of frame ready → presented and of the sound's waiting time
  stay within 1 ms of the build before this spec, on both systems, also while recording. FR-011 is kept only if, on a
  60 Hz monitor with a 60 FPS or faster source, the median age of the frame shown falls by 1 ms or more, with no more lost
  frames.
- **SC-007**: The check reports 0 vulnerabilities, and shows the advisory when a vulnerable version is put back.
- **SC-008**: Everything else behaves as before: the automated tests pass on both systems.

## Assumptions

- **Seen and read**: the faults of FR-001, FR-003, FR-005, FR-006 and FR-007 were reproduced on 2026-12-29; the others were read in
  the code (research R0). How often each happens is unknown.
- **Ours, no source yet**: 200 MB and 0.25 s (FR-016), 1 s at quit (FR-022), and the times of SC-001. The cost of FR-016:
  an encoder that stops for longer than 0.27 s at 4K60, or 0.6 s at 1440p60, loses frames that today would wait up to 1 s; 1080p60
  from a screen keeps its 1 s.
- 20 s (FR-007) is Chromium's value; 200 ms (FR-012) is ours, from the tracks' limit (research R13).
- The recommendation of FR-018 is YouTube's: 24 Mbps at 1440p60, 35 to 45 at 2160p30, 53 to 68 at 2160p60. Above 60 frames a
  second there is no source: today's proportion is kept (31 and 77); HEVC and AV1 keep today's proportion to H.264.
- The update may also replace six versions their authors withdrew (`serde`, `serde_core`, `serde_derive`,
  `pin-project-lite`, `field-offset`, `owned_ttf_parser`), where a newer one exists; they are not vulnerabilities and do
  not hold the spec.
- The viewer page's own packages have no known vulnerability today (`npm audit`, 2026-12-29).
- Not at hand, so simulated or listed under FR-026: Windows before 11 24H2, a second router, a portal that answers with
  several streams.

## Out of Scope

- What the roadmap's #10f leaves out: HDR capture cards (CAP-10), interlaced modes (CAP-7), exact 59.94 rates (REC-6,
  CAP-8), NVENC lookahead and two passes (REC-3), a longer resampler for recordings (AUD-5), portal hotkeys after a
  restart (PLA-4, PLA-5). The comparison's other differences stay only there.
- The live's automatic bitrate, limited by home uploads.
- Any new setting or change to the look of the interface.
