# From the diagram to Rust

[nuanced-desktop](../../crates/desktop/src/main.rs) owns the GPUI editor and the export entry point. [nuanced-kdl](../../crates/kdl/src/lib.rs) manages project documents. [nuanced-core](../../crates/core/src/lib.rs) supplies the graph, history and geometry shared by those paths.

## Project files and loader
<!-- documents: files -->
<!-- documents: @loader -->
<!-- documents: @loader/sources -->

[Project::open](../../crates/kdl/src/lib.rs) checks for recovery files and reads the KDL files in sorted order. Sources keeps the text and parsed documents together so later edits can address the original spans.

## Model catalog and view bindings
<!-- documents: @loader/catalog -->
<!-- documents: @loader/layouts -->

[Catalog](../../crates/core/src/catalog.rs) resolves definitions and template instances. The [layout reader](../../crates/kdl/src/layouts.rs) binds saved views to models. All five views here use the same anonymous model.

## Canvas and commands
<!-- documents: user -->
<!-- documents: commands -->

[Editor](../../crates/desktop/src/main.rs) handles pointer gestures and shortcuts. The [palette](../../crates/desktop/src/palette.rs) dispatches commands for the current context. The diagram shows a representative entry point for each action.

## Selection and relaxation
<!-- documents: @physics -->
<!-- documents: @physics/gesture -->
<!-- documents: @physics/simulation -->
<!-- documents: @physics/preview -->

The [desktop session](../../crates/desktop/src/relax.rs) captures the selection and advances the [fixed-step solver](../../crates/core/src/relax.rs). Each step updates a temporary scene. Release submits changed local positions together. Escape rebuilds from the unchanged layout.

## Validating and recording changes
<!-- documents: @session/edits -->
<!-- documents: @session/history -->

[Project edits](../../crates/kdl/src/editing.rs) check the proposed change and use [history](../../crates/core/src/history.rs) to record it. A group relaxation produces one layout change. Undo applies the previous revision.

## Active project and resolved view
<!-- documents: @session -->
<!-- documents: @session/project -->
<!-- documents: @session/resolve -->

[Tabs](../../crates/desktop/src/tabs.rs) switch documents in the live project. [Project::resolved](../../crates/kdl/src/workspace.rs) combines template defaults with instance placements. Editor::rebuild applies temporary flow visibility before arranging the scene.

## Flow playback
<!-- documents: @reader -->
<!-- documents: @reader/steps -->
<!-- documents: @reader/reader -->

[Project::flow](../../crates/kdl/src/flows.rs) expands named paths. The [core resolver](../../crates/core/src/flow.rs) checks connectivity through port wires. The [desktop reader](../../crates/desktop/src/flows.rs) tracks the current step and projects it onto the visible scene.

## Seed and placement
<!-- documents: @geometry -->
<!-- documents: @geometry/seed -->
<!-- documents: @geometry/solve -->

[Layered or Graphlay](../../crates/core/src/engines.rs) seeds each expanded group. [Placement](../../crates/core/src/layout.rs) applies authored coordinates and handles overlaps. [Kasuari](../../crates/core/src/solve.rs) handles constrained sibling groups.

## Routing, painting and export
<!-- documents: @geometry/router -->
<!-- documents: canvas -->
<!-- documents: export -->

[Routing](../../crates/core/src/routing.rs) builds paths between ports. The [GPUI painter](../../crates/desktop/src/paint.rs) draws the visible scene. [Headless export](../../crates/desktop/src/export.rs) uses Layered and the resolved project on disk to write SVG or PNG.

## Preparing a save
<!-- documents: @writer -->
<!-- documents: @writer/patch -->
<!-- documents: @writer/verify -->

[Project::persist](../../crates/kdl/src/save.rs) replays edits for the requested documents, updates source spans and checks that the resulting layouts and model graphs round trip before publishing.

## Disk checks and publication
<!-- documents: @writer/check -->
<!-- documents: @writer/install -->
<!-- documents: disk -->

[Storage](../../crates/kdl/src/storage.rs) checks the file set and original bytes, stages changes and checks each destination again during installation. The conflict flow ends at the first check. A later failure can trigger rollback. Multi-file saves prepare recovery copies.

## Code and docs
<!-- documents: @lookup -->
<!-- documents: @lookup/query -->
<!-- documents: @lookup/scan -->

[Backlink discovery](../../crates/kdl/src/backlinks.rs) derives targets from the selection, then searches project-local comments and Markdown markers. Selecting Backlink scan finds this paragraph.

## Template consumers
<!-- documents: @lookup/catalog -->
<!-- documents: @lookup/usage -->
<!-- documents: results -->

[Project::catalogue](../../crates/kdl/src/catalogue.rs) finds template definitions and consumers, including structural drafts. The [catalogue palette](../../crates/desktop/src/palette/catalogue.rs) presents matches for both catalogue and documentation searches.

## Starting a run
<!-- documents: procedure -->
<!-- documents: run -->
<!-- documents: checkpoints -->

[Project::start_run](../../crates/kdl/src/procedures.rs) binds distinct top-level components to procedure roles and publishes a migration document. [Migration loading](../../crates/kdl/src/migrations.rs) also accepts previously authored checkpoints. Try the [operations example](../operations/).

## Comparing checkpoints
<!-- documents: @review -->
<!-- documents: @review/migration -->
<!-- documents: @review/plan -->
<!-- documents: @review/panel -->
<!-- documents: diff -->

The [migration planner](../../crates/core/src/migration.rs) plans across checkpoints and computes differences. The [review panel](../../crates/desktop/src/review.rs) chooses visits and presents the comparison separately from the working diagram.

## Live rollout labels
<!-- documents: provider -->
<!-- documents: @review/watch -->
<!-- documents: @review/labels -->

The [watcher](../../crates/desktop/src/allocations.rs) polls an external file off the UI thread. [Allocation data](../../crates/kdl/src/allocations.rs) supplies labels for matching rollouts in the review. The provider owns that file. Try the [rollout example](../rollout/).
