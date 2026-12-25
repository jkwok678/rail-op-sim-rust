# Rust Port Plan

Goal: a native desktop version of rail-op-sim in Rust, with [GPUI](https://github.com/zed-industries/gpui) for the interface. It opens the same railway and timetable files as the web app, and the same commands give the same session.

**Decisions agreed 2026-12-24.** Decisions 2 and 4 changed later that day: the port has its own repository, and PRs are few and large. "The web app" below means [rail-op-sim](https://github.com/jkwok678/rail-op-sim). Checked against its code at `12c8a46`, the source of `gpui` 0.3.0 and GPUI Kit 1.1.0, and a throwaway prototype (see [What the prototype showed](#what-the-prototype-showed)).

## In short

- **The engine comes first, and is checked against the TypeScript one.** We record sessions from the TypeScript engine and replay them in Rust. The two states must match exactly.
- **Operate mode is the first thing you can use.** Then the railway builder, then the timetable editor. Each phase ends with an app worth opening.
- **The web app carries on beside it.** It is the reference the port is checked against.
- **It is a handful of large PRs, roughly one a phase.** Each is made of small commits, so it can still be read in pieces, and CI runs far less often.

## Decided

| | Decision | What it means here |
|---|---|---|
| 1 | The port sits beside the web app | Running GPUI in the browser may be tried one day. See [Later, maybe](#later-maybe) |
| 2 | Its own repository | The track art, scenarios and test files are copied from the web app, and `SOURCE.md` names the commit they came from |
| 3 | macOS first, with Windows and Linux easy to add | We build, test and ship for macOS only. The rules in [Keeping Windows and Linux easy](#keeping-windows-and-linux-easy) apply from the first PR |
| 4 | As few PRs as possible | About one a phase, to keep CI runs down. The steps inside a phase are separate commits |

## What has to be ported

Production lines, without tests.

| Area | Lines | What happens to it |
|---|---:|---|
| `shared/railway`: track, map, timetable, RailOS files | 12,100 | Ported closely, except the map's object links and undo |
| `shared/sim`: the engine | 9,200 | Ported line by line |
| `app/editor`, `app/renderer` | 7,100 | Tool rules and geometry ported, Pixi code rewritten |
| `app/lib`, `app/store`, `app/hooks` | 11,000 | Rules ported. Browser, IndexedDB and React code dropped |
| `app/components` | 11,300 | Rewritten in GPUI, with the same wording and layout |
| `app/host`, `app/transport` | 600 | Much smaller: a thread and two channels |

There are also about 3,100 test cases. The 1,600 in `shared` are ported with the module they test. The component tests are mostly tied to the DOM and are replaced.

---

## How it fits together

```
./
  Cargo.toml            workspace, pinned versions, lints
  crates/
    rail-core/          track, map, timetable, validation, files, RailOS import and export
    rail-sim/           the engine: commands in, views and log out
    rail-session/       operate mode without a window: the engine's thread, session state, saves, texts
    rail-editor/        tools, undo, selection, hit testing, map geometry, tutorial rules
    rail-app/           GPUI: windows, panels, painting, saves, sound
    rail-cli/           replays recorded sessions, checks and converts files
  assets/graphics/      the track art
  scenarios/, test-data/  railways and timetables
  tools/recorder/       records sessions from a checkout of the web app (TypeScript)
  traces/               the recorded sessions
```

`rail-core` ← `rail-sim` ← `rail-session` and `rail-editor` ← `rail-app`. Only `rail-app` may depend on `gpui`, and CI checks this. It is the same rule that keeps React and Pixi out of `packages/shared` today, and it lets the others be tested without a window.

### Choices

| Part | Today | Port | Why |
|---|---|---|---|
| Interface | React, shadcn/ui | GPUI Kit: the `gpui-kit` crate, 1.1.0 | One dependency that brings a matching set of GPUI, its platform code, components and icons. See below |
| Map drawing | Pixi | One GPUI `canvas`, with each piece of art baked to an image | GPUI has no sprite scene of its own, and does not need one here. See the prototype |
| Engine host | Web Worker, `postMessage` | A thread, with one channel each way | The view is handed over as an `Arc`, so nothing is copied, checked or sent as changes |
| Message types | `HostToEngine`, `EngineToHost` | The same, as enums | A multiplayer server can still be put behind them |
| Track, commands, actions | Tagged unions | Enums | Direct match, and the compiler checks every case is handled |
| Checking files | Zod | `serde`, then the same plain validators | Messages keep naming the bad field, with `serde_path_to_error` |
| YAML | `yaml` | `serde-saphyr` | To be proved on our files in step A3. `serde_yaml` is no longer maintained |
| Saves | IndexedDB | A folder for each save, written to a temporary file and renamed | Saves can be backed up and inspected, and a crash cannot leave half of one |
| Property tests | fast-check | `proptest` | Same method |
| Interface tests | Testing Library | `gpui_kit::test`, plus screenshots from GPUI's headless renderer | The kit can click and type in real components without a window on screen. The headless renderer worked in the prototype |

### GPUI Kit

GPUI Kit is the project that used to be called gpui-component. It is published as several crates:

| Crate | What it is |
|---|---|
| `gpui-kit` | The one we depend on. It includes the rest and re-exports GPUI itself, so we write `use gpui_kit::*` |
| `gpui-component` | The styled components: buttons, dialogs, selects, sliders, tables, menus, tooltips. Reached as `gpui_kit::component` |
| `gpui-base` | The behaviour under them, without styling |
| `gpui-kit-assets` | The icons |

- We list `gpui-kit` only, never `gpui` or `gpui-component`. Two versions of GPUI in one build would not work together, and this rules that out.
- It uses the official GPUI 0.3.0. Its default feature is called `gpui-pre`, which is an old name for the same thing.
- It also offers `gpui-fast`, another project's faster version of GPUI. We don't need it, as drawing is already quick enough.

### Keeping Windows and Linux easy

- **`rail-core`, `rail-sim`, `rail-editor` and `rail-cli` know nothing about the system they run on.** Their CI runs on Linux, which is also the cheapest.
- **Code for one system lives in one place**, `rail-app/src/platform/`. A check in CI refuses `cfg(target_os)` anywhere else.
- **Shortcuts are written with GPUI's `secondary` key**, which is Cmd on a Mac and Ctrl elsewhere.
- **Every menu command is also in the window.** The Mac menu bar is an extra, not the only way to reach something.
- **Paths come from a crate that knows each system's folders**, and file names for saves avoid what Windows refuses.
- **Fonts are bundled**, so text has the same width everywhere.
- **Once a week, CI compiles the app on Windows and Linux.** Nothing is tested or shipped there. It only stops us finding a year of breakage on the day we want it. Compiling for Windows from a Mac needs extra tools, so this uses GitHub's own machines.

### Two designs that change

**The map becomes an arena.** Today a `Track` points at its linked partner, its named location and its shared `Text`, and they point back. Rust does not allow that shape cheaply. Elements live in slots with stable ids, links between them are ids, and lookups by cell go through an index.

**Undo becomes data.** `effect-journal.ts` records closures over live objects. With stable ids, an undo entry is a slot and its contents before and after. That is one kind of entry for every edit, and it can be compared in tests.

### Matching the TypeScript engine exactly

These are the places where a natural translation gives a different answer.

| JavaScript | In Rust |
|---|---|
| `Map` and `Set` keep insertion order | `IndexMap` and `IndexSet`. The standard `HashMap` is banned in `rail-core` and `rail-sim` by a lint, as its order changes from run to run |
| `Math.log` in `delays.ts`, `Math.exp` in `score.ts` | The `libm` crate, not the standard library |
| `Math.round` rounds halves up | `(x + 0.5).floor()` with a test for the edge cases. Rust's `round` goes away from zero, and a train's delay can be negative |
| `Math.fround` in `score.ts` | Through `f32` and back |
| `x ** 2` | `x * x`. Never `mul_add` |
| `sort` is stable | `sort_by`, never `sort_unstable_by` |
| `localeCompare` in names and references | A collation crate. It only affects the order of lists on screen |
| Numbers in files | `serde_json` with `float_roundtrip`, or the last digit can change on loading |

---

## What the prototype showed

A small app drew the cells of `converted/GB-Midland-Main-Line-South`, the largest railway we have, with 2,892 pieces of track. It ran on an Apple M4 as a release build, at 1400×900 on a 2× screen.

| | CPU time for a frame |
|---|---:|
| Whole railway, art as images | 1.4 ms |
| Whole railway, art as 38,000 rectangles | 3.4 ms |
| Zoomed to 40 px cells, off-screen cells skipped, images | 0.13 ms |

A 120 Hz screen allows 8.3 ms. GPUI leaves plenty of room, so **images it is**.

**What this does not show.** Each cell had random art, not its own. Frames were drawn off screen, because no display was active, so there is no real frame rate yet. The GPU's own time could not be separated from copying the picture back. Step A5 measures all three properly.

It also settled some smaller questions:

- **Tools.** GPUI Kit compiles with the installed Rust 1.101 and no Xcode. It turns on `runtime_shaders`, which is what makes Xcode unnecessary. A clean release build of GPUI and the components took 3 min 18 s.
- **Maths.** Over 200,000 random inputs, the standard library's `ln` gave a different last digit from Node 6,783 times, and `exp` 19,500 times. With `libm` it was 729 and 96. The engine rounds both results, so a real difference should be very rare. Everything else in the engine is `+ − × ÷` and square roots, which are exact on both sides.
- **Track art.** All 344 SVG files contain only rectangles, so they can be baked with a few lines and no SVG library.

---

## Status

Each phase is one PR where that is practical, and each step in it is one or more commits. **Lines** is the TypeScript being ported, without comments or blank lines. **Size** is that divided by about 250, kept as a measure of effort: it is not a number of PRs. For C to F it is a rough guess, as a rewrite does not follow the old line count.

| Step | What | Lines | Size | Depends on | Done |
|---|---|---:|---:|---|---:|
| **A** | **Groundwork** | | **19** | | |
| A1 | Workspace, lints, CI | – | 1 | – | yes |
| A2 | Track pieces: enums, units, link tables, `Track` | 1,650 | 7 | A1 | yes |
| A3 | The map: arena, names and text, platforms, pictures, loading and saving | 1,700 | 7 | A2 | yes |
| A4 | Recording sessions from the TypeScript engine | – | 2 | – | yes |
| A5 | A real railway in a window, measured | – | 2 | A3 | yes |
| **B** | **Engine** | | **48** | | |
| B1 | Timetable types, files, repeats and workings | 1,050 | 5 | A1 | yes |
| B2 | Timetable validation | 1,100 | 5 | B1, A3 | yes |
| B3 | Links, directions, and whether a railway is complete | 620 | 3 | A3 | yes |
| B4 | State, snapshot, clock, random numbers | 800 | 3 | B1 | yes |
| B5 | Graph and occupancy | 470 | 2 | B3, B4 | yes |
| B6 | Signals and crossings | 350 | 2 | B5 | yes |
| B7 | Routes, locking, cancelling, calling-on | 1,370 | 6 | B6 | yes |
| B8 | Log and lateness | 300 | 1 | B4 | yes |
| B9 | Train movement | 560 | 3 | B7 | yes |
| B10 | Timetable running | 1,570 | 7 | B8, B9 | yes |
| B11 | Signaller control | 770 | 3 | B10 | yes |
| B12 | The engine itself, and `rail-cli replay` | 490 | 3 | B11, A4 | yes |
| B13 | Delays, failures and speed restrictions | 350 | 2 | B12 | yes |
| B14 | View, score, Actions Due | 650 | 3 | B12 | yes |
| **C** | **Operate mode** | | **about 35** | | |
| C1 | Engine thread, window, theme, panels, shortcuts | | 7 | A5, B14 | yes |
| C2 | Map layers: signals, points, routes, crossings, failures, smooth trains | | 6 | C1 | yes |
| C3 | Setting routes and clicking the map, tooltips | | 3 | C2 | yes |
| C4 | Operate panel, train list, train menu and dialogs | | 8 | C2 | yes |
| C5 | Warnings, sound, attention lights, log file, score | | 2 | C4 | yes |
| C6 | Saves, autosave, resume, welcome screen | | 9 | C1 | yes |
| **D** | **Railway builder** | | **about 30** | | |
| D1 | Undo, and edits to an area of the map | | 5 | A3 | yes |
| D2 | Add, delete, select, link and name | | 12 | D1, C1 | yes |
| D3 | Speed, length, directions, heatmaps, problem list | | 6 | D2 | yes |
| D4 | Area editing, copy and paste, mirror and rotate | | 2 | D2 | yes |
| D5 | Text, pictures, home view, map image | | 5 | D2 | yes |
| **E** | **Timetable editor** | | **about 21** | | |
| E1 | Service list, all 21 action forms, live validation, undo | | 12 | B2, C1 | yes |
| E2 | Cut, copy, paste, shift, sort, reverse, expand | | 4 | E1 | yes |
| E3 | Text and spreadsheet export, analysis | | 5 | E1 | yes |
| **F** | **Finishing** | | **about 19** | | |
| F1 | RailOS `.rly` and `.ttb` import, `.ttb` export | 1,750 | 9 | B2 | yes |
| F2 | Tutorials, shortcuts list, settings | | 8 | D3, E1 | yes |
| F3 | Signed macOS app and updates | | 2 | C6 | yes |

**Order:** A, B, C, then D and E in either order. A4 and F1 stand alone and can go in whenever there is a gap.

### Rules for every PR

- One PR a phase where practical. Run every check locally before pushing, and push once, so CI runs once.
- One commit a step or module, with its tests in the same commit.
- The commit message names the TypeScript files it ports, so the two can be read side by side.
- A half-ported module is fine if nothing calls the missing half: no `todo!()`.
- A bug found in the TypeScript is ported as it is, then fixed in both at once. Fixing it in Rust alone would break the recordings.

---

## A: Groundwork

**A1. Workspace.**
- `gpui-kit` pinned to an exact version. GPUI is before 1.0 and may break between releases, so an upgrade is always its own PR.
- CI runs `cargo fmt`, `clippy` with warnings as errors, and the tests: the app on macOS, the other crates on Linux. The weekly compile on Windows and Linux is a separate job. CI runs on pull requests only, not again on `main`, and skips changes to documents alone.
- Lints refuse `unwrap`, `expect`, `panic!` and unchecked indexing outside tests. This is the Rust form of our escape-hatch rule. Comments keep the `why:` rule.

**A2 and A3. Track, map and files.** Port `track-data.ts` and the link tables, then the map as an arena, then loading and saving. YAML comes in here, so this is where `serde-saphyr` is proved. **Done when** every railway in `test-data/` and `scenarios/` loads, saves and loads again unchanged, and the TypeScript app opens what Rust saved.

**A4. Recorded sessions.** This is the most important step in the plan, and it is written in TypeScript.
- A recording holds the railway, timetable, seed and chances, then a list of steps. The property tests already use steps of this shape: a command, or some seconds to advance.
- After each step it stores the command's result. Every so often it stores the whole snapshot and view.
- Sources: the random command logs in `arbitraries.ts`, the hand-built railways in `sim-scenarios.ts`, and `signaller.ts` playing Lea Valley with every disruption at major.
- A small set is committed. A weekly job makes new random ones.

**A5. The map on screen.** Draw Lea Valley with its own art, with pan, wheel zoom and pinch zoom. **Go or stop here:**
- It pans the whole railway without dropping frames on a 120 Hz screen, and uses almost no CPU when still.
- Rotated headcodes work. GPUI has **no rotated text**, and ours turn to follow the train. Try drawing each headcode as an SVG, which GPUI can rotate. The fallback is headcodes that stay level.
- Art stays sharp at in-between zooms, with no gaps between cells.

If the map cannot be made good enough, only this crate is lost. The engine crates do not depend on GPUI.

**What A5 showed** (2026-12-24, Apple M4, release build, 1400×900 at 2×).

| CPU for a frame, median / 95th percentile | Lea Valley | Midland Main Line |
|---|---:|---:|
| Panning the whole railway | 0.59 / 0.67 ms | 1.20 / 1.43 ms |
| Panning at 40 px cells | 0.10 / 0.26 ms | 0.12 / 0.21 ms |
| Fast zoom sweep | 2.77 / 6.64 ms | 2.34 / 7.33 ms |

- **Panning:** a 120 Hz frame allows 8.3 ms. On a real 60 Hz screen, frame callbacks held 16.7 ms with a longest gap of 21.4 ms. Three of 600 frames in the fastest zoom sweep went over 8.3 ms. **Nobody has tried a 120 Hz screen yet.**
- **Still window:** draws no frames, and used 0.01 s of CPU in 15 s.
- **Headcodes** turn in all eight directions, drawn as outlines from the bundled font.
- **Art** has no gaps between cells. Diagonals pinch at the corners of cells, because the art itself only touches there.

Nothing here says stop. Left to check by hand: panning at 120 Hz, trackpad pinch, and a side-by-side look with the web app.

**Left for later:** pictures behind the map are loaded and saved but not drawn (D5). The font a label names is ignored, and every label uses Barlow.

## B: Engine

Ported in the order the modules depend on each other, each with its own tests from `packages/shared`. `rail-cli replay` reads a recording, runs it, and names the first step and field that differ. Recordings with no failures pass at B12, and the rest are switched on as B13 and B14 land.

Old web sessions are **not** opened. They live inside the browser and cannot be saved to a file, so the defaults for older versions in `snapshot.ts` are left behind.

**Done when:**
- Every committed recording matches: state, view, log and command results, with numbers equal to the last digit.
- A large run of new random recordings finds no difference.
- The interlocking safety and determinism property tests are ported and pass.
- The Rust engine is at least as fast as the TypeScript one on Lea Valley, which takes about 0.13 ms a step.

**What B showed** (Apple M4, 2026-12-25).
- **Recordings:** all 165 match in every step. So do 3,300 new random sessions, and the 749 that the web engine's own tests play. One small fault turned up in the web engine and was ported as it is: a signaller step over a whole cell can end about 3e-14 m short, so the train covers three cells.
- **Speed**, a whole session, release build against Node 22:

| Session | TypeScript | Rust | Rust, for a step |
|---|---:|---:|---:|
| Lea Valley, calm, 45 minutes | 10 s | 1.6 s | 0.06 ms |
| Lea Valley, every disruption at major, 61 minutes | 57 s | 3.6 s | 0.10 ms |

- **Random recordings** run once a week rather than every night, to keep the CI bill down.

**Left for later:** a service with a fraction for its headcode step or repeat count is refused when the file is opened, where the web app opens it and then lists a problem. A save file is checked for its shape and its railway only, which C6 tightened.

## C: Operate mode

The first version worth giving to someone: open a railway and timetable, and play it.

- The engine thread keeps today's timings: the view 10 times a second, a snapshot every 5 seconds and after each command. The map slides trains between views, as `trainMotion.ts` does.
- The map is its own GPUI entity, so a moving train does not redraw the panels, and typing in a panel does not redraw the map.
- If the engine thread panics, the session ends with a message and the last snapshot is kept, as a failed worker does now.
- Commands, shortcuts and menu items share one list, as `shortcuts.ts` does today. On a Mac they also fill the menu bar.

**Done when** you can play two timetable hours of Llandudno Junction, quit half way, and resume.

**What C showed** (2026-12-25).
- **Two hours of Llandudno Junction**, played by the scripted signaller, saved half way and resumed, end exactly as when played through. A test keeps this so. Another plays the real window on a real engine thread, closes it and resumes in a new one.
- **Damaged saves** are refused instead of crashing or hanging the engine: 20,000 damaged sessions are tried in a test. A timetable with more than 20,000 runs is refused too.
- **Frame times** with trains running, release build, on a busy machine, median / 95th percentile:

| CPU for a frame | Whole railway, panned | 40 px cells |
|---|---:|---:|
| Midland Main Line | 2.8 / 3.5 ms | 0.33 / 0.92 ms |
| Lea Valley | 1.8 / 2.3 ms | 0.34 / 0.64 ms |
| Llandudno Junction | 0.24 / 0.37 ms | 0.10 / 0.20 ms |

- **Differs from the web app:** a session that fails keeps its last good state and offers it again. Files can be opened while a session runs. The map is dragged to pan it, so there is no pan with Space held down.

**Left for later:** the map's grid (D2), "Saved at" in the status bar, and a regular weight of the log's font, as only the bold one is bundled. Nobody has yet heard the warning sound, tried a trackpad, or used a 120 Hz screen.

## D and E: The editors

The rules move to `rail-editor` as plain functions over the document, so they are tested without a window. GPUI only turns mouse and key events into calls to them. `PlacementController.ts` mixes both today, so it is split as it is ported.

**D is done when** the build tutorial's railway can be made from nothing, and undoing every step leaves an empty map.

**What D showed** (2026-12-25).
- **Build from nothing:** a test builds both the tutorial's lessons line and its full scenario through the editor from an empty map, checks them against the scenario file, and undoes every step back to empty. A long random editing session over Lea Valley also undoes back to the original railway byte for byte.
- **Railway mode in the window:** draggable tool bar, add palette with signal aspects, element/area/section/text panels, speed and length heatmaps with unit converter, text and element naming dialogs, pictures behind the map, map grid, home view, connectivity problem stepping, and PNG map image export (plain, grid, directions, and operating).
- **Left for later:** every map label still renders with the bundled Barlow face rather than switching font families, though the chosen family is preserved in the saved file.

**E is done when** the Lea Valley timetable shows the same problems in both apps, and an edited timetable opens in the web app.

**What E showed** (2026-12-25).
- **Same problems:** every timetable in the repository, on every railway, and 1,002 broken copies give the same problems word for word in both apps. Lea Valley was edited with every kind of action, a comment, a rename and a shift, then saved: the web app's code opens it as YAML and as JSON, and lists the same 29 problems.
- **Same exports:** the text list, spreadsheet and analysis of all 12 timetables match the web app's byte for byte, and so do about 50,000 files made from broken copies. `tools/timetable-export-check` compares them.
- **A session belongs to its timetable:** once the timetable is edited, the session that was running on the old one is neither kept nor resumed.
- **Speed:** on Lea Valley, with 564 services, an edit and the frame that shows it take about 32 ms in a debug build.
- **Differs from the web app:** the lists of places and of actions can be searched by typing. The railway and the timetable each remember their own file and format. An unreadable number is marked and not taken up. A timetable with more than 20,000 runs cannot be analysed or exported, and repeats that would make more than 20,000 services cannot be expanded, where the web app would freeze. Picking a cell on the map stops when its action is closed or one of its exits is removed, so a click cannot change the wrong one.

**Left for later:** nobody has yet used the editor by hand in the real window.

## F: Finishing

- **F1** ports the fuzz tests with the importer. Both importers must give the same documents and warnings for the files in `test-data/`.
- **F3** needs a paid Apple developer account to sign the app. Start on it during C.

**What F showed** (2026-12-25).
- **RailOS parity:** `rail-core::railos` and `rail-cli` convert `test-data/Lea Valley.rly` and `test-data/Lea Valley Lines 2022.ttb` to the exact same JSON documents and warnings as the TypeScript importer, and `.ttb` export matches the web app's writer byte for byte (144,733 bytes on Lea Valley). The property/fuzz tests are ported with `proptest`. In the app, the RailOS import dialog converts `.rly`/`.ttb` and picture files, saves JSON/YAML copies or opens them in the editor, and shows collapsible import/export warning notices; Welcome and Open also read `.rly`/`.ttb` directly.
- **Tutorials, shortcuts and settings:** all five interactive lessons (*Run a railway*, *Build a railway*, *Write a timetable*, *Pass two trains*, and *Take control of a train*) live in `rail-session::tutorials`, chain from one to the next, and run behind the floating tutorial card from the Welcome screen or the Help menu. The Settings menu and View menu also let you pick the default save format (YAML or JSON).
- **macOS packaging and updates:** `scripts/bundle-macos.sh` builds `Rail Ops Sim.app` (with `Info.plist`, hardened-runtime `entitlements.plist`, and a generated `AppIcon.icns`), `.dmg`, `.zip`, `SHA256SUMS.txt` and `latest.json`. Locally it ad-hoc signs and verifies with `codesign --verify --deep --strict`; `.github/workflows/release.yml` performs full Developer ID signing and Apple notarization once Apple credentials are added as repository secrets. Help → Check for Updates checks `latest.json` off the main thread.

**Left for later:** signing and notarizing an official macOS release waits on an Apple Developer ID account and repository secrets (documented in [docs/RELEASE.md](docs/RELEASE.md)). Hands-on testing in the real window is still needed for the editors, tutorials, trackpad pinch, warning sound and 120 Hz panning.

## Later, maybe

Neither is planned, and nothing above waits for them. The rules above keep both possible.

- **Windows and Linux.** Turn the weekly compile into full CI, fill in `platform/`, and add installers. Windows matters most, as that is where RailOS players are. It would need its own signing certificate.
- **GPUI in the browser.** GPUI and GPUI Kit both say they support it through WebAssembly. We have not tried it. The first test would be the map from A5 on a web page. The engine thread and the save folder would each need a browser version, so both sit behind a small interface from C1 and C6 on.

---

## Risks

| Risk | What we do |
|---|---|
| The two engines drift apart while both are developed | Recordings are made again whenever the TypeScript engine changes, and the Rust checks fail until it follows. Best to avoid new engine features during B |
| GPUI breaks us between versions | Exact pins, and only one crate uses it |
| GPUI Kit is behind on a GPUI release, or lacks something | It fixes the GPUI version for us, so we wait for the kit. Anything missing is built in `rail-app` |
| Every new feature is written twice | The real cost of having two apps. A feature may land in one first, except in the engine, where the recordings must keep matching |
| It is a long road | Each phase ends with something useful, and A5 is an early chance to stop |
| Slow builds | `rail-core` and `rail-sim` build and test without GPUI |

## Not in this plan

- Multiplayer, the train graph, replay and `.rly` export. They are not in the web app either.
- Retiring the web app.
- Calling the Rust engine from the web app through WebAssembly. It would remove the second engine, and is worth a look after B.

## Licence

The port stays GPL-3.0, as it is derived from RailOS. GPUI and GPUI Kit are Apache-2.0, which GPL-3.0 allows.

## Start here

A1 and A4 do not depend on each other, so they can start together. Then A2, A3 and A5, to reach the go or stop decision as early as possible.
