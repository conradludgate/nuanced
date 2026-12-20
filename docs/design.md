# Nuanced

Nuanced is an architecture diagram tool for exploring a system at different levels of detail. A team can show its service as a single component in a company-wide diagram. Someone investigating a request can zoom into that same component to see how it works.

The [draft requirements](spec.md) describe the intended behaviour. The example and design choices below are proposals.

## Start with a local desktop app

The initial target is a native Rust application using GPUI. A reader opens a local checkout, explores the architecture and saves changes directly to its files. Core browsing and editing work offline without an account or a running server.

### Agent access

People and agents can edit the same text files directly. In an open diagram, an agent appears as a collaborator with a visible agent label and its own selection. The reader can continue working while the agent considers or applies a change.

For example, a reader selects Proxy and asks the agent to bring its connection pool closer to PgBouncer. The agent inspects the current layout, including unsaved changes, and requests a PNG of the relevant area to check for overlapping labels. It can also request an SVG for a design review.

### Ask inline or continue in chat

Select the connection pool and PgBouncer together and ask inline, “Align these two without moving the control plane.” For a longer discussion, open the conversation in the integrated chat and ask why the agent chose that arrangement. Starting in chat should work just as well. Both entry points keep the conversation history and let the reader inspect the diff for each change.

Each agent has its own identity, even when two agents use the same model. If one agent moves the pool while another edits a flow, each conversation should show only the changes it produced. A manual adjustment by the reader belongs to the reader.

### Proposal — link conversations to edits

[DeltaDB](https://delta.dev/deltadb) links fine-grained edits to their authors, prior versions and conversations. Nuanced could apply that idea to diagram objects. A reader could select the pool, find the last change to its position and open the request that motivated it. In the other direction, selecting a message could highlight the affected objects and show their before and after values.

This history could stay local alongside the checkout. Whether to share any of it with collaborators is a separate decision from committing the model and layout to Git.

### Apply edits live and undo by request

Agent edits appear immediately without a per-edit approval step. A reader can undo a request from its conversation even after the agent disconnects.

Suppose an agent moves the pool and PgBouncer. Meanwhile, another agent changes the pool's label. Undoing the first request should restore both positions and keep the new label.

If the reader subsequently drags PgBouncer elsewhere, Nuanced refuses to undo the batch and explains why. It leaves both placements intact. Likewise, if an agent added a port that someone else has since wired up, undo preserves the port and its connection. The reader can resolve the dependency and retry.

The desktop keeps a receipt for each editing tool call in the window's activity list. It checks the originating tab, the affected values and the validity of the resulting model, including references from other views and published flows. Successfully reversing a request moves its entry to the ordinary redo stack. A single conversation turn might still produce several such requests. Grouping by conversation turn is future work.

### Prepare context before a prompt

As the viewport settles, Nuanced can prepare a local summary of the visible instances, connections, active flow and current selection. Selecting the pool could prioritise its connections to PgBouncer. Preparing context in the background should leave panning and editing responsive.

If the reader changes the selection or edits the diagram before sending the prompt, refresh the affected parts first. Local preparation need not transmit anything to an agent while the reader is browsing.

### Connect an agent to the editor

Nuanced could act as an [Agent Client Protocol (ACP) client](https://agentclientprotocol.com/protocol/v1/prompt-turn) for the conversation. The reader starts a task from the selection, sees progress and can interrupt it. [ACP session setup](https://agentclientprotocol.com/protocol/v1/session-setup) lets the client supply a list of Model Context Protocol (MCP) servers to the agent.

The [desktop integration](../README.md#connect-a-local-agent) exposes [MCP tools](https://modelcontextprotocol.io/specification/2025-06-18/server/tools) through a [stdio](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports) bridge to a window-local Unix socket. It supports up to eight connections. Each gets a unique number alongside the client-supplied display name. Closing the window or stopping access revokes that socket.

| Tool | Behaviour |
| --- | --- |
| `nuanced_inspect` | Read the current tab, revision, visible components, ports, links, selections, active flow, primitive kinds and project templates. |
| `nuanced_select` | Set the caller's selection of visible component IDs. An empty list clears it. |
| `nuanced_render` | Return the current diagram as SVG text or a PNG image, including unsaved edits. |
| `nuanced_add` | Add a primitive or a project template instance using its `@name`. |
| `nuanced_rename` | Change a component label while retaining its ID. |
| `nuanced_port` | Add a logical input or output. |
| `nuanced_connect` | Name an edge and join two logical ports. |
| `nuanced_layout` | Move, expand or collapse visible components together. Integer positions are preferences relative to each parent. Inspect the result to see how constraints affected placement. |

Selections and edits require the view and revision from inspection. Every edit also carries a reason. The editor serialises changes on the UI thread, rejecting stale revisions and edits during gestures, physics, prompts or playback. After a rejection inspect again before retrying. Tools operate on the active draft only. The reader controls the camera, tab changes and saving. Migration review is outside this integration.

### Future browser access

Keeping the Rust model and layout logic separate from GPUI and local file access would leave room to reuse them through WebAssembly in a JavaScript web app. A server could provide access to files or GitHub repositories and enforce permissions.

## Model a component and its instances

A template describes a reusable structure. A component places an instance in the model. Its author can define it inline or refer to a template. Both forms expose ports and can contain subcomponents. For example, a team can start with an inline authentication component and extract it into a template later while keeping its local name and wiring.

Consider a simplified example based on [Neon's Postgres proxy](https://github.com/neondatabase/neon/tree/main/proxy). The shards below illustrate a possible deployment.

The **Proxy template** describes what each proxy accepts, what it connects to and what a reader can explore inside it.

- Inputs include SQL over HTTP, WebSockets and the PostgreSQL wire protocol (pq).
- Outgoing connections reach the control plane, metrics and log collectors, and Compute.
- Expanding Proxy reveals authentication, JSON-to-SQL and result-to-JSON conversion, password hashing pools and PostgreSQL connection pools. Expanding Compute reveals PgBouncer, Postgres and NeonVM.

### Logical ports

A port names an input or output that a connection can target. Proxy exposes separate SQL-over-HTTP and WebSocket inputs even though both use TCP port 443. When a reader expands Proxy, the SQL-over-HTTP flow can lead through JSON conversion while the WebSocket flow follows its own path. The listener number alone cannot tell the reader which path to follow.

One option is to let a port reference an existing API contract, such as an OpenAPI operation or an RPC method declared in a `.proto` file. A reader could then open the relevant definition from the diagram. A port could also describe a whole service, with individual flows pointing to specific operations. This keeps the level of detail a modelling choice.

Whether Nuanced should use those references to check compatibility between connected ports remains open.

### Wire ports across component boundaries

The component definition explicitly connects its boundary ports to ports on its subcomponents. For example, Proxy could define these connections.

| From | To |
| --- | --- |
| Proxy's SQL-over-HTTP input | JSON converter's request input |
| Proxy's WebSocket input | WebSocket handler's connection input |
| PostgreSQL pool's connection output | Proxy's Compute output |

Expanding Proxy reveals these connections even when no flow is selected. A flow chooses which connections to traverse. Tools and agents can generate the wiring and save it in the same model a person would edit by hand.

### Instances and views

Suppose a region has two deployment shards, each with its own network load balancer (NLB) and Proxy.

```text
Shard A     NLB A → Proxy A
Shard B     NLB B → Proxy B
```

Proxy A and Proxy B are **instances** of the same template. A request entering NLB A reaches Proxy A. Reusing the template gives no reason to route that request through Proxy B. If both shards send traffic to the same Compute, both routes can reference one Compute instance.

A Proxy engineer needs to see NLB A immediately upstream of Proxy A. A reader following a SQL request may skip that hop. Both views refer to the same Proxy A. Hiding the NLB leaves the underlying route intact.

### Assign stable instance identifiers

Authors can write instance definitions without UUIDs. When a tool first needs a persistent reference to an instance, it generates the UUID automatically and reuses it for subsequent edits. Renaming the instance or moving its definition preserves that UUID.

Opening a project and saving it unchanged leaves the files untouched. For example, if a tool needs a UUID for Proxy A, it leaves Proxy B alone.

### Proposal — use TypeID for references

[TypeID](https://github.com/jetify-com/typeid) gives a UUIDv7 a 26-character base32 representation and a type prefix. For example, `inst_01h2xcejqtf2nbrexx3vqjhp41` identifies an instance. A tool expecting an instance could flag a template reference such as `tpl_…` before looking it up.

The prefix describes the kind of object. Both Proxy and Compute would use `inst_`, so renaming a service or changing its attributes leaves its references intact. Files would retain the full identifier even when a view abbreviates it.

### Proposal — find instances with attributes

Two instances can both be called Proxy. A reader could find them by combining attributes, then follow a reference to one particular instance. The identifiers below are abbreviated for readability.

| Display name | application | shard | TypeID (abbreviated) |
| --- | --- | --- | --- |
| Proxy | proxy | a | `inst_…hp41` |
| Proxy | proxy | b | `inst_…94ce` |

Selecting `application=proxy` finds both. Adding `shard=a` narrows the selection today, but a rollout might put a second Proxy in that shard. A saved placement referencing `inst_…hp41` should still apply to just the original instance.

A selector can match many instances. If an operation needs exactly one, the editor could show ambiguous matches for the author to resolve.

### Proposal — reuse a composition

In the example above, the shard labels could simply group the components in the view. If the team wants to define the NLB → Proxy connection once and reuse it, it could make Shard a component template in its own right.

Each Shard instance would then contain its own NLB and Proxy, connected as the template specifies. A shared Compute could stay outside the template so both proxies can reach the same instance.

## Sketch and publish a flow

A reader can draw a path directly on the diagram, try a different route and discard the sketch. To share a useful example, they can trim detours, name the flow and publish it as a reusable definition. The definition can refer to modelled interactions so it still works when a colleague arranges the diagram differently.

### Proposal — publish flows with a component

Suppose the Proxy team publishes a flow called “Establish a PostgreSQL connection” with its marketplace template. In this example, Proxy accepts a connection on its pq input, calls the control plane through one port, receives a reply and then connects to Compute through another. The order matters. Drawing a single line from Proxy through the control plane to Compute would suggest that the control plane opens the database connection.

The template names the ports involved. A team adding Proxy A to a shard wires those ports to its own services. Nuanced could then offer the flow automatically on Proxy A, using that shard's connections. Proxy B could reuse the same definition with a different Compute.

The wiring tells Nuanced where the call goes. A call implies a response, so playback resumes in the caller when the interaction returns. To explore the callee, a reader could open a flow starting at the connected input.

For example, a wake call might reach a control plane with examples for an already running compute and a cold start. For now, offer an interactive choice when the reader opens that call. They can also leave it collapsed and follow the caller's remaining steps. This lets us try the interaction before deciding how to save choices or distinguish repeated calls.

### Proposal — choose among named examples

The Proxy team could package two examples of connection establishment. A reader investigating a cache miss can select that example directly and follow a predictable sequence.

| Example | Required Proxy ports | After the cache lookup |
| --- | --- | --- |
| Cache hit | pq, Compute | Use the cached result and connect to Compute. |
| Cache miss | pq, control plane, Compute | Fetch the result from the control plane, then connect to Compute. |

In this simplified model, leaving the control plane port disconnected rules out the cache miss example. It tells us nothing about whether a real request will hit the cache.

Simple Boolean conditions could narrow the choices further. For example, setting `cacheHit` to false selects the miss path if it is available. If the control plane is disconnected, neither example fits that choice. For exploration, the reader could ask Nuanced to pick randomly among the remaining eligible examples.

## Follow a request through a change

Imagine Checkout calls Payments to authorise a purchase. From Checkout's perspective, Payments is one box. Zoom into Payments and the request passes through a router to a processor. Zoom back out and the diagram shows the call from Checkout to Payments again.

The Payments team is replacing the processor. At first the router sends all requests to the old processor. During the migration both processors serve traffic. Finally the team retires the old one. A reviewer stepping through these stages should be able to keep their eyes on the router. If Checkout jumps across the screen, the reviewer has to work out whether its role changed too.

At the intermediate stage, the model describes two possible paths. Someone planning the migration can define and walk either flow before any traffic reaches the new processor. Both operations work without plugins or telemetry.

### Author a migration with checkpoints

Start with the current architecture, save a checkpoint, then edit the diagram and save the next checkpoint. Each checkpoint describes a complete state. Nuanced can compare successive states to find what changed. The author can work this way whether the underlying files store snapshots or incremental changes.

### Proposal — repeat an operational migration

Replacing a payment processor may happen once. A storage team might decommission a pageserver every week. The team could describe the operation once using roles such as “retiring node” and “destination nodes”, then select different instances for each run.

Consider a fictional cluster where node A serves two shards. This example tracks which node serves each shard and omits the mechanics of transferring data.

| Checkpoint | Node A | Shard 1 | Shard 2 |
| --- | --- | --- | --- |
| Initial | Active | A | A |
| Draining | Accepts no new placements | A | A |
| Partially drained | Draining | B | A |
| Drained | Empty | B | C |
| Retired | Removed | B | C |

The first transition changes placement policy while every connection stays put. The next two change where reads go. A reviewer could follow a read for shard 2 through each checkpoint to see exactly when it switches to C.

A later run could retire B. It would start from its own initial state and keep its own history. The procedure would remain available for reuse. At the service level, the architecture might still show a single Pageservers box throughout both runs.

### Visual runbooks and onboarding

A visual runbook can show several paths through the same operation. In the fictional example above, suppose C becomes unavailable before shard 2 moves. Shard 1 is already on B and shard 2 is still on A. A new team member can pause here and trace a read for either shard before exploring the choices.

```mermaid
flowchart TD
    partial["Partially drained · B / A"] -->|Transfer succeeds| ready["Drained · B / C"]
    partial -->|C unavailable| blocked["Transfer failed · B / A"]
    blocked -->|Retry after C recovers| ready
    blocked -->|Use D instead| alternate["Drained · B / D"]
    blocked -->|Roll back| original["A active again · A / A"]
    blocked -->|Stop and escalate| paused["Drain paused · B / A"]
    ready --> retired["A retired · B / C"]
    alternate --> other["A retired · B / D"]
```

Each pair shows the serving nodes for shards 1 and 2, in that order. A failed transfer is worth showing even when neither placement changes. A rollback adds a new checkpoint to the run, so a reviewer can still see the failed attempt and what was reversed.

The procedure describes the possible paths. A run records the path taken. Exploring alternatives for training leaves that record intact. The author can give each alternative a name and describe when it applies without writing executable recovery logic.

### Plan the layout across checkpoints

Consider a Proxy authentication migration. The two rows below describe the space available inside Proxy at each checkpoint.

| Position | Initial | Gradual rollout | Complete |
| --- | --- | --- | --- |
| Upper row | Existing Auth | Existing Auth | |
| Lower row | | New Auth | New Auth |

Once the checkpoints are known, Nuanced can lay out both implementations and their connections together. Leaving room below Existing Auth at the first checkpoint lets New Auth appear during rollout without pushing the connection pool aside. At the final checkpoint New Auth stays where the reader first saw it. Only components and connections present at the selected checkpoint appear in the diagram.

This trades some empty space for stability. If two components never coexist, the layout could reuse the same space for both.

### Inspect a checkpoint or compare two

A reader can open any checkpoint on its own or select two checkpoints for a diff. Comparing Initial with Complete marks Existing Auth and its connections as removed and New Auth and its connections as added. Opening Gradual rollout shows both implementations as active parts of that architecture. The diff and the rollout can contain the same boxes, so the diff needs to identify both endpoints and the direction of comparison.

### Proposal — pause a transition

A transition could start at the first checkpoint, bring the diff into focus halfway through and finish at the second checkpoint. The reader could pause anywhere to inspect a change and resume from there. At the midpoint, green plus signs could mark additions, red minus signs removals and amber change labels modified components or connections. The same markings could appear in the standalone diff.

The midpoint represents a comparison. Pausing halfway says nothing about how much traffic has moved to New Auth.

### Coordinate a migration across teams

A migration describes a particular change to an existing system. Teams can share a link to its checkpoints and diffs without asking every consumer of a marketplace component to import the migration.

For example, Proxy and the control plane might need to coordinate a change to the authentication API. Both teams can review the checkpoint where the control plane accepts both request formats and the later checkpoint where Proxy switches over. A team using Proxy through an unchanged PostgreSQL interface can keep its usual view.

During rollout, the shared view could show live evidence alongside the plan. A flag might indicate that 10% of eligible accounts use the new format, while traces show which format individual requests used. Reviewers could see where the rollout stands without changing the planned checkpoints.

### Promote the final checkpoint

By default, the team explicitly promotes the final checkpoint to make it the canonical architecture. Reaching 100% rollout alone leaves the canonical model unchanged. For example, the team may still need to verify that the old authentication path has been retired.

A team could configure an integration to perform the same promotion automatically when its release workflow confirms completion.

## Share components across teams

The Payments team checks its component definition into the company monorepo. The Checkout team finds Payments in the marketplace and references it in its own model. When Payments plans the migration, its maintainers can look up the files that reference it and consult the repository's `CODEOWNERS` rules.

A starting point for the marketplace is a searchable catalogue of definitions in Git. Looking up references in reverse could answer “Who models a dependency on Payments?” A trace answers a different question, “Who called Payments during this request?” Keeping the distinction visible matters when a team is deciding whether it can retire a component.

### Organise files by ownership

Teams can split one architecture across files and directories that follow their repository's ownership rules. For example, Proxy and Compute can each keep their definitions alongside their code, while a shared directory holds a layout showing both. A central architecture directory with team-owned subdirectories works too.

When a reader edits a Proxy port from the shared view, Nuanced writes the change back to the file defining Proxy. Existing `CODEOWNERS` rules can then identify the reviewers. Moving Proxy on the canvas changes only the shared layout file. A component keeps its identity if its definition moves to another directory.

Ownership stays with the repository. As an optional convenience, teams could attach arbitrary metadata such as `slack=#payments-help` to a component. A reader could find a contact channel even when it differs from the group responsible for reviewing changes.

## Proposal — follow a component back to code and docs

While following a purchase through Payments, a reviewer selects the router to find out how it chooses a processor. Nuanced shows links to the routing function and the section of the migration guide that explains the rollout.

The author of the function adds an attribute identifying the model component it implements. The guide's author references the same component in the relevant section. For example, using illustrative syntax, the two references might look like this.

```text
@implements("payments.router")
function chooseProcessor(purchase) …
```

```markdown
## Choosing a processor during rollout
<!-- documents: payments.router -->
```

Nuanced discovers these references and builds backlinks on the model component. Every view of that component can offer the same links. If the function moves with its attribute, rediscovery updates the destination without anyone editing the diagram.

## Separate the system from its presentation

The architecture model could describe components, their internal structure and connections. A layout could refer to those components and describe how to draw them. Checkout could then put Payments beside its order service while Payments keeps its own view centred on the router. Moving a box in either view would leave the shared definition untouched.

A layout algorithm could seed a new diagram. People and agents could adjust the result. When a processor is added, the layout needs a way to distinguish positions worth preserving from space it can reuse.

### Inherit a template's internal layout

The Proxy team can publish a default arrangement for the components *inside* Proxy. The surrounding diagram decides where each Proxy sits and whether it is expanded. The default layout references the template by key, so the architecture definition needs no knowledge of presentation files.

The desktop editor supports the following draft syntax. See the [reactive layout walkthrough](reactive-layout.md) for a runnable example.

In a separate `proxy.layout.kdl` file, the template author gives each constraint a key local to Proxy.

```kdl
template-layout proxy {
    right-of handshake session upgrade gap=24
    right-of outbound connector access gap=32
}
```

In the shared connections layout, a reader makes room for a label in shard B.

```kdl
layout connections "Connection review" {
    expand proxy-a
    expand proxy-b
    override proxy-b outbound gap=64
}
```

Both instances keep the handshake rule. The outbound rule places each connector to the right of its own authentication component. Proxy A gets the default gap of 32 and Proxy B gets 64. Only the override is saved in the shared layout. No resolved coordinates or copies of the inherited rules need to appear in Git.

To test inheritance, change the default gaps to 28 and 40, then reopen the view. Both handshake gaps should be 28. The outbound gaps should be 40 and 64. Delete the override and Proxy B should pick up 40. A second layout with no override should have used 40 for both instances throughout.

The editor overrides individual fields by stable constraint key. If a key disappears, report the unresolved override at its source. Matching by declaration order could silently change a different rule.

### Edit in text and on the canvas

A typical workflow is to describe the architecture in text, open the diagram and arrange components visually. Both the model and the layout support editing in either direction. People and agents can edit either file directly. A connection added on the canvas appears in the model text, and a placement edited in text appears on the canvas.

Graphical edits should produce small, reviewable Git diffs. For example, dragging Proxy A horizontally changes only its horizontal position in the layout file. The model file stays untouched. This example uses illustrative syntax.

```diff
 shard-a/proxy:
-  x: 240
+  x: 320
   y: 100
```

A useful round-trip check is to open and save both files without edits and expect an empty Git diff. After a single edit, unrelated formatting, comments and entry order should survive.

### Choosing a file format

We plan to use an existing format. KDL is the current preference for its expressiveness. YAML has good tooling, though deeply nested definitions may make small changes harder to review. The choice remains open.

Once we have representative examples, we can try the same edits in each format and compare both the files and their Git diffs. Start by adding a second shard, reconnecting one Proxy port and moving a single component. Can a reviewer tell which instance changed and whether the edit affects routing or only presentation? Try different ways of organising the same data before settling on a format.

### Proposal — version each file

The [KDL study](../example/neon/format/README.md) tries `nuanced "draft-1"` as the first node in each file. The marker identifies the Nuanced vocabulary. KDL v2 describes the underlying syntax, and the app has its own release version.

Use a new draft number when a reader needs different rules to interpret a file. For example, changing the meaning of an existing flow step warrants a new revision even if its text still parses. Adding a new example using existing steps does not. Keep the draft vocabulary open to change until v1 ships, then reserve `nuanced "1"` for the first stable format.

Per-file revisions let teams upgrade independently within a monorepo. Readers can combine supported revisions by translating each into the same internal model. An ordinary save should preserve the original revision. If an edit requires a newer format, offer an explicit upgrade with a reviewable diff. If a revision is missing or unsupported, report the file and leave it untouched. Draft readers need not support every previous experiment.

### Save and share a layout

A Proxy engineer saves a layout with Proxy and Compute expanded in shard A and shares a link with a colleague. Opening it brings the connection pool and PgBouncer into view together, with the engineer's placements intact. Shard B can stay collapsed because the layout records expansion by instance.

The layout can be reviewed in Git independently of the architecture. For example, if Proxy was already open, expanding Compute and saving might produce this entire diff. The syntax is illustrative.

```diff
 expanded:
   - shard-a/proxy
+  - shard-a/compute
```

Temporary shifts to make room for Compute can be calculated when the layout opens. Keeping them out of the saved file avoids changes to every neighbouring component. A shared view could identify its focus by component references so the viewer can frame the same interaction on a different screen.

### Focus on a flow

A saved layout can hide the metrics collector and omit individual logging connections even when Proxy is expanded. Selecting a connection establishment flow then automatically filters the diagram. The reader can dim unrelated components and connections to keep their bearings, or hide them to follow just the request. If Proxy and Compute also exchange traffic outside this flow, those connections are filtered even though both components participate.

Hiding can also reduce the work needed to display a large system. The renderer can skip hidden elements, and the layout algorithm can avoid placing the internals of hidden subtrees. Dimming keeps context on screen, so those elements still need to be drawn.

Selecting a flow respects the layout's visibility choices. Suppose an authentication request passes through a hidden Proxy cache on its way to the control plane. The view could show `Auth → … → Control plane` to indicate that the flow continues through an omitted step. The cache stays hidden until the reader explicitly reveals it.

One option is to apply flow selection temporarily. Clearing it would restore the layout's visibility choices without editing the saved file.

### Walk through a flow

Selecting a flow highlights its path at the current level of detail. Numbered steps show the order of visible interactions, including calls and replies that use the same connection. A reader can jump to any visible step, move forwards or backwards, or play an animation from the selected step.

For example, pause the cache miss example when Proxy calls the control plane. Step forward to inspect the reply, then resume playback from there to follow the connection into Compute. The diagram stays in place throughout, with the current interaction emphasised against the rest of the path.

### Proposal — layers panel

A separate panel could list component instances in a tree, including those hidden on the canvas. Expanding a branch in the panel would let the reader inspect its children without changing the diagram.

```text
▾ Proxy A
  ├─ Auth                 visible
  ├─ Cache                hidden by layout
  └─ Metrics exporter     hidden by flow filter
▸ Compute A               visible
```

The reader could toggle Cache on to follow the request in more detail while leaving the flow filter active and the metrics exporter hidden.

## Adjust detail as the reader zooms

Zooming out of Proxy leaves less room for the labels on its ports. When “SQL over HTTP” and “WebSocket” would overlap, the view could hide those labels and keep “Proxy” legible. Zooming back in restores them as space allows. These levels of detail can preserve the positions of Proxy and its neighbours.

Opening Proxy to inspect its internals is a larger change. Showing authentication and the connection pools may require more space and a new layout. One option is to let the reader request that change explicitly, so a zoom gesture can stay smooth without laying out every nested component it passes over.

## Expand components in place

A reader studying Client → Proxy → Compute expands Proxy to follow a connection attempt through its caches and out to the control plane. They then expand Compute to see how Proxy's PostgreSQL connection pool interacts with PgBouncer. Both sets of internals need to stay visible together so the reader can follow the same attempt across the boundary.

When Proxy opens, first use nearby empty space. If the expanded box still needs room, ease Client and Compute a short distance apart. When Compute opens, try to keep the pool the reader was following in place. A useful test is whether the reader can keep following the connection without having to find the pool again.

### Collapse and restore positions

Start with Proxy and Compute both collapsed. What should happen when the reader closes Proxy depends on what else changed.

| Actions | Expected layout |
| --- | --- |
| Expand Proxy, then collapse it | Client, Proxy and Compute return to their original positions. |
| Expand Proxy, move Client, then collapse Proxy | Client stays where the reader placed it. The layout adjusts around it. |
| Expand Proxy, move its connection pool, collapse Proxy, then reopen it | The pool retains its new position within Proxy. |
| Expand Proxy, expand Compute, then collapse Proxy | Compute stays expanded. Nuanced recalculates the layout for the visible components, preserving manual placements. |

One way to support this is to track manual placements separately from temporary shifts made to accommodate expanded components. A previous layout can be reused when the expanded components and manual placements match.

### Proposal — prepare layouts locally

A person or agent could arrange the internals of Proxy and Compute independently. Reusing these arrangements would give the renderer a starting point without having to prepare every combination of expanded components. It could also use idle time to prepare likely next expansions in the current view.

On a first expansion with no prepared layout, a fast algorithm could place the internals and resolve nearby overlaps. One option is a short physics simulation with springs pulling existing components towards their previous positions. The renderer could animate towards the resulting positions once, keeping the simulation's oscillations off screen.

An agent could refine the layout in the background, for example by aligning the pool with PgBouncer to reduce crossing lines. Saving the result for the next visit or offering a preview would avoid a second unexpected shift while the reader is tracing the connection.

## Keep navigation and editing responsive

The diagram should follow the user's input throughout a pan, zoom or drag. For example, when someone drags the Payments router, they should see it move with the pointer even if recalculating all the connection paths takes longer.

Target 60 frames per second during sustained panning, zooming and dragging. That gives roughly 16.7 ms per frame. Measure gaps between frames and the time from input to visible feedback separately, since a smooth animation can still lag behind the pointer.

Use these orders of magnitude to design benchmarks. They describe a workload and leave maximum supported sizes open.

| Scope | Component instances |
| --- | --- |
| Entire repository | Hundreds of thousands |
| Active diagram, including off-screen instances | Thousands |
| Visible viewport | Hundreds |

Try both a company-wide overview and a densely connected service expanded in place. Record the number of visible connections alongside the instance count.

## Stretch goal — Markdown notes

After v1, authors could attach Markdown notes to individual flow steps and migration checkpoints. For example, a note on the failed transfer could explain what to check before retrying and link to a dashboard.

## Stretch goal — live collaboration

One option is to connect desktop peers using iroh. How peers coordinate edits remains open. For example, a session could have a host that orders changes, or peers could merge concurrent edits. Raft and conflict-free replicated data types (CRDTs) are possibilities to investigate. A useful design test is what happens when the host disconnects while two people are editing the same layout.

As in Lucidchart or Excalidraw, several people could work on the same diagram at once. During a migration review, one person could move the new processor while another adjusts the router. Each would see the other's edits as they happen.

## Stretch goal — live integrations

### Feature flags

During the Payments migration, a feature flag assigns 1% of eligible accounts to the new processor and 99% to the old one. The diagram labels both routes with their configured shares. When the team raises the rollout to 5%, the labels update to 5% and 95% in place. The reviewer can keep watching the same two paths without editing the model or refreshing the view.

The unit matters. If one account sends most of the requests, 1% of accounts could generate much more than 1% of traffic. A trace can show which path one purchase took. Measuring the traffic split would require observations across requests.

One possible plugin interface would let integrations attach live data to model elements. For feature flags, the model identifies the routes and an integration maps provider-specific flag variants to them. The diagram can then display the allocation without knowing how that provider stores or evaluates flags.

### OpenTelemetry

An optional OpenTelemetry extension could map spans from a recorded trace to model components and connections. A reviewer could follow the path of one purchase and use it as a starting point for a reusable flow.

During rollout, the same mapping could highlight paths as live trace samples arrive. A reviewer might see a purchase reach the new processor while the feature flag label still reads “1% of eligible accounts”. The highlight describes one sampled request. It leaves the configured percentage and the saved flow intact.

The extension would handle OpenTelemetry data and pass the mapped paths to Nuanced. Other trace sources could use the same path representation.

## Open questions

### Editing and sharing

- If only part of an agent request can be undone safely, should the editor undo that part immediately or keep the request intact until the reader resolves the conflict?
- What happens when a file changes on disk while the editor has unsaved changes to the same definition?
- Should shared layout links follow the latest revision or pin a specific commit? What should happen when the recipient has a different revision?
- Where should a tool persist a newly generated instance UUID when only the layout is being edited? When a nested template is reused, how should references distinguish its children in each parent?
- Should usage discovery include indirect dependencies or observed traffic as well as direct references?
- In a shared session, can each participant zoom independently? How should simultaneous edits to the same component be resolved and saved to Git?

### Views, flows and migrations

- Which devices and display resolutions should we benchmark? How much input latency and how many missed frames are acceptable?
- When there is too little room to expand in place, should the view allow neighbours to move off screen or zoom out to keep them visible?
- Should a saved layout remember the selected flow and filter mode?
- How should checkpoints be stored in Git? Can an author also import states from existing commits?
- Which positions are fixed during a migration? If the new processor cannot fit, who decides what moves?

### Optional integrations and backlinks

- How should a reviewer choose which live samples to follow on a busy diagram? What should a viewer see when a trace contains an unknown service?
- How should a viewer select an environment or audience when rollout rules vary? What should appear when the provider cannot supply a meaningful percentage or its data goes stale?
- Should annotations also be able to target connections, flow steps or migration stages?
- How should Nuanced surface references to missing components? Which Git revision should links open when browsing a historical model?
