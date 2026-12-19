# Nuanced product requirements

Draft for discussion. Each requirement describes behaviour a user should be able to verify.

## Local desktop application

r[desktop.files]
The native desktop application MUST let a user open a local project and save model and layout changes directly to its files.

r[desktop.offline]
A user MUST be able to browse and edit a local project offline without an account or a separate server.

## Exploring a system

r[model.diagram]
Nuanced MUST render an architecture diagram from a system architecture model.

r[component.interfaces]
A component MUST be able to expose multiple named logical input and output ports that connections can reference individually.

r[component.ports.routing]
Flows entering through distinct logical ports MUST be able to follow different internal paths even when those ports share a network listener.

r[component.instances]
A model MUST support multiple distinct instances of one component template, each with its own connections.

r[component.sharing]
Multiple routes MUST be able to reference the same component instance when they pass through a shared deployment.

r[view.detail]
Views MUST be able to show or omit an upstream component while preserving the underlying route and the identity of the components that remain visible.

r[view.collapse]
A user MUST be able to represent a component and its internal structure as a single component in the diagram.

r[view.expand]
A user MUST be able to expand a component in place while retaining the surrounding components and their connections in the same view.

r[view.expand.multiple]
A user MUST be able to keep several components expanded simultaneously and follow connections between their subcomponents.

r[view.zoom.detail]
As the user zooms out, Nuanced SHOULD reduce displayed detail to keep key labels legible and limit overlap, restoring detail as space becomes available.

r[view.responsiveness]
Nuanced MUST update the visible diagram continuously as the user pans or zooms, including while the gesture is in progress.

## Following requests

r[flow.model]
A user MUST be able to follow a request through successive connections in the model without supplying a recorded trace.

r[flow.definition]
A user MUST be able to define a flow through modelled connections without installing an extension or supplying telemetry.

r[flow.sketch]
A user MUST be able to draw, revise and discard a draft path directly on the diagram without publishing it.

r[flow.publish]
A user MUST be able to refine a draft path and publish it as a named flow that others can reuse across layouts.

r[flow.visibility]
When a user selects a flow, Nuanced MUST automatically hide or dim components and connections outside that flow according to the user's chosen mode.

r[flow.connections]
Nuanced MUST apply the selected mode to connections outside the flow even when both endpoints participate in it.

r[flow.abstraction]
When a selected flow passes through components hidden by the layout, Nuanced MUST preserve the flow between visible steps while keeping those components abstracted until the user explicitly reveals them.

r[flow.overview]
Selecting a flow MUST highlight the complete path at the current level of detail and show the order of its interactions.

r[flow.steps]
A reader MUST be able to select a visible step directly and move to the previous or next step in the same diagram.

r[flow.playback]
A reader MUST be able to play an animated traversal, pause it to inspect or change the current step and resume from the selected step.

## Reviewing migrations

r[migration.checkpoints]
An author MUST be able to save the current architecture as a checkpoint, edit it and save subsequent checkpoints without manually describing differences or changing earlier states.

r[migration.stages]
A user MUST be able to step through a migration from the current architecture through intermediate states to the target architecture.

r[migration.diff]
A user MUST be able to inspect either checkpoint independently or open a separate diff identifying the source and target checkpoints and the added, removed and modified components and connections.

r[migration.transition]
Nuanced SHOULD let a reader pause and resume a transition between checkpoints at any point, with changes distinguished by colour and visible markers. A paused transition SHOULD be identifiable as a comparison between the two checkpoints.

r[migration.layout]
Nuanced SHOULD plan the layout using components and connections across all known checkpoints, including those introduced later or retired before the final checkpoint.

r[migration.visibility]
Space reserved for other checkpoints MUST NOT cause components or connections absent from the selected checkpoint to appear in its diagram.

r[migration.stability]
When moving between successive stages, Nuanced SHOULD preserve the positions of unchanged components wherever the changed components fit in the available space.

r[migration.promotion]
By default, making a migration's final checkpoint the canonical architecture MUST require an explicit user action.

r[migration.automation]
Teams SHOULD be able to configure an integration to perform the same promotion automatically when their chosen conditions are met.

## Authoring

r[authoring.text]
People and agents MUST be able to edit both the architecture model and the layout directly in human-readable text files without running the graphical editor.

r[authoring.graphical]
The graphical editor MUST reflect edits to either file when opened and save graphical changes to the corresponding model or layout text.

r[authoring.roundtrip]
Opening and saving a model or layout without edits MUST leave its contents byte-for-byte unchanged.

r[authoring.diff]
Saving a graphical edit MUST limit changes to the affected definitions and references, preserving unrelated formatting, comments and entry order.

## Working with an agent

r[agent.presence]
In a shared editing session, a user MUST be able to distinguish an agent from a human participant and identify the agent's selection and edits independently of their own.

r[agent.interaction]
A user MUST be able to initiate a task from the diagram and continue navigating and editing while the agent works. Agent edits MUST appear in the open diagram without a manual reload.

r[agent.render]
An agent MUST be able to request both SVG and raster renderings of the current diagram, including unsaved changes.

r[agent.identity]
Each agent MUST have a distinct identity that links its on-canvas activity, messages and edits, including when multiple agents use the same model.

r[agent.prompt]
A user MUST be able to prompt an agent inline on a selection of one or more components and hold a longer conversation in an integrated chat.

r[agent.history]
Both inline prompts and integrated chat MUST let a user revisit conversation history and inspect the diff attributable to each request, excluding unrelated concurrent edits.

r[agent.live]
By default, Nuanced MUST apply agent edits directly to the open diagram without requiring approval for each edit.

r[agent.undo]
A user MUST be able to undo the edits attributable to a selected agent request while preserving independent changes by other participants.

r[agent.undo.conflict]
If undoing a request would overwrite a later edit or invalidate a dependent change, Nuanced MUST identify the conflict before discarding anyone else's work.

r[agent.context]
Nuanced MUST prepare context from the visible diagram and selection before a request without blocking interaction, and refresh stale context to reflect the view when the user submits the prompt.

## Controlling layout

r[layout.persistence]
The layout model MUST store authored placements and the expansion state of individual component instances independently of the architecture model.

r[layout.visibility]
A saved layout MUST preserve visibility choices for individual components and connections, including those inside expanded components.

r[layout.visibility.performance]
Nuanced SHOULD skip rendering hidden elements and avoid computing internal layouts for hidden subtrees when displaying a filtered view.

r[layout.sharing]
A user MUST be able to share a link to a saved layout that opens with the chosen instances expanded, the authored placements preserved and the intended components in view.

r[layout.git]
Saved layouts MUST use a human-readable text representation suitable for versioning in Git. Saving an expansion change alone MUST leave unrelated entries and authored coordinates unchanged.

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
When collapsing a component restores the previous set of expanded components and no other layout edits have intervened, Nuanced MUST restore the component positions from before expansion.

r[layout.collapse.placement]
Nuanced MUST preserve manual placements across collapse and re-expansion, including the positions of subcomponents within their parent.

r[layout.collapse.reflow]
When another component expanded in the meantime remains open, Nuanced MUST keep it expanded and recalculate the layout for the remaining visible components.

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
A component owner MUST be able to discover which teams use that component in their architecture models.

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

## Stretch goal — live collaboration

This capability is optional for the initial release.

r[collaboration.live]
Multiple people SHOULD be able to edit the same diagram concurrently and see each other's changes as they happen without manually refreshing.

## Stretch goal — live integrations

r[integrations.plugins]
Nuanced SHOULD let plugins supply live data for model elements without requiring changes to the diagram renderer for each provider.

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
