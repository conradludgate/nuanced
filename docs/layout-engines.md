# Rust layout engines

Research note for the [first desktop milestone](architecture.md). This is a source and API review. We haven't measured visual quality or latency yet.

For Nuanced, a nested layout must route connections through the correct exposed ports while both endpoints are expanded. Incremental layout has two separate goals. We want to limit the work per edit and also limit movement of things the reader was looking at. A fast full redraw can still lose the reader. A solver can reuse previous work and still move every node.

## Candidates

| Library | Nesting and routing | Behaviour after edits |
| --- | --- | --- |
| [elk-layout 0.12.7](https://github.com/openedges/elk-rs) | [ELK Layered](https://eclipse.dev/elk/reference/algorithms/org-eclipse-elk-layered.html) supports ports, orthogonal routes and edges across levels. The Rust importer implements `INCLUDE_CHILDREN`. | Interactive phases reuse geometry. The node placer can move later nodes to satisfy spacing. Some model-order options are rejected inside included children. |
| [graphlay 0.5.0](https://docs.rs/graphlay/0.5.0/graphlay/) | Lays out children first, splits edges at compound boundaries and joins the segments. | [Seed modes](https://docs.rs/graphlay/0.5.0/graphlay/options/enum.SeedMode.html) help with flat views. Compound layout clears positions and pins in its subgraphs. [Reroute](https://docs.rs/graphlay/0.5.0/graphlay/fn.reroute.html) rejects nested input. |
| [dagre 0.1.1](https://docs.rs/dagre/0.1.1/dagre/layout/index.html) | Builds a nesting graph and subgraph borders. We'd need to map logical ports to specific boundary crossings. | A batch layout baseline. I found no documented API for preserving placements across edits. |
| [compograph-layout 0.1.0](https://docs.rs/compograph-layout/0.1.0/compograph_layout/driver/struct.LayoutDriver.html) | [Post-processing](https://docs.rs/compograph-layout/0.1.0/compograph_layout/compound/index.html) separates top-level groups and fits containers around descendants. | Its GPUI driver can pass previous positions to the engine. The [hierarchical engine](https://docs.rs/crate/compograph-layout/0.1.0/source/src/hierarchical.rs) recomputes ranks and keeps previous coordinates for fixed nodes only. |
| [kasuari](https://docs.rs/kasuari/latest/kasuari/) | Cassowary solver. Nuanced would choose ordering and routing. | Supports incremental edits to linear constraints with strengths. Useful for keeping siblings near authored positions when one grows. |

Two implementation details affect the choice. The Rust ELK [importer] checks combinations of hierarchy and ordering settings, and its [interactive placement] adjusts coordinates within a layer. Test the actual configuration we intend to ship. In graphlay the [compound pass] discards the very inputs we'd use to preserve manual edits. We could instead call its flat layout once per container and handle boundary ports ourselves.

[importer]: https://github.com/openedges/elk-rs/blob/b2732b3488d41a5e7062c07f593dfb3fd5785b38/plugins/org.eclipse.elk.alg.layered/src/org/eclipse/elk/alg/layered/graph/transform/elk_graph_importer.rs#L441-L472
[interactive placement]: https://github.com/openedges/elk-rs/blob/b2732b3488d41a5e7062c07f593dfb3fd5785b38/plugins/org.eclipse.elk.alg.layered/src/org/eclipse/elk/alg/layered/p4nodes/interactive_node_placer.rs
[compound pass]: https://github.com/aarkue/graphlay/blob/c7d8775b03a39372a372022e403d7179222052bd/src/compound.rs#L312-L330

## Physics-based expansion

Try a local simulation as another [layout engine](architecture.md#swappable-layout-engines). When Proxy A expands, start its children at their generated or saved offsets. Treat the expanded box as one body among its siblings. Push overlapping boxes apart, damp motion and use springs to pull displaced siblings back towards their preferred positions. Hold the dragged node fixed and leave distant branches alone. Widen the affected region if the immediate neighbours have nowhere to move.

Use fixed simulation steps and stable instance ordering. Stop when movement and overlap fall below tolerances or an iteration limit is reached. Report remaining overlaps. Frame rate controls how often we show progress. It must have no bearing on the final positions. Discard velocities on collapse and rebuild from the current expansion set and authored offsets.

## Proposed comparison

Try ELK Layered for the initial drawing. Compare a full interactive ELK pass on expansion against reusing the existing scene and laying out only the newly opened container. For the local approach, propagate changed bounds to ancestors, move siblings only where space runs out and reroute edges whose anchors moved or whose paths became obstructed. Keep authored placements separate from these temporary displacements.

Start with the [Neon fixture](../example/neon/format/system.kdl). Use identical box measurements, stable input order and a fixed camera.

1. Open the collapsed view, expand Proxy A, then expand Compute. Check that A goes through the pool and B still reaches Postgres directly. Inspect every boundary anchor.
2. Collapse Proxy A while leaving Compute open. Compare with expanding only Compute from the original view. Repeat with a manual connector move and check that reopening restores its parent-relative offset.
3. Record the number of previously visible siblings moved, maximum displacement in diagram units, changed routes, overlaps and crossings. Record cold and repeated layout times separately. Repeat with additional shards to see how work scales with unrelated siblings.
4. Compare local physics with direct displacement from the same seed. Measure time to first usable frame, time to settle and peak movement during the transition. A node that swings across the diagram and returns would look stationary in a final screenshot.

If simple local spacing moves too many neighbours, try Kasuari. For two horizontally adjacent boxes, require the right box to start beyond the left box plus a gap and give each a weaker preference for its saved position. Nuanced still has to choose which box goes on which side. Rebuild those choices from the current expansion set and authored layout so collapse order cannot introduce drift.
