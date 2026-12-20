# Reactive layout milestone

Use the same architecture for several diagrams and keep the author's instructions separate from derived geometry. Each step has an observable check.

| Step | Walkthrough | Tracey |
| --- | --- | --- |
| Composition | Open two named views of two template instances. Change one gap and inherit the rest. | `layout.template`, `layout.instance`, `layout.composition` |
| Constraints and physics | Drag one aligned instance and follow its neighbour. Pin one, relax the selection and try a conflicting rule. | `layout.constraints`, `layout.drag`, `layout.drag.reflow`, `layout.physics` |
| Reactive expansion | Expand and collapse in different orders. Interrupt the transition and check final positions. | `layout.motion`, `layout.collapse.reflow` |
| Routing | Move an obstacle and check that a link follows its requested side and port. | `layout.routing` |
| Visual editing and saving | Inspect tethers, adjust a constraint, undo and save. Check the diff and repeat after an external edit. | `layout.inspector`, `layout.multifile` |
| Workspace | Follow a nested template, edit it and save a consuming view independently. | `workspace.documents`, `workspace.navigation`, `workspace.inheritance`, `workspace.dirty`, `workspace.save` |

## Try the workspace

Run `cargo run --locked -p nuanced-desktop -- example/reactive` from the workspace root. On NixOS enter `nix-shell` first. Use a disposable checkout for save experiments.

![Holding Ctrl with unsaved changes in Authentication](workspace.png)

1. Hold **Ctrl** to highlight instances with a template. Click the header of Proxy A while holding Ctrl to open **gateway**. Ctrl-click Authenticate to open **authentication**. A diamond identifies a template tab. Opening another instance of the same template returns to that tab.
2. Drag Token cache down and leave the tab unsaved. Return to **review**. The amber dot on the authentication tab marks an edit. Dots on both proxies mark a dependency, even when collapsed. Release Ctrl and hover a marked component to see the affected template names in the status bar.
3. Drag Client. **Save** writes the review alone. Its tab becomes clean while the template and instance dots remain. Undo the move in authentication to clear them or choose **Save all documents** in Commands to persist both documents.
4. Drag a child inside Proxy A in review. Its position is local to this view. In the constraint inspector select the child and choose **Restore default position** to resume inheriting its placement. Expansion stays local in each view.
5. Use **Go back**, **Go forward**, **Redo last edit** or **Close current tab** in Commands. A tab retains its camera, selection and edit history. Save or undo pending changes before closing a tab.

## Try the inspector

![Proxy A and Proxy B aligned in the constraint inspector](constraints.png)

1. Open **Commands → Open constraint inspector**. Click blank space to see all rules or select a component to narrow the list. Purple dashed lines show relationships. The Proxy B to database wire starts with automatic routing.
2. Drag the header of Proxy B to the right. The left edges stay aligned. Ghost outlines show previous positions. The solver moves A with B and the editor records B's placement. Undo the move.
3. Select Proxy A and choose **Pin**. Try the same drag. Required alignment and the pin now restrict B's horizontal movement. Undo the pin. Collapse A and watch B maintain the specified gap below it.
4. Select a child and choose **Align left**, **Align top**, **Right of** or **Below**, then click a sibling. The first selection is positioned relative to the second. Escape cancels picking. Change a gap in increments of eight units. Click the strength to cycle it. Amber marks unmet soft relationships and red marks conflicting required ones. Disable a rule to suspend it, remove a local rule or restore an inherited default.
5. Drag a port vertically to set its anchor. Double-click the port to restore automatic alignment. Choose **Route … past** on a source, click another sibling as the obstacle, choose a side in the inspector and drag the square to adjust clearance. Double-click the square to remove the guide. Both resets support undo. Moving less than four screen pixels along the relevant axis leaves the setting unchanged.
6. Search for **Open layout overview**, then return to **review**. Each layout retains its own pending edits and undo history. **Save** writes the active view. Check `git diff -- example/reactive` and reopen. The command palette also switches seed engines for the session.

### Dragging inside a container

Drag the **Authenticate** header down inside Proxy A. Proxy A grows and Proxy B follows, keeping the 56-unit gap. The wire from Proxy B to the database follows its port. Drag back to shrink the stack or press Escape to cancel. Try moving **Token cache** to resize both Authenticate and Proxy A. Releasing saves only the dragged component’s local placement in the pending edit.

![Dragging Authenticate down with the previous positions outlined](reflow.png)

Each pointer move starts from the geometry at mouse down. The editor resolves sibling groups up the tree until a container stops changing size. It carries each moved group’s contents along, then refreshes port alignment. Release reruns the selected seed engine. Physics only runs on request.

## Layout files

The [example](../example/reactive/) keeps `review`, `overview` and the gateway template layout in separate files. The [region model](model-editing.md) can span multiple files. Both views reference it with `model=region`. The first named layout in sorted file order opens by default. Names beginning with `@` are reserved for template tabs. A template without a layout starts with generated positions. Its first save creates a separate file such as `authentication.layout.kdl`. Existing projects may still use several blocks with the same layout name across files. A duplicate placement, expansion, rule key, override, anchor or route produces a diagnostic. Each file begins with `nuanced "draft-1"`.

```kdl
template-layout gateway {
    right-of outbound pool auth gap=36
    align-top row pool auth strength=strong
}
```

References inside template rules resolve in the instance's scope. Put the template layout alongside the template or in another directory. A view can override the gap, strength or disabled flag separately. The rule key stays stable if its position in the file changes. A missing target fails to load.

```kdl
layout review {
    override proxy-b outbound gap=64
    align-left column proxy-b proxy-a
    below stack proxy-b proxy-a gap=56
    pin origin client 0 160
    anchor db.direct 0.75
    route direct below=proxy-a gap=24
}
```

| Declaration | Meaning |
| --- | --- |
| `align-left key a b`, `align-top key a b` | Match the specified edges of siblings. An optional signed gap offsets A from B. |
| `right-of key a b`, `below key a b` | Place A beyond B's current extent by the specified gap. A zero gap means touching edges. |
| `pin key a x y` | Keep A's top left at the given parent-relative position. |
| `strength=required`, `strong`, `preferred` | Required by default. Strong suggestions outweigh authored stays, preferred ones outweigh generated stays. Add `disabled=#true` to suspend a rule. |
| `anchor component.port fraction` | Set the vertical fraction of the appropriate side between 0 and 1. |
| `route edge below=component gap=24` | One guide per named edge. Choose above, below, left or right and a gap of at least 4. Use fully qualified references inside nested groups. |
| `place proxy-b 310 464 priority-x=1` | The editor marks which placement most recently drove a constrained axis. Higher priorities win over earlier stays. An x-only edit lets the y relationship react to height changes. |

The KDL snippets illustrate optional settings. Each declaration should occur once in its layout.

## What the experiment showed

The built-in layered engine or Graphlay seeds each open group. Nuanced resolves siblings bottom up. Kasuari handles linear equalities and containment bounds. Geometry selects separation directions for up to four collision passes. Incompatible required rules are flagged. Review those conflicts before saving. Overlap resolution is best effort for crowded or contradictory layouts.

## Relax a selection

Open the [Neon atlas](../example/neon/atlas/) to try the demo or [record it locally](../example/neon/atlas/README.md#record-the-demo). Shift-drag a rectangle around the boxes you want to move. Only fully enclosed components count. Enclosing a container moves its contents as a unit. To adjust the contents independently, start inside the container. A normal click selects one component. Clear the selection with Escape to target the entire visible diagram.

Hold **R** to relax and release to stop. Press **Escape** during motion to cancel. **Relax layout** in the palette runs 120 steps. Either gesture produces at most one undo entry. Save writes only the changed placements and any normal layout priorities. The springs disappear when the gesture ends.

The [interactive solver](../crates/core/src/relax.rs) takes fixed steps at 60 Hz with up to eight steps per frame. Nearby sibling edges, centres and port heights attract. Link tension, clearance and a weak pull towards the starting positions compete with that alignment. Each axis can move at most four diagram units per step. Required and strong constraints reserve the axes they control. Children stay within their starting container during the preview. On release, the normal layout pass fits the container to its children again and resolves constraints, so bounds and generated placements can adjust.

The earlier [48-step collision experiment](../crates/kdl/tests/reactive.rs) remains available for core benchmarks.

The [model editing example](model-editing.md) shows two routing cases. The return wire from the database to Client uses a clear lane with room for the arrowhead. Fit includes the lane. Pool sends the same output to Metrics and the parent boundary. The solver leaves extra space for the split when placing a generated sibling. A dot marks the shared junction. Authored positions and required constraints take precedence.

The router tries an orthogonal path first, then searches a grid around sibling bounds when a guide or obstacle requires a detour. An obstructed waypoint falls back to automatic routing. When no path can be found the initial route remains visible. Dense diagrams can still have crossings. Routing, solving and painting run on the UI thread.

## Saving and recovery

Existing declarations stay in their owning fragments. New entries go into the first block of that layout. Only changed tokens, inserted entries and removed entries are patched. Instance edits never rewrite template defaults. Reset layout clears positions, axis priorities and expansion state, leaving constraints, guides and anchors in place.

The editor reparses and compares the composed candidate, stages replacements and backups, then checks the project's KDL file list and original bytes before publishing. On an external change it leaves pending edits in memory. Preserve those edits before closing. A later replacement failure triggers best-effort rollback. Replacement is atomic per file. A process crash or a concurrent write after the check can still leave inconsistent files.

### Recover an interrupted save

When a save changes multiple files, Nuanced prepares a hidden `.nuanced-recovery-…` directory in the project root. A successful save or complete rollback cleans it up. An interrupted replacement or failed rollback can leave a `PENDING` marker. Opening the project reports the directory, even if the current KDL no longer loads.

1. Check that another editor is not still saving. Keep a copy of your current working tree.
2. Compare the recovery directory's `before/` and `after/` trees with the project. They contain only the affected paths. A file present only in `after/` was being created. One present only in `before/` was being removed.
3. Reconcile the desired changes and any independent edits in the working tree. Reopen the project and review the diff. Move the recovery directory outside the project after verifying the result.

The editor never automatically applies a recovery directory. It can contain sensitive project data. A local ignore file keeps the copies out of ordinary Git staging. This mechanism covers process interruption during file replacement. It makes no guarantee about power loss or disk failure.

## Visibility in a saved view

Select a component and open **Commands**. Search for **Hide component** to hide it or **Hide edge** or **Hide wire** to choose an incident connection. Search for **Show** with any selection to restore one item. **Show all hidden components and connections** clears every explicit visibility choice in this view as one undoable edit. It preserves collapsed groups. Save and reopen to share the result.

Use the component path for `hide` and the qualified edge key for `hide-edge`. A boundary wire has no edge key. Give `hide-wire` the owning instance and the two local endpoints in declaration order. For example, add these choices to the reactive project's review layout.

```kdl
layout review model=region {
    hide proxy-a.auth.cache
    hide-edge proxy-a.open
    hide-wire proxy-b self.request auth.request
}
```

Hiding a component removes its subtree and incident wires from this view. The layout engine skips those children, constraints on absent components and guides around absent obstacles. It can use the available space for visible siblings. Hiding a connection keeps both endpoints visible. Showing a component again restores its saved expansion and placements. Its individually hidden children and wires stay hidden.

These choices belong to the current document, like expansion. Hiding something in a standalone template tab affects that tab. The instance views keep their own choices. The model and other views are untouched.

### Scripted placement

Preview two moves in the review view from the repository root.

```sh
cargo run --locked -p nuanced-kdl --example place -- example/reactive review client -40 200 db 1240 220
```

Append `--save` to write the active view. The example prints each requested and
resolved position because constraints can move a component away from its target.
Coordinates are whole diagram units relative to the immediate parent, within
±16,000,000. Use expanded, visible paths such as `proxy-a.auth`.

In a running session, `Project::place_components` applies the entire batch as
one undoable action and returns the resolved scene. Later moves in the batch
get higher priority on the axes they change, as with successive drags. A
duplicate path, hidden target or invalid coordinate rejects the entire batch.
The standalone command opens files from disk and cannot see unsaved app edits.
