# Editing a shared architecture

[Review](../example/reactive/diagram.kdl) and [Overview](../example/reactive/overview.kdl) reference the same [region model](../example/reactive/system.kdl). Open the project with `cargo run --locked -p nuanced-desktop -- example/reactive`. Use a disposable copy for save experiments.

## Component library

Choose **Open component library** in Commands. Blank projects open it automatically. Filter by name or port, then drag to place an item or click to add it near the centre. The active tab determines where the new declaration lives. To add a child to a template, Ctrl-click an instance to open its tab first.

| Source | What a drop creates |
| --- | --- |
| Shapes | An inline component with a symbol, a label and suggested ports. Edit each copy independently. |
| Built-in | A reference to HTTP service, PostgreSQL, Pooled Postgres or Job pipeline. Expand the group to inspect its internal connections. |
| Project | A reference to an existing definition in the current project, including unsaved templates. |
| Folder | A reference to a local copy of a template from a directory you choose. |

**Add library folder** reads a directory of draft-1 KDL files recursively. You can also pass `--library DIR` when opening or creating a project. The editor reads template definitions and template layouts. Keep the definitions they depend on in the same directory tree. Reopen the folder to refresh the list. The folder selection lasts for the window session.

On first use, built-in and folder templates bring along their dependencies, examples and layout defaults. For example, dropping Pooled Postgres stages both `pooled-postgres` and `postgres`. Save writes the new `.template.kdl` and `.layout.kdl` files in the project root. A matching project definition keeps its local layout. If a definition differs, choose the Project entry to use your version or give the incoming template a distinct name. Future edits stay in the project and the source folder can be removed.

A drop creates a unique local key such as `service-2`. Double-click a top-level leaf to replace its display label or use **Change display label** on a selected group. Other views see the component immediately and arrange it independently. One Undo reverses the drop and its placement.

These are ordinary declarations. The optional `shape` property chooses the symbol. The ports remain explicit and editable.

```kdl
component web "Storefront" shape=client { out http }
component api template=http-service
edge request web.http api.http
```

## Change one proxy

1. Select the header of Proxy B. In **Commands**, choose **Fork template for proxy-b**. Type `green` and press Enter.
2. Ctrl-click Proxy B to open **green**. Run **Add component** and type `metrics`. The new component is selected. Use **Change display label** to call it `Metrics collector`.
3. With metrics selected, use **Add input port** and type `sample`. Choose **Connect ports** and enter `observe pool.session metrics.sample`.
4. Return to **review**. Proxy B has a collector. Proxy A still uses gateway. Open **overview** and expand Proxy B to see the same collector in a different layout.
5. Choose **Save all documents**. Inspect `git status` for newly created files as well as `git diff` for edits to existing files.

![Proxy B with a metrics collector in its forked template](model.png)

A fork takes a snapshot of the template definition and its current authored defaults, including unsaved edits. The editor creates `green.template.kdl` beside the source template and `green.layout.kdl` if there are defaults to copy. It changes the selected declaration to `template=green`. Existing edges, the instance ID and local placement and constraint overrides stay in place. The new declarations omit the original declarations' IDs. References to nested templates remain shared.

**The declaration determines the scope of the edit.** Forking Proxy B in Review affects Proxy B in every view of the region. Forking Auth inside gateway changes every instance of gateway. To change Auth only inside Proxy B, fork Proxy B first and then fork Auth inside green.

## Turn an inline component into a template

Select an inline component, run **Extract template** and give it a new
template name. The template appears immediately in the catalogue.
Use **Add template instance** to reuse it. The editor moves the current
view’s internal placements, drag priorities, constraints, nested overrides,
child port anchors and routing guides into shared defaults. For example,
`place proxy-a.auth 20 60` becomes `place auth 20 60` in the new template
layout. Unplaced children still use generated positions. Defaults from
nested templates continue to update live.

The instance’s outer position, boundary anchors and external connections
stay in place. Expansion, hidden items and focus stay local to each view.
Other views keep their explicit choices. Ctrl-click the instance to edit
shared defaults, or drag a child in a view to override its position there.

Save the originating tab to create `<name>.template.kdl` and, when there
are internal layout choices, `<name>.layout.kdl` beside the declaration.
Undo restores the inline structure and its original layout together.

## Change every instance

Ctrl-click Proxy A or choose **Edit template gateway**. Add a component in that tab. Every instance still using gateway reflects the change before save. If you select a nested child in a consuming view, **Open owning template** takes you to the document where its structure is defined. Dragging the child in the consuming view only changes its placement there.

## Naming things

A single-name prompt opens by the pointer. Press Enter to accept the grey suggestion, type or paste a replacement, or press Escape to cancel. Backspace dismisses the suggestion. Clearing your text leaves the field empty. Renaming offers the current label, so accepting it leaves the document unchanged.

Connection suggestions use the output and input components, such as `web-to-api`. If a side has several ports, its chosen port appears in the name, as in `web-to-api-search`. A numeric suffix such as `-2` avoids a key already in use. Commands that need several values, such as an instance key and a template, still show the full command form.

## Connect ports on the canvas

Right-click a component to rename it, add ports to an inline component, expand a group or open its template. Right-click the canvas to open the library, create a view or switch layout engines. Right-drag pans. You can filter either menu by typing and use the arrow keys and Enter to choose an item.

Hover over the left or right handle to see the names of its inputs or outputs. A plus marks a side with several logical ports. Drag between sibling handles in either direction. The preview turns teal when it snaps to a compatible handle. If there are multiple inputs or outputs, pick the input first and then the output at the pointer. A side with just one port skips its menu.

Press Enter to accept the suggested edge key or type a different key first. A duplicate key leaves the prompt open. Escape or dropping on empty space cancels. Undo removes the connection in one step. Connected wires retain the anchors of the named ports.

This gesture works on direct children of the open document. Open the
owning template to connect its children. Right-drag still pans over
ports. In the layout inspector a left drag adjusts the anchor. Close
the inspector, flow reader or sketch before drawing a new connection.

## Command reference

Select the command, type its arguments and press Enter. Escape cancels the prompt. Keys in these examples are local to the current model or template. A label can contain spaces.

| Command | Example input | Effect |
| --- | --- | --- |
| Add component | `audit` | Add an inline component at the root of the current document. |
| Add template instance | `proxy-c gateway` | Instantiate an existing template. |
| Change display label | `Audit log` | Rename the selected component's label while keeping its key. |
| Set attribute | `shard=green` | Add or replace a KDL scalar on the selected declaration. Use `enabled=#true` for a Boolean or `slack="#team proxy"` for a quoted string. |
| Remove attribute | `shard` | Remove one field while retaining the instance ID and its other metadata. |
| Add input port / Add output port | `write` | Add a port to the selected inline component. |
| Connect ports | `events client.a audit.write` | Add a named edge from an output to a sibling input. |
| Change source / destination of an edge | `db.direct` | Select either endpoint, choose the edge and type the new endpoint. The key stays stable. |
| Disconnect edge | Select either endpoint | Remove a named edge. Undo restores it. |
| Remove component from model | Select a declaration | Remove an unused leaf or template instance. It must have no dependent connections or layout references. |
| Check all request flows | — | Report invalid top-level flows across the project, including models outside the current view. |
| Add template input / Add template output | `probe` | Declare a boundary port in a template tab. |
| Wire template port | `self.probe pool.open` | Connect that input to an internal input. An output wire runs from a child output to `self.port`. |
| Extract template | `processor` | Move an inline component's ports, children and internal connections into a new template. The originating instance retains its label, ID and attributes. |
| Fork template | `green` | Copy the selected template and retarget this declaration. |

## File format and saving

A named model contains components and edges. Multiple files can contribute to the same model. A new top-level component or edge lands in the last matching block in sorted file order. Edits to existing declarations stay in their owning files. The template catalogue is shared across models.

```kdl
nuanced "draft-1"
model region {
    component client { out events }
    component audit { in write }
    edge events client.events audit.write
}
```

A separate view file references that model by key.

```kdl
nuanced "draft-1"
layout review model=region {
    place audit 420 80
}
```

Older projects with loose top-level components and edges still work. A layout without a model reference uses those declarations or the sole named model. In a project with multiple named models and no loose declarations, each layout must specify its model.

**Save** writes the active tab's structural edits and layout changes. A different view can display those structural edits and remain clean. **Save all** also includes pending changes from other tabs. If a connection uses an unsaved port from another tab or a tab edits a new fork, save the prerequisite first or use Save all. The editor reparses the candidate and checks disk contents before publishing. Failed edits and saves preserve the previous draft.

Undo and redo follow the originating tab across saves. Saving an undo writes the reversal and keeps redo available until a new edit in that tab. Reopening the project starts a fresh history. Use KDL for stable-key renaming and reopen the project.

Tracey tracks this work under `model.views`, `model.edit`, `model.template.edit`, `model.fork`, `model.reconnect`, `model.remove`, `model.extract` and `model.extract.layout`.

Structural changes can leave a saved flow incomplete. After reconnecting or
removing an edge, check the status line and run **Check all request flows**.
Edit the affected flow in KDL or undo the change. Saving does not rewrite
flow steps. Template paths and examples that refer directly to a local
edge must be updated before it can be disconnected.

## Browse the local catalogue

Open **Commands → Browse template catalogue**. Search by key, display label, port or relative filename. Each result shows the declaring file and line, the interface and the number of direct uses. Press Enter to open the template.

![The template catalogue in the connection study](catalogue.png)

Select a template instance or open a template and choose **Find direct consumers**. Search by model, component path or file. Choose a declaration to visit its owning template or a view of its model. If an ancestor is collapsed, Nuanced selects that ancestor and keeps the layout unchanged. If the declaration is hidden or has no view, the status bar shows the source location.

The catalogue counts source declarations once. In the reactive example, the `gateway` template contains one reference to `authentication`. Expanding it under both proxies leaves that count at one. Forking Gateway creates a second declaration. Draft file locations are prospective and can move as edits are saved. The catalogue operates on the open project without network access or ownership metadata.
