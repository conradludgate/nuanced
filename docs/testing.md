# Testing Nuanced

The first question for the [desktop milestone](v1.md#first-working-milestone) is whether a reader can follow a connection through an expanded diagram, move one object and trust the resulting Git diff. Test that workflow at three levels. Check the graph and saved bytes in Rust, drive the canvas through GPUI, then inspect the pixels and timing on a real desktop.

## Run the milestone checks

From the repository root, enter `nix-shell` on NixOS. The default suite exercises both layout engines, KDL persistence and GPUI input. The complete suite also needs Git on PATH, fonts and a supported headless GPU renderer. The Git test stages two team directories in a temporary checkout and checks which files change. It never contacts a remote.

```sh
cargo test --locked --workspace
cargo test --locked -p nuanced-desktop snapshots -- --ignored
cargo test --release --locked --workspace -- --include-ignored
tracey query validate
tracey query status
```

[Tracey configuration](../.config/tracey/config.styx) connects [requirements](spec.md) to Rust comments such as `r[impl layout.git]` and `r[verify layout.git]`. Use `tracey query rule layout.git` to inspect an individual requirement. Coverage counts references. Review the assertions to assess behaviour.

GPUI disables debug selectors in release builds. In both profiles the tests record rendered child bounds for tabs and inspector controls during prepaint. The tests click the same content a person sees and recalculate positions each frame.

GPUI 0.3's headless wgpu renderer produced the collapsed, expanded, moved, layers, command palette, catalogue, flow reader, migration comparison, paused transition, allocation, runbook, constraint inspector, workspace, model editing and nested drag frames under `target/frames/` on Linux at 1280 × 780 and scale 1. The capture test compares ten frames with the reviewed PNGs in `docs/`. It ignores channel differences up to 32 and fails if more than 0.1% of pixels change or any 64 × 64 tile has over 96 changed pixels. Failures write a pink overlay to `target/frames/<name>.diff.png` alongside the actual frame. Different font stacks may produce differences. Inspect the actual frame and the overlay before updating a reference. The collapsed, moved, paused transition, allocation and palette captures have dimension and pixel smoke checks only.

For an initial native timing check, run `NUANCED_MEASURE_PAN=1 cargo run --locked -p nuanced-desktop` from the repository root. The window pans automatically and exits. The probe discards 20 warm-up intervals and records 120 GPUI frame callback intervals. A Linux debug run at 1280 × 780 with 11 visible nodes and 13 links gave p50 16.68 ms and p95 17.64 ms. 49 of 120 intervals exceeded 16.7 ms. These numbers include display pacing. Input latency and display pacing with a large graph remain unmeasured.

## Large canvas

`cargo test --release --locked -p nuanced-desktop large_canvas -- --ignored --nocapture` creates a temporary project with 50 expanded copies of a 40-stage template. There are 2,050 boxes and 1,950 wires. With 241 boxes initially visible at 30% zoom, the probe measures editor updates and GPUI drawing commands. It discards five warmup iterations before collecting 21 samples for each gesture. Inspect the captured pan frame in `target/frames/overview.png`.

| Headless Linux release run | Original median | Reduced detail median | Reduced detail p95 |
| --- | ---: | ---: | ---: |
| Pan | 4.83 ms | 1.07 ms | 1.08 ms |
| Zoom | 4.96 ms | 1.07 ms | 1.09 ms |
| Drag | 8.08 ms | 2.73 ms | 2.76 ms |

These are CPU measurements. They exclude GPU readback, display pacing and input latency. The fixture has regular straight wires and a small source catalogue. Measuring real frame rates with crowded diagrams and a large catalogue is still open.

### Additional models

Run the same probe with a larger repository from the Nix shell.

```sh
NUANCED_SCALE_MODELS=200 cargo test --release --locked -p nuanced-desktop large_canvas -- --ignored --nocapture
```

Each additional file declares 25 instances of the 40-stage template, for
205,000 more projected components across 200 models. This stresses graph
expansion and save validation with shared definitions. A repository with
205,000 distinct declarations would require more parsing.

In a headless Linux release run the project opened in 258 ms. Three saves of
a single placement took 5.83, 4.15 and 3.89 ms after reusing unchanged
projections, down from 318, 235 and 228 ms on the same fixture. The active
canvas had 241 visible boxes. Median CPU times for pan, zoom and drag were
1.05, 1.06 and 2.76 ms. These measurements exclude GPU readback and display
pacing. They cannot establish sustained frame rate.

## Request and migration checks

The [flow tests](../crates/kdl/tests/flows.rs) exercise template paths,
failure prefixes, ambiguous references, two logical inputs on one listener
and publication without saving other documents. GPUI tests sketch a
request by clicking real routed edges and reopen the published result.
Playback tests advance a controlled clock, including while paused.

The [migration tests](../crates/kdl/tests/migrations.rs) compare the
historical WebSocket states and capture a draft change from a nested
template. The [runbook](../example/operations/) tests repeated visits,
rollback and a stopped path. Desktop input tests switch from the recorded
run to the alternate destination and back, checking the resolved read target
and that no historical outcome changes.

## Sharing checks

The GPUI clipboard test adds two focus targets, hides a component, saves and reopens the KDL. It copies a link from a 1280 × 780 window, switches tabs and opens the link at 920 × 600. It checks that the camera frames the saved targets and that hidden content remains hidden. The KDL tests also edit focus lists split across files and check that surviving quoted tokens and trailing comments retain their formatting.

## Geometry timing

Run `cargo run --locked --release -p nuanced-core --example geometry -- 500` for a single chain and groups of five under expanded parents. Increase the argument to 2000 for a larger comparison. Each operation has one warmup and 21 measured samples. The drag moves the final node down 20 units, causing its parent to grow in the grouped case. Pan geometry measures only transforming cached points. It excludes GPUI drawing, input processing and frame pacing.

On the development Linux machine the 500-node chain took 5.67 ms median to compute bounds with individual routing calls. Sharing sibling obstacles brought that to 0.26 ms including branch detection and route bounds. The guided detour connects the first and last nodes above the middle sibling. With 2000 nodes this took 49.1 ms median using grid search. Trying each clear right-angle path to the waypoint first reduced that to 0.07 ms. Congested layouts can still require a grid search.

### Constraint and physics workloads

Set `NUANCED_SOLVER=1` when running the geometry example to include a chain with a pin and authored priorities, and a separate chain with one spacing rule and experimental physics. On the 2,000-node chain, replacing all-pairs checks with a sweep and adding independent siblings to Kasuari only on contact reduced median layout time from 45 ms to 1.7 ms for the pin and from 78 ms to 2.6 ms for physics. Large connected sets of constraints can still involve every sibling.

## Workspace timing

Run `cargo run --locked --release -p nuanced-kdl --example workspace -- 100 20` to edit one component label 100 times in a temporary project with 20 other files. The probe verifies the saved label, undoes and redoes one change and saves five placements. It then adds 100 distinct components to the same model and checks the saved model after reopening. The files stay in the temporary directory. In a Linux release run, saving the 100 edits took about 290 ms with repeated parsing. Reusing parsed files and writing the final label took 0.7–1.3 ms. These figures measure repeated replacements of one field. Batching adjacent additions to the same declaration reduced the 100-component save from 48 ms to about 2 ms on the same machine.

## The first regression test

Use a disposable copy of the [connection study](../example/neon/format/) so tests can exercise real file writes. Capture the original bytes of every file. Use the same input for the core tests and the desktop walkthrough.

| Action | Expected observation |
| --- | --- |
| Open the directory offline and generate a view without saved positions | Two proxies reference one compute. Both client paths are visible. Repeating the layout with the same inputs gives the same positions. |
| Open the saved connections layout | Proxy A and Compute are expanded. Proxy B stays collapsed. The A connector reaches PgBouncer. The B route enters Postgres directly. |
| Pan, zoom about the pointer and resize | The same diagram point remains under the pointer during zoom. After resize the displayed connector can still be selected at its new screen position. |
| Drag Proxy A's connector 52 diagram units left | Its local position changes from (462, 100) to (410, 100). The wire follows it. Proxy B's copy of the connector is untouched. |
| Collapse Proxy A while Compute remains open, then reopen it | PgBouncer remains visible. The A connector returns at its edited position. |
| Save, reopen and save again | The first save produces the diff below. The second changes zero bytes. |

```diff
-    place proxy-a.connector 462 100
+    place proxy-a.connector 410 100
```

Compare complete file contents, including comments, whitespace and line endings. A correct picture with an unwanted rewrite still fails. Run the drag at two zoom levels so a screen-pixel delta accidentally stored as diagram units is detectable.

## Fast checks without a window

| Subject | Cases | [Requirement IDs](spec.md) |
| --- | --- | --- |
| File loading | Duplicate local keys, unresolved templates, recursive containment, invalid port direction and unsupported file revisions produce diagnostics at the relevant file and span. Preserve unrelated syntax during layout edits. | `repository.composition`, `component.ports.wiring`, `authoring.diff` |
| Instantiation | The two connectors share a definition but have distinct instance paths. Both routes end at the same compute. Expanding or hiding either proxy leaves the model unchanged. | `component.instances`, `component.sharing`, `view.detail` |
| Layout | Exercise the [collapse cases](design.md#collapse-and-restore-positions), including out-of-order collapse. Verify finite coordinates, parent containment and wire endpoints on their ports. Exercise cycles in the connection graph separately from recursive template definitions. | `layout.collapse.restore`, `layout.collapse.placement`, `layout.collapse.reflow` |
| Interaction | Check diagram-to-screen and inverse transforms at different offsets and scales. Pick the topmost visible target in overlapping hit areas. Cancelled drags leave authored positions unchanged. | `layout.human`, `layout.responsiveness` |
| Model editing | Edit a shared template and fork one declaration. Check the other instance, another view and an unrelated model. Verify the exact reference diff, undo, reload, rejection of cycles and port direction errors, and recovery from a concurrent disk edit. | `model.views`, `model.edit`, `model.template.edit`, `model.fork`, `model.reconnect`, `model.remove`, `model.extract`, `model.extract.layout`, `authoring.graphical` |
| Workspace | Ctrl-click two levels deep, move Token cache, revisit the original view and check both proxies. Save the view and compare the untouched template bytes. Undo and redo in the template, then save all and reopen. | `workspace.documents`, `workspace.navigation`, `workspace.dirty`, `workspace.inheritance`, `workspace.save` |
| Persistence | Check no-op saves, adding a missing placement, reverting a move, external file changes and write failures. A failed save keeps pending edits. Never write transient layout shifts into the model. | `authoring.roundtrip`, `layout.git`, `repository.ownership` |

For generated graphs and interaction sequences, record the seed and retain a small failing example. Inject fixed text measurements into geometry tests. Exercise real font measurements separately in the desktop tests.

Run the same containment, port, fixed-position and collapse checks for each [layout engine](architecture.md#swappable-layout-engines). Allow different engines to choose different coordinates. For a simulation, replay the same input with different numbers of steps per displayed frame and compare settled positions. Switch engines mid-run, deliver a late update from the abandoned job and verify that the scene stays current and saving produces no diff.

## Drive the GPUI canvas

Use GPUI's [testing example](https://github.com/zed-industries/zed/blob/main/crates/gpui/examples/testing.rs) and [test contexts](https://github.com/zed-industries/zed/blob/main/crates/gpui/src/app/test_context.rs) as the starting point. Enable `test-support` for tests. Verify these APIs against the dependency revision selected for the first build.

1. Open a test window with `#[gpui::test]` and `TestAppContext`. Use `VisualTestContext` for window interactions.
2. Inspect a read-only snapshot of the scene used for painting. Locate the connector by instance path. Use the canvas origin, camera and node bounds to calculate a point in window coordinates. A GPUI selector can locate the canvas, but its individual painted nodes need their own identities.
3. Send mouse down, move and up events at those coordinates. Use wheel events for zoom, keystrokes for save and `simulate_resize` for resizing. Include fixed-coordinate boundary and miss tests so the same faulty transform cannot determine both the test input and expected result.
4. Run pending work with `run_until_parked`. For asynchronous layout, wait for the expected revision with a bounded timeout. Exercise an old result arriving after a newer edit. Avoid timing tests with arbitrary sleeps.
5. Inspect the next scene and the saved files. On failure include the input sequence, camera, selected instance, relevant bounds and revisions.

The first harness can live entirely in tests. No remote-control daemon, patched GPUI dependency or running agent is required.

## Visual evidence and performance

At the first painted frame, check whether the selected GPUI build and platform can capture a test window. The upstream [test window](https://github.com/zed-industries/zed/blob/main/crates/gpui/src/platform/test/window.rs) requires a configured headless renderer for image capture. If unavailable, capture the real native window on a designated desktop and report automated pixel comparisons as unavailable on that runner.

Capture collapsed, expanded and post-drag views. Fix the window size, scale factor, fonts and theme for each baseline. Review the initial screenshots for clipped labels, ambiguous port crossings and whether the pooled and direct routes are distinguishable. The [hand-drawn studies](../example/neon/views/) illustrate the intended reading order. Their coordinates and content differ from the test fixture.

Keep geometry assertions portable. Compare images only with a baseline for the same environment. Report the expected, actual and difference images for review. Never refresh a baseline automatically after failure.

Measure real frame intervals and input-to-visible-update latency separately during pan, zoom and drag. Compare first expansion with repeat expansion. Record p50 and p95, the fraction of frame intervals over 16.7 ms, visible nodes and edges, total model size, hardware, graphics backend, resolution and build profile. Use the [scale targets](design.md#keep-navigation-and-editing-responsive) to grow the workload. The small Neon fixture alone cannot establish 60 FPS at the target scale.

## When to run the checks

- **Each change** runs core tests and deterministic GPUI interaction tests. Report unavailable platform tests separately.
- **Rendering changes** add screenshot review on the reference platform. Before release, exercise local file opening, saving and pointer interaction on each supported desktop.
- **Layout and rendering changes** compare release-build timings against the same scenarios on the same machine. Establish repeatability before setting a regression threshold.

For later milestones, add the [release walkthroughs](v1.md#release-walkthroughs-after-the-first-milestone) as separate regressions. Check flow continuity after a port change, distinguish a migration diff from a checkpoint and prove that exploring a rollback leaves the recorded run intact.
