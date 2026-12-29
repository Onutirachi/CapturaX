# Feature Specification: Compatibility

**Feature Branch**: `feat/20261227-105904-compatibility`

**Created**: 2026-12-27

**Status**: Approved

**Input**: User description: "Compatibility (see docs/roadmap.md #10d): what breaks or degrades on
other PCs, systems and networks, from the diagnosis of spec 20261221-204822-code-structure: wide
screens and encoder limits, Intel and second-GPU encoders, hybrid-GPU laptops, other capture cards
and color, Linux portals and desktops, audio resampling and surround, the viewer page's buffering
and the router. No new feature."

## Context

CapturaX was built and measured on two PCs, one capture card, one webcam and one home network. The
diagnosis of the code structure spec (2026-12-21) listed what fails or gets worse elsewhere. This
spec fixes that list, the roadmap's [#10d](../../docs/roadmap.md#10d-compatibility). The evidence is
in that spec's [research.md](../20261221-204822-code-structure/research.md) (R5, R6) and
[diagnosis/](../20261221-204822-code-structure/diagnosis/). Sources marked `[?]` there were cited
from memory, the 4096 px limit included: the plan opens each one before relying on it, and drops or
corrects a requirement whose source proves wrong.

Two rules hold throughout. What works today on the maintainer's PCs stays as it is, the preview's
latency first (constitution I). And what a system cannot do is said on screen, with the next action
where there is one (constitution II, IV).

## Clarifications

### Session 2026-12-21 and 2026-12-25 (in the roadmap)

- Q: Which findings belong here? → A: The roadmap's #10d list, including the reason in the
  window-only hotkeys notice and the larger PipeWire buffer, measured first. Findings rated "nice"
  stay out.

### Session 2026-12-26 (in the roadmap)

- Q: Where does the screen capture's black first frame go? → A: Here. First see whether a real
  recording or live can start with it, then fix the cause, not only the test.

### Session 2026-12-27

- Q: What does a recording do with a screen too wide for the chosen codec? → A: It records in the
  largest size that fits, and the app says so: a warning in the panel before Start, and a notice when it
  starts by the key. Nobody is kept from recording, and nobody finds out only from the file. A live does
  the same (FR-002, FR-002a).
- Q: May the public address lookup also run when the router gave an address? → A: Yes. Constitution V
  is amended (1.5.0) (FR-021).
- Q: Linux whose sound does not go through PipeWire? → A: Only say that PipeWire is required.
  PulseAudio support is planned for later (roadmap #21) (FR-026).

### Session 2026-12-27, with the plan

- Q: Windows devices of the older interface? → A: GStreamer already lists and opens them, so the app shows
  them today. Prove that path end to end and list its limits; no source of our own (FR-011).
- Q: Screen sharing that offers only graphics memory? → A: Dropped: no desktop was found that does it (FR-028).
- Q: A larger buffer for the preview's sound on Linux? → A: Dropped: gaps came only at 8 times the
  processors' load (FR-027).
- Q: A live's largest picture? → A: 4096 px on the longest side and the area of 4096 × 2304, since viewers'
  devices limit the height too (FR-002).

### Session 2026-12-27, with the mockup

- Q: How does the panel warn of a reduced size? → A: An amber card under the row, like the Stream panel's
  card for a closed port; shown to the maintainer before it is built (FR-002a).
- Q: Where is **Color standard** in the toolbar? → A: A second group in the **Color range** menu. That menu
  goes away in the UI review (roadmap #17), which decides its new place (FR-013).

### Session 2026-12-27, after T019

- Q: Is the user told when the capture falls back to a worse way? → A: Yes, where something is lost: the same
  amber card, under FPS, and a notice, for windows too, which have the same limit. The text names the Windows
  versions, so that the limit is not taken for the app's nor for every Windows'. No choice of the capture way in
  the interface (FR-005a).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Recording and streaming work on any screen and graphics card (Priority: P1)

The user has an ultrawide screen, an Intel or AMD graphics card, or a PC with two of them. Today a
recording or a live of a 5120-wide screen does not start in H.264; recent Intel graphics on Linux and
a second graphics card are never used, so the processor does the work; and a PC that cannot keep up
loses frames with no word. Now it starts, uses the hardware there is, and says when it is not enough.

**Why this priority**: recording and streaming a screen is what most new users will try first, and
here it fails outright.

**Independent Test**: record and stream a simulated 5120 × 1440 and 7680 × 2160 screen; on the
Windows PC, which has NVIDIA and AMD graphics, repeat with each one's encoder.

**Acceptance Scenarios**:

1. **Given** a screen wider than the codec takes, at its Native size, **When** the Record or Stream panel
   shows, **Then** it warns that the video will be reduced and to what size; Start and Go live work, and
   the video has that size, in the screen's proportions.
2. **Given** the same screen, **When** the user chooses a codec that takes its full size in Record,
   **Then** the warning goes and the file has the full size.
3. **Given** a PC whose only hardware encoder is a kind the app ignores today (Intel's low-power one
   on Linux, or one on a second graphics card), **When** the Codec list opens, **Then** that encoder
   is offered with its maker's tag.
4. **Given** a PC with two graphics cards, **When** the user previews, records or streams a screen
   attached to either, **Then** the picture is right and no frame is lost for crossing between them.
5. **Given** an encoder that cannot keep up, **When** frames are being lost, **Then** a notice says so
   once, and the recording or live goes on.
6. **Given** any screen recording or live, **When** it starts, **Then** its first frame has the
   picture, never a black one.
7. **Given** a screen in HDR, **When** it is recorded or streamed, **Then** bright areas keep their
   detail and normal content looks as it does on the screen.

---

### User Story 2 - Other capture cards appear, with the right colors (Priority: P1)

The user has a card other than the maintainer's. Today a card with only an older Windows driver is
listed, but was never proven to work; one that reports a range of sizes instead of a list has no modes;
and one that declares its colors wrongly shows reds and greens slightly off, with nothing to correct it.

**Why this priority**: the preview is the reason the app exists; a card that is not listed is the
whole app lost.

**Independent Test**: use a virtual camera that exists only through the older Windows interface, a
virtual Linux device that reports a size range, and simulated devices with wrong color declarations.

**Acceptance Scenarios**:

1. **Given** a device that Windows offers only through the older interface, **When** the list opens,
   **Then** the device is in it, plays, records and streams; a device offered through both appears
   once.
2. **Given** a device that reports a range of sizes, **When** the Mode menu opens, **Then** it shows
   the usual sizes inside the range.
3. **Given** a card that declares the wrong color standard, **When** the user changes **Color
   standard**, **Then** the preview, screenshots, recordings and lives show the right colors, and the
   choice is remembered for that device.
4. **Given** **Color range** in Auto, **When** a few stray dark pixels appear in a limited-range
   picture, **Then** the range stays; and when the signal changes, it is judged again.

---

### User Story 3 - A friend on an unsteady connection watches without constant stops (Priority: P2)

A friend watches on a phone or on Wi-Fi. Today the page always plays 0.3 s behind, so an uneven
connection stops it again and again, and a phone whose video memory fills up reloads the stream.

**Why this priority**: it is what friends see of the app, and most watch on Wi-Fi or a phone.

**Independent Test**: play a live through a simulated uneven network and with a small video memory
limit, and count the stops.

**Acceptance Scenarios**:

1. **Given** an uneven connection fast enough for the live, **When** playback stops for lack of data,
   **Then** the page settles a little further behind and the stops cease.
2. **Given** the connection is steady again, **When** time passes, **Then** the page returns step by
   step to today's delay.
3. **Given** a device with little video memory, **When** it fills up, **Then** playback goes on
   without a reload.

---

### User Story 4 - The live's link works on other networks, or says it may not (Priority: P2)

The user goes live from another home. Today the app may ask the wrong router when there are two (a
mesh system), asks once and gives up, takes some routers' confirmation for a refusal, and keeps the
old opening when the PC's address changes. A link that will not work may look fine.

**Why this priority**: a dead link ends the live for everyone outside the house, but the user can
still forward the port by hand.

**Independent Test**: automated tests with simulated routers for each case.

**Acceptance Scenarios**:

1. **Given** two routers that answer, **When** the user goes live, **Then** the port is opened on the
   one that leads to the internet.
2. **Given** a router that does not answer or refuses at first, **When** the live goes on, **Then** the
   app asks again about every minute, and the tag turns to **UPnP** once it works.
3. **Given** a router that reports a conflict with the app's own opening, **When** it is renewed,
   **Then** the link keeps its **UPnP** tag and the opening is removed when the live ends.
4. **Given** a live, **When** the PC's local or IPv6 address changes, **Then** the opening moves to the
   new address and the old one is removed.
5. **Given** an IPv6 link the router did not confirm, **When** the user sees it during a live, **Then**
   an amber tag says so.

---

### User Story 5 - Sound is right with any device (Priority: P2)

The user's card delivers surround, or its sample rate differs from the headset's. Today surround can
put the rear channels in the center and distort, a rate conversion can color the treble, and on an old
Windows per-app sound is silent with no explanation.

**Why this priority**: consoles are often set to surround, and distorted sound spoils the main use;
the rest is slight or rare.

**Independent Test**: automated tests with generated tones, one per channel and per rate.

**Acceptance Scenarios**:

1. **Given** a 5.1, 7.1 or four-channel input and a stereo output, **When** it plays or is recorded,
   **Then** each channel is heard on its own side, voices in the center, with no distortion at full
   volume.
2. **Given** an input and an output at different rates, **When** a steady high tone plays, **Then** it
   sounds steady, and nothing that was not in the source is heard.
3. **Given** a Windows too old for per-app sound, **When** the Audio list of Record or Stream opens,
   **Then** System and the apps are shown as unavailable, with the reason.
4. **Given** a Linux PC whose sound does not go through PipeWire, **When** the audio choice opens,
   **Then** it says PipeWire is required.

---

### User Story 6 - The app fits other Linux desktops (Priority: P3)

The user runs GNOME, Sway, Hyprland, XFCE or a bare window manager. Today the app started with the
system may lose its tray icon; the screen may turn off during a game; **Change** folder may do nothing.

**Why this priority**: each affects some desktops only, and most have a way around.

**Independent Test**: automated tests with simulated desktop services, then a pass on the Linux PC in
KDE and in the other desktops the plan can run there.

**Acceptance Scenarios**:

1. Dropped with FR-028.
2. **Given** the app starts with the system before the panel is ready, **When** the panel appears,
   **Then** the tray icon appears and no window opened.
3. **Given** a desktop without the usual screen saver service, **When** a preview, recording or live
   runs, **Then** the screens stay on where the system offers any way to ask for it.
4. **Given** a desktop without the usual folder picker, **When** the user presses **Change**, **Then**
   another installed picker opens, or the app says there is none.
5. **Given** a desktop with no global shortcuts, **When** the Hotkeys settings open, **Then** the notice
   says the desktop is the reason.

### Edge Cases

- **A screen too tall for a live** (4096 × 2560, for example): reduced and warned of as a wide one;
  3840 × 2160 is not reduced, upright included.
- **A window wider than the limit**: as a wide screen. Resized past it during a recording: the size
  chosen at the start stays, with bars, as today.
- **A saved Native choice on a wide screen**: kept; the video is reduced only while the codec needs it.
- **No codec on the PC takes the size**: the same warning, with each codec's own size.
- **The picture grows past the limit between choosing and starting** (another screen mode, a window
  made larger): checked again at Start.
- **The app's window moves to a screen of the other graphics card**: the preview goes on.
- **A graphics card is disabled or asleep when the encoders are checked**: the others are offered, with
  spec Reliability's rules for an encoder that opens slowly.
- **The encoder is overloaded only for a moment** (a game loading): no notice.
- **A device listed first by the older interface, then by the newer one** (a driver update): the saved
  device is recognized by name.
- **A camera of the older interface that accepts only its current size** (NVIDIA Broadcast): it opens
  in that size unless another is chosen; if the size changes later, **Try again** opens the new one.
- **A size range that includes sizes the device then refuses**: the failed state, as any mode that
  does not open.
- **A PC with both the wrong color standard and the wrong range**: the two settings are independent.
- **A mono input**: heard on both sides, as today.
- **A viewer who pauses or hides the page**: the time away does not count as a stop.
- **Router with UPnP turned off in the app's settings**: nothing is asked, and no amber tag shows.
- **A VPN on the PC**: the internet sees the VPN's address, which is not the router's (FR-021).

## Requirements *(mandatory)*

### Functional Requirements

**Screens, encoders and graphics cards (US1)**

- **FR-001**: Before a recording or a live starts, the app MUST know the largest size each encoder
  takes, and never start one with a size it does not take.
- **FR-002**: A recording or a live whose size the codec does not take MUST be reduced to the largest
  size that fits, in the source's proportions, and MUST NOT be kept from starting nor change codec by
  itself. A live's picture MUST never have a side longer than 4096 px nor a larger area than 4096 × 2304,
  whatever the encoder, as viewers' devices share these limits.
- **FR-002a**: The user MUST be told of it: the Record and Stream panels MUST show a warning (FR-030)
  with the final size, under Codec in Record and under Resolution in Stream, for as long as the choice
  needs the reduction; and a recording or a live started from anywhere else (its key, a notice's **Try
  again**, the toolbar's **Go live**) MUST show a notice once it runs (FR-030).
- **FR-003**: The app MUST consider every hardware encoder the system offers, Intel's low-power ones
  and those of a second graphics card included, each checked as today and tagged with its real maker.
  One whose bitrate cannot be held (FR-007) is left out, except OpenH264 (FR-007).
- **FR-004**: On a PC with two graphics cards, the preview, the capture and the encoding MUST work with
  the screen on either one, with no frame lost for crossing between them. The plan chooses which card
  does what by measuring; on the maintainer's PC the preview and the default encoder stay on the one
  used today unless the measurement shows a gain.
- **FR-005**: When Windows' first way to capture a screen fails to start, the app MUST try the other,
  in both directions.
- **FR-005a**: Before Windows 11 24H2, Windows Graphics Capture gives about 60 frames a second: always for a
  window, and for a screen whose first way failed (FR-005), also when GStreamer changes the way by itself. When more than 60 are chosen, the user MUST be told
  (FR-030): a warning under FPS in the Record and Stream panels, for a window as soon as it is chosen, for a
  screen for as long as a recording or a live holds it that way; and a notice once the recording or the live
  runs, once each: for a window when it was not started from the panel (as FR-002a), for a screen always.
  When the size is reduced too, its notice (FR-002a) shows instead; the panels show both warnings.
- **FR-006**: With AMD and Intel encoders on Windows, a screen's frames MUST reach the encoder without
  passing through the processor's memory where the system allows it.
- **FR-007**: A live's bitrate peaks MUST be held to the same limit with every maker's encoder: at most
  1.5 times the chosen bitrate over any 1 s. OpenH264 is the exception: it passes the limit (2.12 times at
  most, measured) and stays, since it is used only where there is no other encoder (maintainer, 2026-12-28).
- **FR-008**: When more than 5 % of a recording's or a live's frames are lost at the encoder over 10 s,
  the app MUST show a notice (FR-030), once per recording or live, and write the count in the log.
- **FR-009**: A recording's or a live's first frame MUST show the source's picture.
- **FR-010**: An HDR screen MUST be recorded and streamed in standard range with normal content at its
  usual brightness and bright content compressed, not cut, from Windows 11 24H2 on; before it a screen's
  highlights are cut and a window comes out too bright, which the measurements and the pull request MUST
  tell (maintainer, 2026-12-28). The preview's colors MUST be right when the app's own window is on an HDR screen.

**Capture cards and color (US2)**

- **FR-011**: On Windows, the device list MUST include devices offered only through the older interface
  (DirectShow), each device once, and they MUST play, record and stream, with the audio pairing of the
  others. By default (**Auto source**) they MUST open in the format the device has when the list is read, when
  it tells one it lists: such a device may refuse every other size it lists. GStreamer's own path is used; what it does not
  give (compressed and 10-bit modes, the declared colors, a device added or removed while the app runs, so
  no **Disconnected**; no **In use**: a refusal is **Failed**) MUST be listed in the measurements. Accepted
  by the maintainer on 2026-12-28, after the checks of this path.
- **FR-012**: A device that reports a range of sizes MUST offer the standard sizes inside it, plus the
  range's largest. A largest above 4096 × 2160 is only for a choice by hand: the automatic modes MUST NOT take it while
  the device has another mode (maintainer, 2026-12-28).
- **FR-013**: Beside **Color range**, a **Color standard** setting MUST offer **Auto** (default: today's
  rule), **BT.601** and **BT.709**, saved per device, applied at once to the preview, screenshots,
  recordings and lives, and locked wherever Color range is. Its row in the Record panel MUST also be locked while a
  live uses the device, with "In use by the live": the value is the device's, so a change there would change the live too
  (maintainer, 2026-12-28).
- **FR-014**: Color range's **Auto** MUST change only on repeated evidence, and MUST judge again when
  the mode or the signal changes.
- **FR-015**: Color and size conversions done by the processor MUST use more than one core, without
  adding to the preview's latency.

**Viewer page (US3)**

- **FR-016**: After a stop for lack of data, the page MUST play further behind, up to 1.5 s, further still while the
  data left ahead stays too little, and return step by step to today's 0.3 s, a step after each 30 s without a stop in
  which the data came evenly enough for it. A stop MUST NOT go on once enough data has come.
- **FR-017**: Received data MUST be handed to the player together when it piles up, and a full video
  memory MUST be freed of what was already played, without loading the stream again.

**Router and links (US4)**

- **FR-018**: When several routers answer, the app MUST use the one the PC reaches the internet through,
  then prefer one that says it is connected and has a public address.
- **FR-019**: During a live, a router that did not answer, or an opening that was refused, MUST be tried
  again about every 60 s, and the link's tag follow the result. A conflict MUST count as a refusal only
  when the opening belongs to another device. A router that takes only openings without an end, whichever
  error it says so with (725 or 402), MUST get one.
- **FR-020**: When the PC's local IPv4 or its IPv6 address changes during a live, the openings MUST
  follow within 60 s, the old ones removed where the router accepts it.
- **FR-021**: The app MUST also make the public address lookup when the router gave a public address, to
  find a CGNAT the router does not show, at the same moments as today and never when a Public address
  is set (constitution V, 1.5.0; this widens direct link FR-013). When the two addresses differ, IPv4
  MUST show **VPN/CGNAT** in amber (FR-030) with **Copy** on, since a VPN gives the same sign and the link
  may still work. A lookup that fails changes nothing.
- **FR-022**: During a live with UPnP on, an IPv6 link whose opening no router confirmed MUST show the
  amber **No UPnP** tag (FR-030), unless the router says its firewall is off: nothing needs opening then,
  and no tag shows. This replaces "else no tag" in direct link FR-015.

**Sound (US5)**

- **FR-023**: Channels MUST be placed by their real positions when the input and the output differ, in
  the preview and in recordings and lives: the low-frequency channel left out of stereo, levels set so
  that full volume does not distort. Same layouts pass unchanged.
- **FR-024**: The conversion between rates MUST be measured first; if a tone of 15 kHz varies by more
  than 0.5 dB, or anything not in the source is louder than −60 dB, it MUST be replaced by one that
  meets both, adding at most 1 ms to the preview's sound.
- **FR-025**: On a Windows without per-app sound (before version 2004), System and app sources MUST show
  as unavailable with the reason (FR-030), and a recording or a live MUST go on with the others.
- **FR-026**: On a Linux whose sound does not go through PipeWire, the audio choice MUST say that
  PipeWire is required (FR-030) instead of an empty list; video, recording and the live go on without
  sound.
- **FR-027**: Dropped (2026-12-27): no gaps at any normal load ([research.md](research.md) R9).

**Linux desktops (US6)**

- **FR-028**: Dropped (2026-12-27): every desktop checked also offers shared memory
  ([research.md](research.md) R10).
- **FR-029**: On Linux, also:
  - an app started with the system MUST wait up to 10 s for the panel before opening its window
    instead, and MUST show its tray icon whenever a panel appears later;
  - keeping the screens on MUST try every way the desktop offers, X11 without a screen saver service
    included;
  - choosing a folder MUST fall back to another installed picker, else show the existing "No folder
    picker on this desktop".

**Texts**

- **FR-030**: The new texts MUST be these; every other one keeps its text:

  | Where | English | Portuguese (Brazil) |
  |---|---|---|
  | Record and Stream panels: warning | Video reduced to {}: {} limit | Vídeo reduzido para {}: limite do {} |
  | Notice, started by the key | Recording* / Live* · Video reduced to {}: {} limit | Gravação* / Ao vivo* · Vídeo reduzido para {}: limite do {} |
  | Record and Stream panels, under FPS: warning | ~60 FPS: limit of Windows 11 23H2 and earlier | ~60 FPS: limite do Windows 11 23H2 e anteriores |
  | Notice: capture at about 60 | Recording* / Live* · ~60 FPS: limit of Windows 11 23H2 and earlier | Gravação* / Ao vivo* · ~60 FPS: limite do Windows 11 23H2 e anteriores |
  | Notice: encoder overloaded | Encoder overloaded: frames lost | Codificador sobrecarregado: quadros perdidos |
  | Setting: color standard | Color standard | Padrão de cor |
  | IPv4 link, addresses differ: tag | VPN/CGNAT | VPN/CGNAT |
  | IPv4 link, addresses differ: tooltip | Public address differs from the router's: VPN or CGNAT | Endereço público diferente do roteador: VPN ou CGNAT |
  | IPv6 link, not confirmed: tooltip | Inbound IPv6 not confirmed by the router | Entrada IPv6 não confirmada pelo roteador |
  | System and apps, old Windows: detail | Windows 10 version 2004 or later required | Requer Windows 10 versão 2004 ou posterior |
  | Audio, Linux without PipeWire sound: title / detail | Audio unavailable* / PipeWire required | Áudio indisponível* / Requer PipeWire |
  | Hotkeys, no global shortcuts | Works only while CapturaX is focused*: no global shortcuts on this desktop | Funciona só com o CapturaX em foco*: ambiente sem atalhos globais |
  | Latency bubble: estimate's tooltip | Estimate from a reference card and monitor | Estimativa de placa e monitor de referência |

  * marks a text that already exists. In the warning and the notice, `{}` are the final size
  (`4096 × 1152`) and the codec.

**Latency bubble**

- **FR-031**: The latency bubble MUST say that its estimated part comes from a reference card and
  monitor (FR-030); the measured part stays the PC's own.

**Checks**

- **FR-032**: Every fix MUST have an automated test that fails without it, where the other PC, desktop
  or router can be simulated. What was never tried on the real hardware MUST be listed as such in the
  measurements, by requirement, and not reported as working.

### Key Entities

- **Encoder**: its format, its maker, the graphics card it belongs to and the largest size it takes.
- **Device color choice**: per device, the color range and the color standard.
- **Router opening**: the router, the address it leads to, whose it is, and when to try again.
- **Playback delay**: how far behind the page plays, when it last stopped, and when it may shorten.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A 5120 × 1440 and a 7680 × 2160 source start recording and streaming in every codec
  offered, 5 of 5 tries each: at full size where the codec takes it, else at the size the warning gave.
  The live plays in Chrome, Firefox and Safari.
- **SC-002**: On the Windows PC, 60 s of a 1080p60 screen attached to each of its two graphics cards,
  recorded with each card's encoder, lose 0 frames.
- **SC-003**: The preview's latency does not change on the maintainer's PCs: the median of frame ready
  → presented and of the sound's waiting time stay within 1 ms of the build before this spec, on both
  systems, also while recording.
- **SC-004**: 50 of 50 recordings of a screen started on a loaded PC have the picture in their first
  frame, and the test the roadmap names passes 50 of 50 runs under load.
- **SC-005**: A device offered only through the older Windows interface, and one that reports a size
  range, go from the list to a picture with no setting changed; the first also records and streams.
- **SC-006**: With the right color standard chosen, a color bar signal is within 3 levels of 255 of its
  true values in the preview, a screenshot, a recording and a live.
- **SC-007**: On a simulated connection with delays varying up to 500 ms and enough speed, a live of
  3 minutes stops at most 3 times, never after the first minute; on a steady one the page's delay is
  the same as before.
- **SC-008**: Each router case of US4 ends with the right link and tag in its automated test, and no
  opening is left on a simulated router after the live.
- **SC-009**: Each channel of a 5.1 and a 7.1 test signal is heard on its right side with no clipped
  sample at full level, and FR-024's two limits are met between 44.1, 48, 96 and 192 kHz.
- **SC-010**: With each missing Linux service simulated, the app keeps working and shows the state or
  the fallback of US6, with no silent failure.
- **SC-011**: Everything else behaves as before: the automated tests pass on both systems, and the
  earlier specs' manual checks of the parts changed here give the same results.

## Assumptions

- Hardware at hand: the Windows PC has NVIDIA and AMD graphics, each with a screen, which covers two
  graphics cards and AMD's encoder. There is no Intel graphics, laptop, ultrawide screen, second
  capture card or second router: those are simulated and listed per FR-032. No monitor does HDR:
  that is tested on a virtual screen.
- The capture card stays on the Windows PC; the Linux PC uses the webcam and virtual devices.
- Other desktops are tried on the Linux PC only if they can be added without changing its KDE, with the
  maintainer's go.
- **Color standard** is the one new setting. It was decided in the roadmap; a wrong declaration cannot
  be detected from the picture.
- Numbers the roadmap does not give (5 % in 10 s, 1.5 times the bitrate, 10 s for the panel, 60 s for
  the router, 1.5 s behind, the sound's limits) come from the diagnosis or are proposals; a change
  updates this spec first.
- A PC that cannot keep up is told, not helped: the app does not lower the quality by itself.

## Out of Scope

- The "nice" findings that no spec holds (code structure research.md, end of R6), HDR capture cards,
  PCP and NAT-PMP, and another external port on a real conflict among them.
- HDR recordings or lives: the output stays in standard range.
- Cards that need their maker's own software library (Blackmagic's, for example), beyond what they
  offer through the two Windows interfaces.
- A calibration of the latency estimate by the user.
- PulseAudio support (#21).
- An own list of screens on X11 (product F5), macOS, and a lower quality for slow viewers (#18).
- Firewall setup and packaging (#13), frames without the focus on a loaded PC (#20), and the look of
  the settings touched here (#10e, #17).
