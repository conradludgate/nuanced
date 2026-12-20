# KDL authoring study

[Read the six mock commits](REVIEW.md) to see what a reviewer would encounter. The files here show the final state. This is a small alternative to the [original example](../README.md), focused on how people edit a diagram. The original remains the source for wider Neon coverage. The two-shard topology and failure scenario are fictional.

## File revision

Each complete file starts with `nuanced "draft-1"`. This experimental marker identifies the vocabulary shared by models, flows, layouts and checkpoints. The snippets below omit the header. See the [versioning proposal](../../../docs/design.md#proposal--version-each-file) for upgrade behaviour.

## Inline or reusable?

Use `component` wherever an instance belongs. For a one-off component, declare its ports directly.

```kdl
component access "Authentication" {
    in login
    out connect
}
```

To reuse that definition, give it a template name and keep the local component key.

```kdl
template authentication label="Authentication" {
    in login
    out connect
}

component access template=authentication
```

Both versions expose `access.login` and `access.connect`. The named `template` property distinguishes a reference from a display label. A component referencing a template can still carry its own attributes, as the two proxies do in [the system model](system.kdl).

## How much should a reference say?

Consider the same connection written three ways. The first follows the original example's style. The other two use KDL v2 bare strings.

```kdl
edge "session-a" "proxy-a.pooled" "db.pooled" "Pooled connection"
edge session-a from=proxy-a.pooled to=db.pooled
edge session-a proxy-a.pooled db.pooled
```

The candidate uses the third form. Every edge reads left to right with a key, an output and an input. Add a named property for optional detail. For a longer connection with similar endpoints the middle form may be easier to review. Comparing those two forms is still useful.

## Where does a name resolve?

- [Proxy](proxy.kdl) and [Compute](compute.kdl) each define a template. Nesting puts child names and wires next to their ports. Inside a template, `self` refers to the boundary. An `edge` names an interaction. A `wire` maps a port across the boundary without adding a step.
- [System](system.kdl) composes those templates. In this study the files share one project namespace, so moving a definition between files does not change its key. A short key such as `proxy-a` is independent of the display label. The dot separates the instance from a member. Reserve dots in keys for this experiment.
- The optional TypeID appears once on the instance. A tool can track that identity across a rename, but it still has to rewrite textual references if the **key** changes. Changing a **label** leaves them alone. The two shards share one `db` instance.
- [Flows](flows.kdl) refer to edges by key. `use proxy-a.establish` inserts the template's steps with the instance prefix. `follow pooled through=proxy-a.login` takes the prefix of the expanded flow including the login attempt. The example needs only a single occurrence of that step. Repeated or missing targets would need a diagnostic.
- [Layout](layouts.kdl) refers to instances and their children. One placement per line keeps dragging local to one line. The offset of a child is relative to its parent.
- [Migration](migration.kdl) holds two self-contained snapshots. Matching keys identify the same logical object across this comparison. A template edit elsewhere cannot change either snapshot. The tradeoff is repetition when a large model changes very little.

## What the patches reveal

**Check the route as well as the names.** In commit 2, `db.direct` maps to `pg.session`. The `assign` edge starts at `pool.backend`, which the direct route never visits. A name lookup alone would accept an obsolete final step.

**Review the expanded path.** Commit 6 shortens the two flows, but edits to a shared path can affect several callers. A useful review view would list those callers and compare their expanded steps. For this refactor the expanded paths should be identical before and after.

**Keep snapshot storage open.** Commit 5 adds a whole checkpoint. A reviewer looking for the removed bridge will find the [visual comparison](../views/migration.svg) more helpful than the Git additions alone.

The sample files use KDL v2 syntax. The [desktop prototype](../../../README.md#try-the-connection-study) loads the model and edits the layout. It can also follow and publish flows and compare the historical checkpoints. Evidence keys in comments refer to the [public source index](../SOURCES.md).

### Reading the draft in the editor

The desktop reader supports ordered `step` edges, `use instance.path` with
a sequence of template steps, a leading `follow other through=edge` and a
final `stop "reason"`. A top-level flow belongs to the anonymous system.
For a named model, write `flow pooled "Pooled session" model=region { … }`.
Opening a flow checks port continuity through boundary wires. The reader
reports a disconnected path, ambiguous wiring, a missing or repeated
`through` target or a cycle in `follow`. A path with several possible
routes through a boundary needs a future syntax for choosing one.

Each occurrence keeps its own number. Gaps in numbering show where the
current layout abstracts interactions. Closing the reader drops its filter.
Sketch flow publishes new sequences of named edges. Editing existing flows,
factoring out template paths and adding stop reasons require changing the
KDL and reopening the project.

### Publishing examples with a template
<!-- documents: @proxy -->

[Proxy](proxy.kdl) supplies three examples. A consumer can reuse a local
path inside an example. The surrounding model supplies the edges.

```kdl
example pooled "Pooled session" {
    enter ws
    use establish
    leave pooled
}
```

On A this resolves to `socket-a`, the three local steps and `session-a`.
On B the pooled port is disconnected, so the direct example applies
instead. Both proxies can demonstrate a rejected login ending at
`stop "Authentication failed"`. Enclosing wires are followed to the
nearest named edge. A disconnected or ambiguous port, a missing step or
a break in continuity makes the example unavailable.

Before `enter`, add `when enabled` to require `attributes enabled=#true`
on the instance, or `unless enabled` to require explicit `#false`. All
conditions must hold. A missing attribute or a string matches neither.
Use `step` for a local edge and `use` for a local path. Finish with exactly
one `leave` or `stop`. This draft models a linear request.
