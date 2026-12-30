# Quickstart: Design System

## 1. Automated, both systems

```text
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test --workspace
cd viewer && npx tsc && node --test
```

## 2. The look, without opening a window

```text
slint-viewer --component ElementsDark  --screenshot elements-dark.png  app/ui/previews/elements.slint
slint-viewer --component ElementsLight --screenshot elements-light.png app/ui/previews/elements.slint
```

The same with each panel's page, in both themes, at 760 × 520 and at 640 × 360. Compared with the mockup, then shown to the maintainer.

## 3. The app, foreground (warn the maintainer first; one session)

- Every panel, menu, dock and the toolbar by mouse and by keyboard, both themes and languages, 640 × 360 and maximized, 100 % and 150 %.
- The order of Tab in each panel is the one of `main`'s build.
- Settings saved by `main`'s build open the same; each one changes and is kept.
- The viewer page in Chrome and Firefox and at 390 px: password, settings, volume, light, both themes.

On Linux the agent does the same over SSH.

## 4. The preview against `main`

As source fixes T035 and T036: release builds alternated, `--test-video 1920x1080@<fps> --windowed --stats --no-audio`, the median of
`ready_ms`, the longest gap and `repl`; with a panel closed, and with one open while a segmented control changes every second. No worse
than `main` beyond the difference between two runs of `main` (SC-007).
