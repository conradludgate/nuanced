# Rust architecture for the first desktop milestone

The [first milestone](v1.md#first-working-milestone) lets a reader open the Neon connection study offline, inspect both routes, change a placement and check the saved diff. The [desktop prototype](../README.md#try-the-connection-study) implements that walkthrough. This document also describes planned refinements.

## Workspace

Start with three crates. The file format and windowing library are both likely to evolve. Keeping their types at the edges lets us test the graph, layout and editing behaviour with plain Rust values.

| Crate | Responsibility | Depends on |
| --- | --- | --- |
| `nuanced-core` | Resolve definitions, project a visible graph, calculate geometry and apply layout edits | No other workspace crate |
| `nuanced-kdl` | Read the draft vocabulary, retain files and source locations, prepare minimal text edits | `nuanced-core` |
| `nuanced-desktop` | Own the project session, local I/O, GPUI windows, input, text measurement and painting | Both libraries |

Keep projection, layout and interaction in separate core modules initially. They share instance identities, ports and coordinate types. A separate rendering framework, command server or plugin API can wait until a second consumer needs one.

## From files to a diagram

```mermaid
flowchart LR
    files[Local files] --> docs[Source documents]
    docs --> model[Resolved model]
    docs --> saved[Authored layout]
    model --> visible[Visible graph]
    saved --> visible
    visible --> scene[Computed scene]
    saved --> scene
    scene --> canvas[GPUI canvas]
    canvas -->|Placement or expansion edit| saved
    saved -->|Explicit save| patch[Text edits]
    docs --> patch
    patch --> files
```

The desktop editor owns a project session. These types separate persistent declarations from the geometry used for a single frame.

| State | Contents | Lifetime |
| --- | --- | --- |
| `Sources` | KDL text and parsed trees with source spans | Shared session baseline and latest saved revision |
| `Catalog` | Unexpanded definitions, reverse template consumers and shared model graphs | Updated by structural edits |
| `Model` | Projected instances, attributes, logical ports, boundary wires and named edges | Immutable for one graph revision |
| `Layout` | Parent-relative positions, visibility, expansion, constraints, guide preferences and saved focus | One editable document per view or template |
| `Scene` and `Routes` | Resolved boxes, anchors, route geometry and bounds | Rebuilt on geometry changes, retained across camera changes |
| `Camera` | Origin and zoom | Per tab, with a separate migration review camera |
| `Gesture` | Current pointer target, grab offset and provisional displacement | Until release or cancellation |

The editor saves placements, constraints, routing and expansion state. An explicit view name or layout link frames the saved focus in the available viewport. A collapsed ancestor represents a nested target. Hidden targets stay hidden. With no visible focus the camera fits the routed scene. Panning, zooming, hover, selection and temporary reflow have no effect on the saved bytes. The [command palette](model-editing.md) also edits the underlying architecture.

## Load and resolve

Start with the [draft-1 study](../example/neon/format/). Open that directory directly. The adapter walks subdirectories in a checkout, skips hidden directories and symlinks, and reads KDL files in sorted path order.

1. Capture the input bytes and source spans. Decode component, template, port, edge, wire and layout declarations. Project attributes into the model and retain paths with template definitions. Resolve named flows and migrations on demand. Report unsupported revisions with the file path. Never rewrite a file just to load it.
2. Collect definitions before resolving references so file order cannot affect the graph. Report duplicate keys, unresolved endpoints, illegal directions and recursive template containment with locations. Connection cycles are valid.
3. Distinguish a definition from an occurrence. Both proxies share the connector definition, but `proxy-a.connector` and `proxy-b.connector` require different placements. Internally use a parent instance and a local child key. Link indices are local to a model revision. Persist named edges or scoped wire endpoints.
4. Preserve supplied TypeIDs. A named layout reference can already identify the connector in this fixture. Opening the project or moving that connector must leave all model files unchanged. A request to copy a missing ID generates a UUIDv7 TypeID on the selected top-level model declaration. The operation participates in undo and requires Save. Nested declarations in a reused template still need their enclosing instance path.
5. Resolve saved layout keys against the model. A missing target gets a diagnostic at its reference. Do not silently apply a placement to another instance with the same display label.

### Trace one connection

[System](../example/neon/format/system.kdl) connects `proxy-a.pooled` to `db.pooled`. With both ends expanded, [Proxy](../example/neon/format/proxy.kdl) maps the source to `proxy-a.connector.pooled` and [Compute](../example/neon/format/compute.kdl) maps the destination to `db.pool.pooled`. The internal `assign` edge continues to Postgres.

For shard B, `db.direct` maps straight to `db.pg.session`. Both routes use the same compute. Collapsing Proxy A hides its internal segment and leaves the outer edge attached to its exposed port. Retain the original edge identity on the displayed segments so a later flow can highlight the same interaction across levels of detail.

## Layout and interaction

The [Rust layout engine survey](layout-engines.md) compares alternatives to the baseline below and proposes a test using the two Proxy instances.

**Projection.** Walk expanded instances and expose their ports and internal wiring. Stop traversal at collapsed boundaries. Resolve the visible graph before placing nodes. Keep camera-dependent culling separate so merely panning across the diagram does not rearrange it.

**Placement.** Start with deterministic left-to-right layers. Group strongly connected components for ranking so a cycle cannot stall the pass. Use stable keys to break ties. Measure child boxes before sizing a parent. Apply saved offsets in the parent's coordinate space and use generated positions for the remaining children. Route short orthogonal segments between boundary anchors. This is a baseline to evaluate against the [visual studies](../example/neon/views/).

**Expansion.** Use free space first and displace nearby siblings only where needed. Keep authored offsets intact. Recompute from the current expansion set and authored inputs rather than accumulating the last frame's displacement. With unchanged inputs, closing and reopening a branch should reproduce its layout. If a new placement collides, keep the edited node under the pointer and resolve the surrounding space on release. Surface unresolved overlaps for review.

**Input.** Transform window coordinates into canvas coordinates and invert the camera transform before hit testing in reverse paint order. Zoom about the cursor. During a drag retain the original grab offset, preview the new position and update attached segments immediately. On release convert the position back to the parent's local coordinates and record one placement edit. Escape discards the preview. A full graph layout on every pointer move would put layout latency directly into dragging.

### Swappable layout engines

Define an internal Rust `LayoutEngine` trait in `nuanced-core`. Select engines independently for initial placement and subsequent adjustments. For example, a layered engine could seed a view and a physics simulation could make room for an expanded Proxy. Start with the baseline above behind this interface. Runtime plugin loading and a file format for engine settings can wait.

Each request includes the visible hierarchy, stable instance and port identities, measured sizes, authored offsets, fixed nodes, affected region and a deterministic seed. The core supplies the starting geometry for adjustments. An engine starts a job that can emit intermediate placements and finishes with a result. A batch engine returns one result. A simulation keeps velocities and other private state within the job and advances in bounded steps.

Results use parent-relative coordinates keyed by instance. Engines may supply routes for the same geometry. The core checks containment, fixed positions and port attachments, routing missing or invalid segments itself. It owns projection, drag previews, undo and persistence. Switching engines cancels the current job and leaves authored data intact.

## GPUI and scheduling

Use a GPUI root view to own the session and dispatch actions. Use regular elements for project controls and a custom canvas for diagram content. GPUI's [canvas API](https://github.com/zed-industries/zed/blob/main/crates/gpui/src/elements/canvas.rs) passes prepaint state to paint. Prepare the visible slice of the scene and text runs for the frame there. Paint edges, component bodies, ports, labels and interaction overlays in a consistent order, keeping boundary wires visible inside expanded containers.

Keep GPUI handles and text shaping on the UI side. Supply measured sizes to the core. Paint and hit testing must use the same scene and camera. Expose a read-only snapshot of those values to tests.

Start with synchronous pure layout on small fixtures. Read and parse files off the UI thread. When layout becomes expensive, submit immutable inputs to a worker and tag results with a job ID and model, layout and measurement revisions. Display at most the latest valid update per frame. Drop stale results and retain the last usable frame while waiting. Camera changes need only a redraw. An active drag takes precedence over a pending layout result.

## Shared model edits

A `model` key selects a resolved graph. Views referencing the same key share an immutable Rust `Arc<Model>` for that revision. Each template has its own local graph. The core catalog stores unexpanded definitions and a reverse index of template consumers. A structural command creates a candidate definition and resolves its graph and any consuming graphs. Unrelated views retain their existing graph allocations. Only a valid candidate replaces the current workspace. During save validation,
the adapter decodes declarations from the candidate source. The catalogue
reuses a graph when its definition and all dependent templates still match
the session baseline. A removed template also invalidates its previous
consumers. Projection is still synchronous.

The [history](../crates/core/src/history.rs) records layout deltas and structural operations in one stack per document. Each structural operation has a stable position in the shared timeline, with separate flags for its current and saved states. Undo and redo validate the prospective state before moving an entry between stacks. A failed step stays available for retry. Closing and reopening the project ends the history.

The KDL adapter keeps the session's initial source and catalog alongside the latest saved bytes. Save materialises the current tab's structural operations and the other tabs' saved operations in their original order. Save all uses every active operation. Undoing a saved addition can therefore restore the exact initial bytes, including comments and formatting. Forks capture both a typed definition and source-only details at edit time. Redo can restore the same fork after the original template changes. Replaying long histories on save and structural undo remains a scaling concern.

## Following a request

The [flow reader](../crates/kdl/src/flows.rs) scopes template steps to an
instance and expands an optional prefix from another example. The
[resolver](../crates/core/src/flow.rs) walks port wiring on both sides
of each step. Two adjacent steps must meet at the same component. A
boundary with multiple possible continuations currently returns a diagnostic.

The desktop tracks the selected occurrence within the full path. It projects
visible occurrences whenever the scene changes. A repeated edge can have
several distinct step numbers. Hiding unrelated paths adds temporary filters
to the resolved layout. The saved view stays untouched. The reader rebuilds
indices when its model revision changes. Sketches store names so model edits
cannot silently redirect an old index to an unrelated edge.

## Historical review

[Checkpoint capture](../crates/kdl/src/migrations.rs) expands the current
model into a standalone inline definition and checks the parsed result
against the source graph. Publishing a checkpoint or flow updates the disk
revision and the source baseline for future history replay. Other pending
edits keep their previous saved state. Publication is explicit and outside
the tab's undo stack.

The [planner](../crates/core/src/migration.rs) computes one set of slots
for every component in the migration. It routes each state independently.
A comparison creates a separate scene containing both endpoints of a
retargeted connection and the components from the selected pair. Matching
uses scoped keys. A key rename currently appears as removal and addition
even when the instance ID is unchanged.

A path or recorded run stores visits to checkpoint keys. The review cursor
tracks the occurrence within the path, including retries at the same
checkpoint. Selecting a request resolves it against each visited model.
The [reviewer](../crates/desktop/src/review.rs) owns its own camera and
selection. Explicit promotion writes a [canonical reference](../crates/kdl/src/canonical.rs)
to a named checkpoint. It never copies a flattened graph over a working
model. A bare launch starts in the canonical review. An explicit view,
a layout link or an interrupted save opens the editor directly.

## Save a placement

Keep the last saved layout alongside the editable one. Derive the net change on explicit save, so a move followed by a move back produces an empty diff.

1. Ask the KDL adapter for replacements against the original source spans. Change only the affected numeric tokens. For new placements, insert a declaration in the owning layout using adjacent indentation. Preserve comments and unknown declarations.
2. Reparse the candidate text and verify the intended layout change. Check the loaded file against disk before replacement. On a detected conflict, retain the pending edit and offer reload or retry. Never silently overwrite a known external change.
3. Write via a temporary sibling file and replace the target on success. Refresh source spans and the saved baseline only after the write succeeds. If edits arrived during save, keep those later changes pending.

The [workspace](reactive-layout.md#try-the-workspace) keeps one editable document and one saved baseline per layout or template. Template tabs address internal components relative to the template root. Boundary wires remain visible in the enclosing diagram. The editor resolves the active view on tab activation against the current in-memory documents. A hidden tab needs no background rendering. On activation it gets fresh inherited defaults, including after undo or redo. Instance overrides apply last. The dependency indicators follow the model hierarchy even through collapsed groups.

Save validates a candidate built from the active document and every other document’s saved baseline. Save all uses all current documents. The writer excludes cached template defaults and generated positions from both. A view that overrides a brand-new unsaved template constraint needs that constraint saved first or a Save all, so the files on disk remain loadable.

## Implementation order

| Step | Deliverable | Evidence before moving on |
| --- | --- | --- |
| 1 | Pin a compatible GPUI revision and bring up a native window with a labelled node | Run an input test and capture the first frame. Record the screenshot backend and any platform limitations. |
| 2 | Load the connection study and resolve typed references | Show that both routes resolve to one compute through different ports. Exercise invalid inputs with file diagnostics. |
| 3 | Generate and paint the collapsed scene | Inspect the first diagram and verify hit testing after pan, zoom and resize. |
| 4 | Expand independent branches and restore a saved layout | Check the two visible routes and all four collapse cases. |
| 5 | Drag, save and reopen | Pass the [one-coordinate regression](testing.md#the-first-regression-test) and the external-edit conflict test. Record initial frame timings. |

### Implementation notes

The adapter decodes KDL. The core resolves definitions and checks endpoints. It uses fixed box dimensions. The desktop caches diagram-space routes and their bounds for Fit, pan and zoom. Moving geometry invalidates the cache. Animated frames compute transient routes. The painter skips offscreen nodes and wires before shaping labels or building paths. The built-in engine breaks cycles in declaration order. Both [engines](../crates/core/src/engines.rs) run synchronously per visible container. The desktop owns one active engine. Kasuari solves sibling constraints after optional fixed-step physics. On large levels, independent siblings stay at their requested coordinates until they touch another box. A sweep finds contacts in the less crowded direction and restores declaration order before applying forces and constraints. Unconstrained siblings search for nearby free space on both axes, leaving authored positions intact. The router searches around obstacles. Worker scheduling remains future work.

The [save adapter](../crates/kdl/src/save.rs) shares parsed KDL trees across candidate states. Replacing source text refreshes its token spans. Replay coalesces successive labels for the same local declaration after selecting the revision to save. It verifies all affected layouts and checks project files before replacing each changed fragment with best-effort rollback. The [storage layer](../crates/kdl/src/storage.rs) keeps [manual recovery copies](reactive-layout.md#recover-an-interrupted-save) through a multi-file replacement. It cannot exclude a concurrent writer in the interval between comparison and rename.
