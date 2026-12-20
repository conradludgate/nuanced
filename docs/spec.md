# Nuanced product requirements

This draft describes the intended product. The [v1 scope proposal](v1.md) groups requirements by release priority. **MUST** marks required behaviour and **SHOULD** marks a design preference. Proposals are under consideration. Stretch goals are optional capabilities. Requirements in those sections apply only if the capability is adopted. See the [design notes](design.md) for examples and open questions.

## Terms

- A **template** is a reusable definition. A **component** is an instance in the architecture, defined inline or by reference to a template. Connections join named ports on components.
- A **layout** records how to present the architecture. **Authored placements** are positions chosen by a person or agent. Temporary shifts to make room for expanded components are computed placements.
- A **view** is the diagram currently on screen, including any unsaved edits and active filters.
- A **flow** describes an ordered sequence of interactions over modelled connections. A call and its reply can be separate steps on the same connection.
- A **checkpoint** records one architecture state in a migration. The **canonical architecture** is the project's current reference model.
- A **runbook** describes the possible paths through an operation. A **run** records one occurrence of that operation.

## Local desktop application

r[desktop.files]
The native desktop application MUST let a user open a local project and save model and layout changes directly to its files.

r[desktop.offline]
A user MUST be able to open, browse, edit and save a local project without a network connection, account or separate server.

## Exploring a system

r[model.diagram]
Nuanced MUST render an architecture diagram from a system architecture model.

r[component.interfaces]
A component MUST be able to expose multiple named logical input and output ports that connections can reference individually.

r[component.ports.routing]
Flows entering through distinct logical ports MUST be able to follow different internal paths even when those ports share a network listener.

r[component.ports.wiring]
The model MUST explicitly record connections from a component's inputs to subcomponent inputs and from subcomponent outputs to the component's outputs. Expanding the component MUST reveal that wiring without requiring a selected flow.

r[component.definition]
An author MUST be able to define a component inline or reference a reusable template, both at the top level and inside another component.

r[component.instances]
A model MUST support multiple distinct instances of one component template, each with its own connections.

r[component.uuid]
Nuanced MUST accept hand-authored instances without UUIDs. A tool that needs a persistent instance identifier MUST automatically supply a missing UUID for that instance without assigning UUIDs to unrelated instances.

r[component.identity]
Once assigned, an instance's UUID MUST remain stable across renames, file moves and descriptive attribute changes, even when another instance has matching attributes.

r[component.sharing]
Multiple routes MUST be able to reference the same component instance when they pass through a shared deployment.

r[view.detail]
Hiding an instance in a view MUST leave the model's connections and instance identities unchanged.

r[view.collapse]
A user MUST be able to collapse an instance into a single node that retains its visible external connections.

r[view.expand]
A user MUST be able to expand a component in place while retaining the surrounding components and their connections in the same view.

r[view.expand.multiple]
A user MUST be able to keep several components expanded simultaneously and follow connections between their subcomponents.

r[view.zoom.detail]
As the user zooms out, Nuanced SHOULD reduce displayed detail to keep key labels legible and limit overlap, restoring detail as space becomes available.

r[view.responsiveness]
Nuanced MUST update the visible diagram continuously as the user pans or zooms, including while the gesture is in progress.

r[view.framerate]
Nuanced SHOULD sustain 60 frames per second while panning, zooming or dragging with hundreds of instances visible in a diagram containing thousands of instances, drawn from a repository containing hundreds of thousands.

## Following requests

r[flow.model]
A user MUST be able to define and follow a flow using the architecture model alone, without extensions or recorded telemetry.

r[flow.sketch]
A user MUST be able to draw, revise and discard a draft path directly on the diagram without publishing it.

r[flow.publish]
A user MUST be able to publish a draft as a named flow that others can reuse across layouts of the same architecture.

r[flow.visibility]
Selecting a flow MUST hide or dim unrelated components and connections according to the chosen mode. This includes unused connections between two participating instances.

r[flow.abstraction]
When a selected flow passes through components hidden by the layout, Nuanced MUST preserve the flow between visible steps while keeping those components abstracted until the user explicitly reveals them.

r[flow.overview]
Selecting a flow MUST highlight the path at the current level of detail and show the order of visible steps, including repeated use of the same connection.

r[flow.steps]
A reader MUST be able to select a visible step directly and move to the previous or next visible step in the same diagram.

r[flow.playback]
A reader MUST be able to play an animated traversal, pause it to inspect or change the current step and resume from the selected step.

## Reviewing migrations

r[migration.checkpoints]
An author MUST be able to save the current architecture as a checkpoint, edit it and save subsequent checkpoints without manually describing differences or changing earlier states.

r[migration.stages]
A user MUST be able to inspect each checkpoint independently and step through the checkpoints in order along a chosen migration path, including paths that stop before the target.

r[migration.diff]
A user MUST be able to compare two selected checkpoints in a separate diff that identifies the source, target and all added, removed or modified components and connections.

r[migration.layout]
Nuanced SHOULD plan the layout using components and connections across all known checkpoints, including those introduced later or retired before the final checkpoint.

r[migration.visibility]
When viewing a single checkpoint, Nuanced MUST show only components and connections present at that checkpoint, even if the layout reserves space for others.

r[migration.stability]
When moving between successive checkpoints, Nuanced SHOULD preserve the positions of unchanged components wherever the changed components fit in the available space.

r[migration.promotion]
Unless a team has configured automatic promotion, Nuanced MUST require an explicit user action to make the final checkpoint canonical. Viewing the final checkpoint or reaching full rollout alone does not promote it.

## Authoring

r[authoring.text]
People and agents MUST be able to edit both the architecture model and the layout directly in human-readable text files without running the graphical editor.

r[model.views]
Several views MUST be able to reference one independent architecture model. Structural edits MUST appear in every referencing view before save. Placements and expansion MUST stay local to the view. Unrelated models MUST remain unchanged.

r[model.edit]
Authors MUST be able to add an inline component or template instance, edit a display label, declare logical ports and connect compatible sibling ports. Invalid edits MUST leave the previous model and pending changes intact.

r[model.extract]
An author SHOULD be able to move an inline component's interface and internal structure into a new template. The selected declaration MUST retain its key, identity, metadata, label and external connections. Undo MUST restore the inline definition.

r[model.extract.layout]
Extracting an inline component MUST move the active document’s authored descendant placements and priorities, internal constraints, nested constraint overrides, child port anchors and internal route guides into the new template layout. References MUST be relative to the new template. The originating instance and subsequent instances MUST inherit these defaults. Extraction MUST preserve the instance’s own placement, boundary anchors, external relationships, expansion, visibility and focus in the original document and leave other layouts’ authored choices intact. Generated geometry and inherited defaults MUST NOT be copied. Undo and redo MUST move the model and layout together in one operation, including across saves.

r[model.reconnect]
An author SHOULD be able to change the endpoints of a named edge while keeping the edge key and preserving unrelated source text. Invalid endpoints MUST leave the draft unchanged.

r[model.remove]
An author SHOULD be able to disconnect a named edge or remove an unused component. The editor MUST reject removals that would leave dangling structural or layout references in any view. Undo MUST restore the declaration in its original file.

r[model.template.edit]
Editing a template's structure MUST update every instance of that template, including nested instances. Editing inside a template instance MUST take place in the owning template document. A view MUST NOT introduce structural overrides.

r[model.fork]
An author MUST be able to fork a selected template instance into an independent named template. Forking MUST copy its definition and default layout, retain nested template references, and change only the selected declaration's template reference. Instance identity, wiring and local layout choices MUST survive the fork.

r[authoring.graphical]
Opening a project MUST reflect changes made directly to its text files. Saving graphical edits MUST update the corresponding model or layout definitions.

r[authoring.roundtrip]
Opening and saving a model or layout without edits MUST leave its contents byte-for-byte unchanged.

r[authoring.diff]
Saving a graphical edit MUST limit changes to the affected definitions and references, preserving unrelated formatting, comments and entry order.

## Working with an agent

r[agent.daemon]
An external MCP client MUST be able to launch a standalone process for a project, inspect and render a view and persist validated edits without a desktop session. It MUST reject edits based on stale project contents.

r[agent.settings]
Readers MUST be able to configure and test the ACP executable and arguments from the desktop without sending a prompt. Saved settings MUST belong to the local user, outside project files, and apply to new sessions without interrupting existing ones.

r[agent.acp]
The desktop MUST use ACP for agent conversations. Only the agent in a live session may receive that session's private diagram tools. The desktop MUST NOT advertise an external MCP endpoint. Diagram edits remain unsaved until the reader saves.

r[agent.presence]
The canvas MUST distinguish agents from human participants and show each agent's selection separately from the user's selection.

r[agent.interaction]
A user MUST be able to continue navigating and editing the diagram while an agent works.

r[agent.render]
An agent MUST be able to request both SVG and raster renderings of the current diagram, including unsaved changes.

r[agent.identity]
Each agent MUST have a distinct identity that links its on-canvas activity, messages and edits, including when multiple agents use the same model.

r[agent.prompt]
A user MUST be able to prompt an agent inline on a selection of one or more components and hold a longer conversation in an integrated chat.

r[agent.history]
Both inline prompts and integrated chat MUST let a user revisit conversation history and inspect the diff attributable to each request, excluding unrelated concurrent edits.

r[agent.live]
By default, Nuanced MUST apply agent edits to the open diagram as they arrive without requiring per-edit approval or a manual reload.

r[agent.undo]
A user MUST be able to undo a selected agent request (all its diagram edits as one unit) while preserving independent edits by any participant, even after the agent disconnects.

r[agent.undo.conflict]
If undo would overwrite a later edit or invalidate a dependent change, Nuanced MUST surface the conflict and preserve the affected work until the conflict is resolved.

r[agent.context]
Nuanced MUST prepare context from the visible diagram and selection before a request without blocking interaction, and refresh stale context to reflect the view when the user submits the prompt.

## Controlling layout

r[layout.persistence]
The layout model MUST store authored placements and the expansion state of individual component instances independently of the architecture model.

r[workspace.documents]
New views MUST have their own files. The editor MUST keep separate tabs, selections, camera positions and undo and redo histories for views and template layouts. Opening an existing tab MUST focus it.

r[workspace.history.persistence]
Saving MUST retain the active session's per-document undo and redo histories for both model and layout edits. Returning to the saved revision MUST clear that document's dirty indicator.

r[workspace.history.references]
Undo and redo MUST validate references against the current workspace. If another document has removed a dependency, the editor MUST explain the conflict, leave the current document unchanged and keep the operation available for retry.

r[workspace.incremental]
Structural editing MUST reuse the resolved graphs of unrelated models and update transitive consumers of a changed template. Ordinary edits MUST operate on in-memory definitions without reparsing project files.

r[workspace.navigation]
Holding Ctrl MUST highlight visible template instances. Ctrl-click MUST open the instance's template layout without editing or expanding the instance.

r[workspace.inheritance]
A view MUST resolve placements, constraints, anchors and routes from the current in-memory template layouts through all levels of nesting. Local edits MUST take precedence and restoring a default MUST resume inheritance. Expansion belongs to each view.

r[workspace.dirty]
Tabs MUST indicate their own unsaved edits. Visible instances MUST indicate unsaved template dependencies through collapsed or expanded ancestors. Changes to a dependency alone MUST leave the consuming document clean.

r[workspace.save.recovery]
A multi-file save MUST preserve the previous and intended contents of each affected file through a process interruption during replacement. Opening a project with pending recovery data MUST identify it and leave the working tree untouched.

r[workspace.save]
Save MUST write only the active document's authored edits. Save all MUST write every dirty document. Saving or undoing a dependency MUST refresh indicators without losing unrelated pending edits.

r[layout.template]
An author MUST be able to define a template's default internal layout separately from its architecture definition. Each instance MUST inherit those constraints with references resolved relative to that instance.

r[layout.instance]
Within a layout, an author MUST be able to override one inherited constraint for one instance. Other constraints MUST continue to inherit changes to the defaults. Removing the override MUST restore the current default. Saving the override MUST leave the template defaults, model and other instances unchanged.

r[layout.composition]
A project MUST support switching between named layouts. A layout MUST be composable from declarations in several files with duplicate definitions diagnosed.

r[layout.constraints]
Authors MUST be able to constrain sibling alignment, relative spacing and pins with required or softer strengths. The editor MUST flag conflicting requirements and distinguish them from unmet preferences.

r[layout.drag]
During a drag, required relationships MUST move dependent neighbours on the constrained axes. Required pins MUST limit motion. Only the user's edit belongs in the authored layout.

r[layout.drag.reflow]
While dragging a nested component, expanded containers MUST resize to fit their contents and affected neighbours and routes MUST follow before release. Returning the pointer to its starting position MUST restore the starting geometry.

r[layout.motion]
Expansion and collapse SHOULD animate changes to surrounding geometry. Interrupted transitions MUST leave the latest view usable and never persist intermediate frames.

r[layout.physics]
Experimental physics refinement MUST use bounded deterministic steps independent of display cadence, respect feasible required constraints and keep simulation state out of saved files. In the editor, relaxation MUST run only on request. A hold gesture targets the selection or, with no selection, all visible components. Releasing the key MUST stop motion and record changed positions as one undoable edit. Manual placements SHOULD act as soft preferences. Nearby edges, centres and ports SHOULD attract without creating persistent constraints.

r[layout.routing]
Authors MUST be able to set relative port anchors and request a route past a specified side of a component. Routing MUST recompute from current geometry and avoid unrelated siblings where a clear path exists.

r[layout.inspector]
An author MUST be able to inspect relationships on the canvas, see indirectly moved neighbours, add constraints and change or remove them with undo. Editing an inherited constraint in a view MUST affect only the selected instance.

r[layout.multifile]
Saving a layout MUST patch existing entries in their owning files, validate the composed result and check for external changes before replacing any file. On conflict, pending edits MUST remain recoverable.

r[layout.visibility]
A saved layout MUST preserve visibility choices for individual components and connections, including those inside expanded components.

r[layout.visibility.performance]
Nuanced SHOULD skip rendering hidden elements and avoid computing internal layouts for hidden subtrees when displaying a filtered view.

r[layout.sharing]
A user MUST be able to share a link to a saved layout. When opened with access to the same project revision, the link MUST restore saved expansion, visibility and authored placements and bring the chosen focus into view.

r[layout.git]
Saving an expansion change alone MUST update only the expansion state. Temporary shifts of neighbouring components MUST NOT overwrite authored positions.

r[layout.seed]
Nuanced MUST support programmatic generation of an initial layout from the architecture model.

r[layout.human]
A person MUST be able to adjust component placement in a generated layout.

r[layout.agent]
An agent MUST be able to adjust component placement in a generated layout programmatically.

r[layout.expansion.initial]
When no prepared layout is available, Nuanced MUST provide an initial expanded layout without waiting for an agent.

r[layout.expansion.stability]
Expanding a component SHOULD use available space before moving neighbours, limit how far they move and animate any necessary displacement smoothly.

r[layout.collapse.restore]
When a collapse restores the original set of expanded instances, Nuanced MUST restore all previously visible positions from before expansion, provided the model, authored placements and visibility choices are unchanged.

r[layout.collapse.placement]
An authored placement made after expansion MUST take precedence over the earlier position on collapse and re-expansion. This includes placements of subcomponents within their parent.

r[layout.collapse.reflow]
Collapsing one instance MUST preserve the expansion state of its neighbours. If the resulting set of expanded instances differs from the set before expansion, Nuanced MUST recalculate the layout for the resulting view.

r[layout.responsiveness]
When a user drags a component, its displayed position MUST track the pointer throughout the drag without waiting for a full layout calculation to finish.

## Sharing components

r[repository.git]
Teams MUST be able to version their component definitions together in a shared Git monorepo.

r[repository.composition]
Nuanced MUST support composing a single architecture from definitions across multiple files and directories chosen by the organisation.

r[repository.identity]
Moving a component definition between files or directories MUST preserve its identity.

r[repository.ownership]
When editing an existing definition through a composed view, Nuanced MUST write the change back to its defining file so that repository ownership rules apply.

r[catalogue.discovery]
A team MUST be able to find components published by other teams in the shared catalogue.

r[catalogue.reuse]
A team MUST be able to reference another team's component in its architecture model without copying the definition.

r[catalogue.consumers]
A user MUST be able to locate the model definitions and files that directly reference a component without requiring traffic data or team ownership information.

## Creating and presenting diagrams

r[creation.blank]
A user MUST be able to start a local project with an empty model and an independent view without overwriting existing work.

r[creation.primitives]
The component library MUST offer editable inline primitives with a visual symbol and suggested logical ports, alongside reusable templates with internal structure. Both MUST use ordinary project declarations.

r[creation.library]
A user MUST be able to choose a project template by reference or import a built-in or local directory template with the definitions and layout defaults it depends on. Imported definitions MUST be editable locally, survive reopening without the source and never overwrite conflicting definitions.

r[creation.place]
A user MUST be able to drop a library item at a canvas position, name it, connect its ports, and undo insertion together with its initial placement. Model changes MUST reach other views without copying view coordinates.

r[creation.context]
A right-click MUST offer actions appropriate to the component or canvas under the pointer. A right-drag MUST pan without opening a menu or changing selection, even if it returns to its starting point.

r[creation.ports]
The editor MUST offer one connection handle per nonempty side of a local component, reveal logical names on hover and ask for each ambiguous endpoint at the pointer before naming the edge. Dragging in either direction MUST preserve the chosen output and input. Cancelling MUST leave the model unchanged. Routing and layout inspection MUST retain individual port anchors.

r[creation.naming]
Prompts for a single new name or display label MUST open next to the pointer and stay in the window. They MUST offer a grey suggestion that Enter accepts without typing. Typing, pasting or deleting MUST dismiss it for the rest of the prompt. Suggested keys MUST avoid existing names in the relevant scope.

r[creation.presentation]
SVG and PNG exports MUST preserve the component symbols and support transparent backgrounds and slide-sized output. Exporting MUST leave the model and its views unchanged.

## Proposal — attributes and metadata

r[component.attributes]
A user SHOULD be able to find instances by combining attributes such as application and shard, including when several instances share a display name.

r[component.metadata]
Authors SHOULD be able to attach arbitrary key-value metadata to a component and readers SHOULD be able to inspect it without Nuanced assigning ownership semantics to the keys.

## Visual runbooks

r[runbook.paths]
An author MUST be able to define multiple named paths from a shared checkpoint, including success, failure, retry, alternate destination, rollback and stopping without completing the operation.

r[runbook.explore]
A reader MUST be able to choose an alternative at a decision point, inspect the resulting checkpoints and follow request flows at each checkpoint without changing a recorded run.

r[runbook.history]
A recorded run MUST preserve the sequence of attempts and outcomes, including failures that leave the topology unchanged and rollbacks that restore a previous state.

## Proposal — repeatable operational migrations

r[migration.procedure]
An author SHOULD be able to describe a recurring operation once and reuse it with different component instances in each run.

r[migration.run]
Each run SHOULD have its own initial state, checkpoints and diffs. Starting another run SHOULD leave the procedure and earlier runs intact.

r[migration.state]
A checkpoint diff SHOULD show changes to modelled operational state, such as a node ceasing to accept new placements, even when the components and connections are unchanged.

## Proposal — migration transitions

r[migration.transition]
Nuanced SHOULD let a reader pause and resume a transition at any point. The view SHOULD identify the two checkpoints and distinguish additions, removals and modifications using both colour and visible symbols.

## Proposal — flows in the marketplace

r[flow.template]
A component author SHOULD be able to publish a flow with a template using logical ports to refer to interactions with external components.

r[flow.instance]
Nuanced SHOULD automatically offer applicable published examples on each instance using its own connections.

r[flow.eligibility]
Nuanced SHOULD exclude an example from the available paths on an instance if any port required by that example is disconnected.

r[flow.conditions]
An author SHOULD be able to express simple Boolean conditions that further restrict which examples apply.

r[flow.selection]
A reader SHOULD be able to choose an eligible example by name or request a random choice among eligible examples. If none qualify, Nuanced SHOULD report that no example matches.

## Proposal — model backlinks

These requirements are under consideration. The annotation syntax is open.

r[backlinks.discovery]
Nuanced SHOULD automatically discover references to model components in source code attributes and documentation annotations.

r[backlinks.navigation]
When a user inspects a component in any diagram, Nuanced SHOULD offer links to each discovered code declaration and documentation section that references it.

r[backlinks.relocation]
After rediscovering a moved annotation, Nuanced SHOULD link to its new location and drop the obsolete destination without requiring a model or layout edit.

## Stretch goal — Markdown notes

This capability is outside the scope of v1.

r[notes.markdown]
An author SHOULD be able to attach Markdown to a flow step or migration checkpoint for readers to view in context.

## Stretch goal — live collaboration

This capability is optional for the initial release.

r[collaboration.live]
Multiple people SHOULD be able to edit the same diagram concurrently and see each other's changes as they happen without manually refreshing.

## Stretch goal — live integrations

r[integrations.plugins]
Nuanced SHOULD let plugins supply live data for model elements without requiring changes to the diagram renderer for each provider.

### Migration promotion

r[migration.automation]
Teams SHOULD be able to configure an integration to promote the final checkpoint automatically when their chosen conditions are met.

### Feature flags

r[integrations.flags.mapping]
Teams SHOULD be able to associate feature flag outcomes with migration routes and retain those routes when switching flag providers.

r[integrations.flags.allocation]
When a provider reports a percentage rollout, the diagram SHOULD label the affected routes with their configured shares and identify what the percentages apply to, such as eligible accounts or requests.

r[integrations.flags.live]
When the integration reports a new allocation, the open diagram SHOULD update the affected labels in place without a manual refresh or model edit.

### Optional OpenTelemetry extension

r[flow.trace]
With the OpenTelemetry extension enabled, a user SHOULD be able to follow a recorded trace through the corresponding modelled components.

r[integrations.otel.authoring]
The extension SHOULD let a user draft a flow from the mapped path of a sampled request.

r[integrations.otel.live]
As live OpenTelemetry samples arrive, the extension SHOULD highlight the corresponding request paths in the open diagram without changing saved flows or configured rollout shares.
