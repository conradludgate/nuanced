# Nuanced

Nuanced is a native architecture diagram editor. Build a model from reusable components, arrange different views of the same system and export diagrams for slides or documentation. Follow a request across nested components and inspect failure paths. Compare migration checkpoints without editing the live model.

Imagine following a purchase from Checkout to Payments. Zoom into Payments to see how the router chooses a processor. Step through a migration to see the new processor take over while the rest of the diagram stays in place.

The goal is to keep the architecture model in Git so teams can share component definitions and arrange their own views of the same system.

## Create a diagram

Start with a new or empty directory. On NixOS enter `nix-shell` first.

```sh
cargo run --locked -p nuanced-desktop -- --new shop
```

1. Drag **Browser** from **Shapes** onto the canvas. Double-click it to type a new display label and press Enter.
2. Under **Built-in**, drag in **HTTP service** and **Pooled Postgres**. Drag from the browser’s output dot to the service’s input and name the connection. Connect the service to Postgres the same way.
3. Choose **Commands → Duplicate current view**, name it `storage` and expand Postgres there. **Save all documents** writes both views and the shared model.
4. Choose **Export diagram as SVG or PNG**, select the slide size or transparent background and enter a new filename. For a quick paste into a slide, choose **Copy diagram as transparent PNG**.

Use **New project** to start another project in a new window or **Open component library** to reopen the panel. The [library guide](docs/model-editing.md#component-library) covers project templates and imports from local folders.

## Explore Nuanced itself

Open the [architecture walkthrough](example/nuanced/) and follow the flow that explains how the flow reader works. Select a component and choose **Code and docs** to find its Rust implementation in the source guide.

```sh
cargo run --locked -p nuanced-desktop -- example/nuanced --view editing --flow playback
```

## Relax a Neon layout

Open the [Neon atlas](example/neon/atlas/) with `cargo run --locked -p nuanced-desktop -- example/neon/atlas`. Shift-drag around the boxes inside Proxy, hold **R** and release when the rows line up. **Undo** restores the group in one step.

## Try the connection study

Run from the repository root with Rust 1.100 and the GPUI platform dependencies. On NixOS, enter `nix-shell` first with rustup available.

```sh
cargo run --locked -p nuanced-desktop -- example/neon/format
```

For direct navigation, append `--flow pooled`, `--flow proxy-b.direct`
or `--migration websocket/integrated`. Pass `--help` as the first
argument to list the available options.

![Two Proxy instances reach the same compute through pooled and direct ports](docs/connection-study.png)

The editor opens the first layout it finds in sorted project files. Without a saved layout it generates a collapsed view. Try moving the connector inside Proxy A, collapsing Proxy A while Compute stays open and expanding it again.

| Control | Action |
| --- | --- |
| Commands or Ctrl/Cmd+Shift+P | Open the command palette. Type to filter, use the arrow keys and Enter to run a command, or Escape to dismiss. |
| Double-click a group or click its plus or minus | Expand or collapse. The palette also offers this action for the selected group. |
| Right-click a component or the canvas | Open a menu of actions for that target |
| Right-drag anywhere on the canvas or left-drag the background | Pan the diagram |
| Shift-drag, then hold R | Relax enclosed components. Escape cancels. With no selection R targets the visible diagram. |
| Scroll, click Fit | Zoom about the pointer, fit the diagram |
| Drag between sibling connection handles | Hover to see names. Choose any ambiguous inputs or outputs on release, then name the connection. The layout inspector keeps separate anchors. |
| Drag a component, press Escape during a drag | Move it or cancel the move |
| Search for “engine” in the palette | Switch between the built-in layered layout and Graphlay for generated positions |
| Commands → Hide component, Hide edge or Hide wire | Hide the selection or one of its connections in this view |
| Commands → Show | Restore a hidden component or connection, or show all |
| Commands → Reset layout | Clear manual positions and collapse all groups in memory. Save to write the reset to disk. |
| Ctrl/Cmd+Z | Undo a layout or structural edit, including after Save |
| Hold Ctrl and click a highlighted component | Open or focus its template layout |
| Ctrl/Cmd+S | Save the active tab |
| Commands → Save all documents | Save every edited layout and template |
| Commands → Go back or Go forward | Return to a document with its previous camera and selection |

### Check a project in CI

The standalone checker requires no GPUI or display. Pass one or more
project directories. It reports problems on stderr and returns a nonzero
exit code if any project fails.

```sh
cargo run --locked -p nuanced-kdl --bin nuanced-check -- example/nuanced example/neon/atlas example/neon/format example/reactive example/operations example/rollout
```

It loads the models and layouts, then checks request flows across all
models, local path and example references, migrations, canonical targets
and pending save recovery. An example can legitimately be unavailable
on a particular instance. A migration flow can disappear at some stages
as long as at least one checkpoint supports it. The checker writes no
project files.

### Export a diagram

Use `--export` to render a layout from disk without a desktop session.
The destination must be a new SVG or PNG file. Include `--view NAME`
to select a layout or `--flow NAME` to highlight a request.

```sh
cargo run --locked -p nuanced-desktop -- example/neon/format --export study.svg
cargo run --locked -p nuanced-desktop -- example/neon/format --flow pooled --export pooled.png
```

For a slide, pass `--size 1920x1080`. Either dimension can be 1–4096 pixels. The diagram is centred with padding to preserve its proportions. Combine `--dark` and `--transparent` for a diagram that sits on a dark slide without a page background.

```sh
cargo run --locked -p nuanced-desktop -- shop --view storage --export storage.png --size 1920x1080 --transparent
```

Exports include the entire visible graph, including routed connections.
PNG uses system fonts and scales the longest side down to 4096 pixels
when needed. SVG preserves diagram coordinates and includes labels and
endpoints in titles.

From the desktop, **Copy diagram as SVG** puts the current document
on the clipboard. **Export diagram as SVG or PNG** takes a new path,
relative to the launch directory or absolute. Both use current in-memory
edits, layout, visibility and flow highlighting. Neither saves the model.

### Standalone MCP server

Point your MCP client at a checkout using an absolute path. The desktop
binary runs as a standalone stdio daemon in this mode. It needs no window,
display or running editor. The client owns its lifetime.

```json
{
  "mcpServers": {
    "nuanced": {
      "command": "/absolute/path/to/nuanced-desktop",
      "args": ["--mcp", "/absolute/path/to/project", "--view", "overview"]
    }
  }
}
```

Omit `--view` to use the project's default view. Start with
`nuanced_inspect`. Pass the returned `view` and `revision` with edits and
include a short `reason`. Each successful edit saves to disk immediately.
If another process changes the project, inspect again before retrying.
The [tool list](docs/design.md#agent-tools) includes SVG and PNG rendering.

The old desktop `--agents` option and connection menu have been removed.
Replace any previous `--mcp SOCKET` entry with the project configuration
above. A standalone client cannot see the editor's unsaved work. Reopen
the project to see external changes. Save checks for concurrent file edits.

### Desktop agent chat

On Unix, choose **Commands → Agent settings** or **Settings** in the
chat header. Use a trusted, already authenticated ACP v1 agent that
supports stdio MCP tools.

1. Browse for the executable or enter its absolute path or name on `PATH`.
2. Enter any arguments separately. Quote values containing spaces, for
   example `--profile "Design Team"`. Nuanced passes arguments directly
   without running a shell.
3. **Test connection** opens a temporary ACP session in an empty directory.
   It sends no prompt or project data. The test checks the handshake,
   not the agent's ability to complete a model request.
4. **Save settings** applies to new agents in every project. Choose
   **New agent** to use the change while keeping an existing session open.

Nuanced stores these values in `nuanced/agent.json` under the user's
configuration directory. On Linux this defaults to
`~/.config/nuanced/agent.json`. Keep credentials out of these fields.
Clear both fields and save to fall back to the `NUANCED_ACP` executable
and optional `NUANCED_ACP_ARGS` JSON array from the environment.

- Right-click a component and choose **Ask agent**, or select several
  components and choose **Commands → Ask agent about selection**.
- Press **Enter** to send or **Shift+Enter** for a new line. Try asking
  “Align these components, then check the diagram for overlapping labels.”
- Choose **Open chat** to continue inline work in the sidebar, or start
  there with **Commands → Open agent chat**. **New agent** starts a
  separate conversation on the next send. Numbered buttons switch agents.
- Use **Cancel** to interrupt work. Changes already made stay visible.
  Use **Undo request** to reverse a turn, including multiple tool calls.
  Resolve any conflicting later changes in the original tab before retrying.
- **Close** hides the panel. **Disconnect** ends the agent process.
  The shared activity history lasts until the window closes.

The editor supplies private tools for the active prompt. Changes made
through these tools stay in memory until **Save**. The agent receives a
selection and viewport summary on send and can inspect the draft. It may
send data to its provider. Nuanced declines ACP requests for additional
permissions. The configured executable runs with your normal OS access
and may have its own tools. Use an agent and checkout you trust.

#### Read-only render stream

Launch the desktop with `--render-stdio` to let a parent process request
renders over pipes. Write `svg` or `png` followed by LF to stdin. Read
one ASCII header line from stdout (`svg N`, `png N` or `error N`), then
exactly N bytes of SVG, PNG or UTF-8 error text. Flush after each request.
Close stdin to end the stream. The editor stays open.

Each request snapshots the current tab, including drafts. Review mode
returns the checkpoint or coloured comparison closest to the transition
position. This is diagram export, so the camera, animation markers,
selection and editor controls are omitted. The stream accepts no write
operations or paths. Only enable it for a parent process you trust with
unsaved work.

### Browse layers

Choose **Open layers panel**. Expand several groups with the plus and
minus controls. Click a component name to centre it, or open **Connections**
to find an edge or boundary wire. **Hide** and **Show** are undoable
layout edits. The panel keeps hidden items available for restoration.

![Layers panel with Proxy and Compute expanded](docs/layers.png)

You can use Layers while following a request. **Back to flow** returns
to the reader. Its temporary filter still applies, so a component can
be out of view even with its saved visibility enabled.

### Edit the model

The [model editing guide](docs/model-editing.md) covers drawing and
redirecting connections, setting attributes, extracting reusable
templates, and creating an independent fork. Use **Check all request
flows** after changing topology.

### Make a second view

Choose **New view of current model** for a fresh layout or **Duplicate
current view** to copy the current tab’s placements, expansion, focus and
constraints, including unsaved changes. The new tab has independent layout
history and shares the underlying model. Save it to create
`view-<name>.kdl`. If the checkout had only an implicit layout, this first
save also gives the original tab its own declaration. A duplicate that
uses newly added components needs the model edits saved first or together
via **Save all documents**.

### Find an instance

Open **Find components by name, attribute or ID**. Try `application=proxy
shard=b` in the connection study. Matching terms can include a component
path, label, ID or metadata. The editor centers the match or its nearest
visible parent and respects hidden components. Use **Set attribute** and **Remove attribute** on the selected declaration.
Template examples can test Boolean attributes.
File ownership stays with your repository's `CODEOWNERS`.

On a top-level model component, **Generate and copy instance ID** assigns
an `inst_` TypeID backed by a UUIDv7. Save writes it to the component's
declaration. **Copy instance ID** reuses an existing ID. Nested template
instances still use scoped paths. Opening a project assigns no IDs.

### Follow code and documentation references

Select Proxy B and choose **Code and docs** to preview the annotated
section in the example README. Filter by filename or heading, use the
arrow keys to preview nearby lines, and press Enter to copy `path:line`.
Opening the command again scans for moved references in the background.

Use a standalone line like `// @implements("@proxy")` immediately before a
declaration or `<!-- documents: @proxy -->` below a Markdown heading.
The scanner also recognizes `@implements("…")`, `#[implements("…")]` and
`#[nuanced::implements("…")]`. These are textual markers. Nuanced does
not supply a Rust attribute macro.

| Target | Matches |
| --- | --- |
| `@proxy` | The template and all of its instances |
| `@proxy/access` | The authentication child in each copy |
| `region/proxy-a` | A component in a named model, across views |
| `proxy-a.access` | A nested component in the anonymous model |
| `id:inst_…` | A component with that persistent ID |

Discovery reads UTF-8 source and Markdown files up to 2 MiB under the
project root. It skips symlinks, hidden paths and common build and
dependency directories. [The scanner](crates/kdl/src/backlinks.rs)
lists the recognized extensions. It does not parse language syntax.

### Follow a request

Choose **Commands → Follow flow pooled**. Select an interaction or use Previous
and Next. Play follows each visible edge for 1.5 seconds. Pause keeps the marker in place. Select a different step and press Play to continue from there. Orange shows the current step through the enclosing ports. Teal
shows the rest of the path. Collapse Proxy A to skip internal steps, then
expand it to inspect them again. Switch to **Follow flow rejected** to see
where authentication stops the request.

![Flow reader highlighting the pooled connection across Proxy and Compute](docs/flow.png)

**Hide others** filters the diagram temporarily. **Dim others** restores the
surrounding context. Both respect the view's hidden components and connections.
Opening the layout inspector or another tab closes the reader. The [draft
flow syntax](example/neon/format/README.md) is experimental.

Select a proxy and search Commands for **Follow example**. Proxy A
offers `proxy-a.pooled` and `proxy-a.rejected`. Proxy B offers the direct
and rejected paths. **Random example** picks among the selected
instance’s eligible examples and reports when none apply. Template
examples follow the same filter, step and playback controls.

### Sketch a flow

Choose **Commands → Sketch flow** and click named connections in order.
If connections overlap, search for **Append step** by name. Boundary wires
are included automatically. A disconnected click leaves the draft unchanged.
Use **Remove last** to revise, **Discard** to delete, or **Put aside** and
**Resume flow sketch** to come back to it in this view.

**Publish** prompts for a name and creates `flow-<name>.kdl` in the project
root. It writes a flat list of steps, available across views of the same
model. Save any new connections first. Publication checks for external
changes and leaves unrelated edits alone. This file creation is outside
the layout undo history. Unpublished sketches live in memory until you quit,
including after Save all.

### Compare checkpoints

Choose **Commands → Review migration websocket** to inspect the historical
WebSocket bridge. Next and Previous show one checkpoint at a time. Select
the bridge checkpoint, then **Compare from here**. Pick any other checkpoint
to see the changes. The driver and proxy keep their positions while the
new route bypasses the bridge.

![Comparison of the retired bridge and integrated listener](docs/migration.png)

The viewer matches scoped keys and checks labels, ports, attributes and
connections. It reserves space for all checkpoints. The comparison draws
the previous destination of a modified connection in red. Choose **Play transition**
to move from the source through the combined diff to the destination.
Drag the bottom timeline to pause at any point, then **Resume** or
**Show diff**. This illustrates the change between two snapshots. The
timeline does not measure rollout progress. Escape returns
to the editor with its existing selection and undo history. Stepping through review never promotes a checkpoint.

### Watch a configured rollout

```sh
cargo run --locked -p nuanced-desktop -- example/rollout --migration cutover/split --allocations example/rollout/live.flags
```

The app opens directly at the **split** checkpoint. The diagram shows
the percentage assigned to each route. The panel identifies the eligible
population. Try changing the external snapshot to
`flag handler old=65 new=35`. The desktop polls once a second and
repaints the labels without moving components.

![Configured allocation of eligible requests between two routes](docs/allocation.png)

[The migration](example/rollout/routes.kdl) maps logical outcomes to edge
keys. A local adapter for any provider can publish the corresponding
[flag snapshot](example/rollout/live.flags) using an atomic replacement.
Use a separate file outside the project's KDL documents. Each flag must
supply all outcomes with numeric percentages totalling 100. Missing or
invalid data clears the labels. The file limit is 64 KiB.

The adapter displays configured shares only at checkpoints containing
all mapped routes. It does not measure traffic, perform a rollout or
promote checkpoints. The example file is static until edited.

### Promote a checkpoint

On the final checkpoint, choose **Make canonical…** and **Update reference**.
This writes a project-wide `canonical MIGRATION CHECKPOINT` declaration
in `canonical.kdl`. Opening the checkout now starts in the published
review. Escape returns to the working diagram. Open a specific `--view`
or `--link` to bypass the default. **Open canonical architecture** returns
to the published checkpoint. **Use working model instead** removes the
reference after confirmation.

The reference follows the named checkpoint. New checkpoints leave it in
place. Commit the migration and reference together. All templates, layouts,
draft edits and their undo histories remain independent. For a runbook,
mark eligible final checkpoints with `target=#true`. This keeps stopped
paths and rollbacks from becoming targets by accident.

To capture your own migration, open a model view and choose **Record
migration checkpoint**. Enter `rollout before`, edit the architecture and
record `rollout after`. Both captures include unsaved model and template
edits. Each writes immediately to the migration document. A new migration
starts in `migration-rollout.kdl`. Earlier checkpoints are preserved.
The live model and layout keep their own save and undo histories.

Snapshots store inline copies of the components, attributes, ports and
connections, independent of future template changes. Layouts and request
flows are separate. The editor captures a linear sequence. Add branches in KDL. **Start run of handoff** creates a migration
from a reusable procedure. **Record visit** appends an attempt or
rollback and opens it for review. Try the [storage drain runbook](example/operations/) to
explore failure, retry, an alternate destination, rollback and a stopped
run. Follow a read at each visit to see which node serves it.

**Save writes to the project you opened.** Use a copy of the example if you want to experiment without changing tracked files. Run `git diff -- example/neon/format` to inspect your edit. The editor reads the [draft-1 connection study](example/neon/format/), including definitions in subdirectories. Reopen to reload external text edits. Ordinary model and layout saves preserve flow and migration declarations.

## Find templates and their consumers

Choose **Browse template catalogue** in Commands. Filter by name, port or file. Open a template and choose **Find direct consumers** to locate the source declarations that reference it, including unsaved changes. See the [catalogue walkthrough](docs/model-editing.md#browse-the-local-catalogue).

## Share a saved view

Select a component and choose **Add … to layout focus** in Commands. Repeat for another component. **Frame layout focus** frames them together. **Fit** still shows the whole diagram. Save, choose **Copy layout link** and share the KDL changes through Git.

A colleague with the same checkout can use **Open layout link from clipboard**. The link identifies a document within the current project. It omits local paths, Git revisions and unsaved edits. Opening a link in an active session keeps local drafts. The link format is provisional and there is no OS protocol handler.

You can also launch the connection study at its saved connector and PgBouncer focus.

```sh
cargo run --locked -p nuanced-desktop -- example/neon/format --link 'nuanced://view/connections'
cargo run --locked -p nuanced-desktop -- example/reactive --view overview
```

## Try reactive layout

Below 45% zoom, small boxes use short keys where space permits. Hover to see the full label and component path in the status bar. Zoom in to restore port markers and anchor editing. Zooming leaves the layout unchanged.

Run `cargo run --locked -p nuanced-desktop -- example/reactive`. Ctrl-click Proxy A, then Ctrl-click Authenticate. Move Token cache and switch back to **review**. Both proxies reflect the unsaved template change. Amber dots identify the edited tab and its dependent instances. You can still save the review independently.

![Review with unsaved changes in the nested Authentication template](docs/workspace.png)

The [reactive layout walkthrough](docs/reactive-layout.md) covers template overrides, the constraint inspector, experimental physics and saving.

## Edit the system

In the reactive example, **review** and **overview** both reference the **region** model. Select Proxy B, choose **Fork template** in Commands and enter `green`. Ctrl-click Proxy B and use **Add component** to add `metrics`. Switch back to Review to see the change. For a shared change, edit the original template directly.

The [model editing walkthrough](docs/model-editing.md) covers ports, connections, template boundaries and how to save related edits across tabs.

## Project documents

- [Design notes](docs/design.md) walk through the Payments example, proposed integrations and open questions.
- [Draft specification](docs/spec.md) describes the intended behaviour using [Tracey](https://tracey.bearcove.eu/) requirement identifiers.
- [Proposed v1 scope](docs/v1.md) groups requirements by priority and describes four walkthroughs for evaluating the release.
- [Testing strategy](docs/testing.md) defines the first end-to-end regression and how to check geometry, interaction, screenshots and performance.
- [Rust architecture](docs/architecture.md) proposes crate boundaries and an implementation sequence for the first desktop milestone.
- [Neon example](example/neon/) explores a public architecture through connection, storage and scaling flows.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
