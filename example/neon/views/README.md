# Neon diagram studies

These five hand-drawn views explore the [Neon example](../README.md). They use the [layout hints](../layouts.kdl) and [flow steps](../flows.kdl) as a guide. Positions and spacing are illustrative. The diagrams are static and can be viewed without Nuanced.

## A connection at two levels of detail

![Collapsed and expanded views of the same pooled WebSocket connection](connections.svg)

Follow the numbered interactions across the lower view. The two cache lookups fit above the main path, leaving the handoff from Proxy to PgBouncer on the same horizontal line as the driver. This is the `pooled` example. The HTTP connection pool is outside this flow.

## Pause a page read

![The layer file returns to the pageserver at step seven of a read](read-miss.svg)

The `read-miss` flow is paused on the return journey from S3. The current reply is emphasised and the remaining steps stay visible in grey. The progress bar counts interactions, without making any assumptions about their duration.

## Separate commit from background work

![A quorum confirms the commit and pageservers process WAL independently](durability.svg)

This view brings together two flows that share the safekeepers. The numbered path follows `commit`. The lower half follows `ingestion`. Giving each path a separate direction lets the reader see where the synchronous wait ends. The background work has its own timing.

## Follow a resource request

![Compute signals pressure and receives a larger allocation after scheduler approval](scaling.svg)

The `upscale` flow starts and ends inside the same compute. A second row keeps the return path clear without drawing the compute twice.

## Compare migration checkpoints

![Two WebSocket checkpoints with a separate comparison between them](migration.svg)

The [WebSocket migration](../websocket-migration.kdl) keeps the driver and proxy fixed. The final view deliberately leaves the bridge's space empty. The middle row shows where the old and new routes differ, with no implied period of parallel operation.

All architectural examples use the [public source index](../SOURCES.md). Colours, timing cues and layouts are presentation choices.
