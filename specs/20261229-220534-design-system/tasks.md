# Tasks: Design System

**Input**: [spec.md](spec.md), [plan.md](plan.md), [research.md](research.md), [data-model.md](data-model.md),
[contracts/elements.md](contracts/elements.md), [contracts/checks.md](contracts/checks.md), [quickstart.md](quickstart.md)

Each code task: read its row in the contracts; build; run quickstart §1 with the logs in `scratch/`; draw the pages it touches (quickstart §2);
commit. The app builds and works at every commit. No text, setting, option, key or Tab order changes (FR-011); a text that moves keeps its
`@tr` as it is, context included. An element keeps the accessible role, name and state of what it replaces. No existing test is removed or
weakened, except the values that data-model changes.

**Pictures** = send the maintainer the pictures in both themes and go on without waiting; a correction folds into its commit.
**Foreground** = tell the maintainer and wait for the go. `[P]` = other files than the open tasks around it. Never stage `scratch/`.
Results go to `measurements.md`, not here.

## Phase 1: Setup

- [X] T001 Write the baseline in `specs/20261229-220534-design-system/measurements.md`: number of tests on Windows, on Linux and in `viewer/` (they never drop), and the literals counted by R3
- [X] T002 Build release of `f449f26f` (the app before this spec) on both PCs, in a worktree outside the repository, and keep the binaries and a copy of the settings they save for T036 to T039; check the free disk space first

## Phase 2: Foundational

- [X] T003 In `app/ui/theme.slint`, add every name of data-model (colors in `Palettes`, measures in `Theme`) with a note on when to use it; the old names stay until T033 (FR-001, FR-002)
- [X] T004 Every pair of R2 and of the new colors in `PAIRS` of `app/tests/contrast.rs`, hover and press included (FR-004, SC-004)
- [X] T005 `app/tests/design_system.rs` with `i-slint-compiler` `=1.18.1` as a dev-dependency in `app/Cargo.toml`: walk the tree, the rules of contracts/checks.md, each failure with file, line, value and what to use, and one list of exceptions with reasons. What is not moved yet is a second list, by file and rule with its count: it fails when the count grows or is higher than what is left. `cargo deny check licenses bans` passes (FR-014, FR-015; R3, R4)
- [X] T006 In the same test, compile every page of `app/ui/previews/`, except the local `tmp-*.slint` (R5)

**Checkpoint**: the names exist, the checks run, nothing looks different.

## Phase 3: User Story 4 - Every element seen on one page (P2)

Before the elements, since each one is judged on it. **Independent test**: open the page and compare it with the mockup.

- [X] T007 [US4] `app/ui/previews/elements.slint` with `ElementsDark` and `ElementsLight`, a section per element, and the shared frame that shows its variants and states; a plain rectangle in `Raised` when its image is empty (FR-013; R5)
- [X] T008 [US4] Pages for what has none, `app/ui/previews/settings-panel-preview.slint` (every category) and `chrome-preview.slint` (toolbar, docks, menus, popovers), and both themes at 760 × 520 and 640 × 360 in the Record and Stream pages. Draw all of them now, as the "before" pictures, into `scratch/`
- [X] T009 [US4] The rule "On the page" in `app/tests/design_system.rs`: an exported element of `app/ui/elements/` that the page does not use fails (FR-016)

## Phase 4: User Story 2 - A new screen is built from existing pieces (P1)

Each task creates its files in `app/ui/elements/`, with every state of FR-007, and adds them to the page. An element that replaces itself moves with
`git mv` and its imports; a copy with another name stays in `components/` until its panel moves.
**Independent test**: a sample settings row and a footer on the page, built only from the names and the elements.

- [X] T010 [US2] The base: `raised`, `focus-ring`, `lock-mark`, `tag`, `tooltip` and `progress-ring`; the 500 ms tooltip delay in one place, used by every element after this
- [X] T011 [US2] `button.slint`: five kinds, three sizes, icon, text or both, `active`, wheel, hold and right press; the red darkens under the pointer (R2)
- [X] T012 [P] [US2] `text-field.slint`: icon, unit, inner button, error with message, number or password input, locked with its reason
- [X] T013 [US2] `menu.slint` on `raised`, items 40 px and 4 px apart, a chosen item with no hover tint; `MenuRow::height` and `MENU_SPACING` in `app/src/ui.rs` read from `Theme`, with their tests (R2, R8)
- [ ] T014 [US2] `select.slint`: plain, titled, icon only, grid, locked
- [ ] T015 [P] [US2] `toggle.slint` in soft orange with an orange knob when on, and `segmented.slint`, whose fill slides in 220 ms and whose text keeps its weight (R9)
- [ ] T016 [P] [US2] `slider.slint` out of `components/slider-button.slint`, holding today's keys (R8)
- [ ] T017 [US2] `popover.slint`: opens by rest, hold, right press or focus; the timers and areas of `popover-button.slint` and `slider-button.slint` in one
- [ ] T018 [P] [US2] `alert.slint`, `notice.slint` (settings and event) and `state-message.slint` (large and compact)
- [ ] T019 [P] [US2] `list-item.slint` and `source-card.slint`
- [ ] T020 [US2] `row.slint`: name, second line, warning, any control as child, flagged, stacked when narrow, the line that fades at both ends; a click on the row acts or not. The warning is the `Alert` of T018
- [ ] T021 [P] [US2] `panel-footer.slint`, `column-heads.slint`, `category.slint`, `tabs.slint` and `dock.slint`
- [ ] T022 [US2] `info-bubble.slint`: the bubble out of `components/info-bubbles.slint`; the layers that place and drag the bubbles stay there
- [ ] T023 [US2] The rules in `docs/design-system.md` (which element for which need, what each color means, how to add one, how to add an exception), linked from `AGENTS.md`; the sample row and footer on the page (FR-003, FR-017)

**Pictures** after T012, T017 and T023.

**Checkpoint**: every element is on the page in both themes, and the maintainer has seen it before the panels move.

## Phase 5: User Story 1 - The same control looks and works the same everywhere (P1)

Each task moves its files whole, removes the copies nobody uses any more, and takes its files off the "not moved" list of T005.
**Independent test**: every panel, menu and dock compared with the page, by mouse and by keyboard, both themes and languages.

- [ ] T024 [US1] Settings: `app/ui/components/settings-panel.slint` and `panel-shell.slint`; recording a key and opening a folder stay as the controls of their rows (FR-010)
- [ ] T025 [US1] Shared by Record and Stream: `device-rows.slint`, `source-cards.slint` and `quality-rows.slint`
- [ ] T026 [US1] Shared by Record and Stream: `audio-list.slint` and `audio-sheets.slint`, dragging a source by its grip included
- [ ] T027 [US1] Record: `record-panel.slint` and `record-button.slint`
- [ ] T028 [US1] Stream: `stream-panel.slint` and `live-button.slint`
- [ ] T029 [US1] The rest of the window: `app/ui/main.slint`, `toolbar.slint`, `title-bar.slint`, `info-bubbles.slint`, and the volume and ambient light popovers. `WindowButton` stays apart, on the list of exceptions (FR-008)
- [ ] T030 [P] [US1] `app/tests/viewer_tokens.rs`: the names and values of `viewer/style.css` against the app's in the light block and both dark ones, no literal below them, the page's own values on a list with reasons, and a planted fault per rule. It lands in T031's commit, seen failing first (FR-012; R6)
- [ ] T031 [US1] `viewer/style.css` with the app's names and measures for each element it shares; the sliding fill in `viewer/src/` only if it needs its position, then `viewer/dist` rebuilt and `node --test` (FR-012)

**Pictures** after each of T024, T027, T028, T029 and T031, at both sizes of T008 and in Portuguese too; the page also at 390 px. A control that is cut or a panel
that scrolls too much at 640 × 360 is told to the maintainer with the picture (plan, Proof).

**Checkpoint**: the whole interface uses the elements.

## Phase 6: User Story 3 - A one-off is caught before it is merged (P2)

**Independent test**: one of each kind of one-off in a panel makes the checks fail.

- [ ] T032 [US3] Search the interface for copies left of FR-005 and FR-006, by what they do and not only by name; remove them (SC-002)
- [ ] T033 [US3] Remove the old names of `app/ui/theme.slint` and the `Rows` global (data-model), and the "not moved" list with its code from `app/tests/design_system.rs`; only the exceptions stay, each with its reason (SC-001)
- [ ] T034 [US3] A planted fault for every rule of contracts/checks.md as a test in `app/tests/design_system.rs`, with the file and line of each message checked, an unused exception and an element missing from the page included (SC-003)

## Phase 7: Checks and close

- [ ] T035 Whole quickstart §1 on both systems, and the pictures of §2 again, compared with the mockup and with T008's "before"
- [ ] T036 **Foreground**, one session on Windows (quickstart §3): every control by mouse and keyboard, the Tab order against T002's build, its settings opened, 125, 150 and 200 %, a theme change with a panel, a menu and a notice open, a locked control during a recording and a live, a field with an error, and the viewer page in Chrome and Firefox and at 390 px (SC-005, SC-006, SC-009)
- [ ] T037 The same on Linux over SSH; clean up after
- [ ] T038 **Foreground**, in the same session as T036: the preview against T002's build on Windows (quickstart §4), in **Lowest latency**, two runs of T002's build first for their variation (SC-007)
- [ ] T039 The Linux half of T038, over SSH. Worse on either system: the sliding fill jumps instead, spec and R9 updated, measured again
- [ ] T040 The maintainer's approval of the elements page, the panels and the viewer page in both themes (SC-008); corrections fold into their commits
- [ ] T041 An agent that did not write the code compares it with the contracts and the sources, everything assumed first, and gets no conclusions; faults fold into their commits. The plan's Proof table is updated
- [ ] T042 `README.md`, `AGENTS.md` Status and `docs/roadmap.md`; what #17, #19 and #22 can now count on written in their entries
- [ ] T043 Handoff, push and pull request, its text with what stays assumed; follow the CI. Merge only when the maintainer asks
- [ ] T044 After the merge: `main`'s run to its end, then the build folders by the disk rule of `AGENTS.md`

## Dependencies

- T001 → T002 → T003 → T004, T005 → T006 → T007 → T008, T009. The page and its rule come before the elements.
- T010 → T011 → T012, T013, T015, T016. T013 → T014. T011 and T016 → T017. T011 → T018 → T020. T010 → T019 (with T015's switch), T021. T022 after T010. T023 last of its phase.
- US1 needs US2 whole. T024 first; T025 and T026 → T027 → T028 → T029. T030 → T031, any time after T003.
- US3 needs US1 whole: T032 → T033 → T034. T035 to T044 need everything before them; T038 shares T036's session.

## Parallel examples

- US2: after T011, T012, T015 and T016 touch different files; later T018, T019 and T021. Each adds its section to the elements page, so commit them one at a time.
- US1: T030 and T031 run beside T024 to T029. US3 and US4: none; they share files.

## Strategy

The stories do not follow their priorities: the page (US4) and the elements (US2) must exist before the panels can move (US1), and the check is strict
only when nothing is left to move (US3). First delivery worth having: T001 to T031. One pull request at the end, as the project's rules ask.
