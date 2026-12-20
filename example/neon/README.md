# Neon through June 2025

This example models how a Postgres connection reaches compute, how compute reads and commits data, and how the surrounding services manage capacity and storage. It combines [public engineering posts and pinned source revisions](SOURCES.md) available by 30 June 2025. It is a historical reconstruction for exploring Nuanced's design. No single deployment is claimed to contain all the options shown together.

[Open the runnable atlas](atlas/) to explore all 47 components and [relax two groups independently](atlas/README.md#repeat-the-experiment).

[Browse five rendered diagram studies](views/README.md) covering expansion, flow playback and checkpoint comparisons.

## Start with the data path

```mermaid
flowchart LR
    client[Postgres client] -->|TCP| proxy[Proxy]
    driver[Serverless driver] -->|HTTP or WebSocket| proxy
    proxy -.->|Access or wake| control[Control plane]
    control -.->|Start| compute
    proxy -->|Direct or pooled| compute[Primary compute]
    compute -->|Page at LSN| pages[Pageservers]
    compute -->|WAL| sk[Safekeepers]
    sk -->|Committed WAL| pages
    sk -->|Replay| replica[Read replica]
    replica -->|Page at LSN| pages
    sk -->|WAL backup| s3[(Object storage)]
    pages <-->|Layer files| s3
```

Arrows show a request or data transfer. Dashed arrows show control work that a warm connection may skip. Replies are omitted. The [system model](system.kdl) also includes storage management, autoscaling, metrics and log export.

### Follow one connection

Compare `cold` and `pooled` in [the flows](flows.kdl). They deliberately exercise different transports, cache states and destinations. Those are independent choices.

1. Expand [Proxy](proxy.kdl). TCP and upgraded WebSocket streams reach the Postgres handshake. SQL over HTTP has its own request handler. A hit in the access cache does not establish that the compute address is cached. See [P2–P4](SOURCES.md#p2--session-establishment).
2. For a suspended primary, follow the wake request into [compute startup](compute.kdl). The startup wrapper obtains a commit log sequence number (LSN) from safekeepers and asks a pageserver for a base backup. The example elides the orchestration between the control plane and the wrapper. See [C1–C2](SOURCES.md#c1--compute-lifecycle).
3. For a pooled endpoint, follow the connection to PgBouncer and then a Postgres backend. Compare this with `http-reuse`, where an HTTP request borrows an existing direct connection inside Proxy. [HTTP connection reuse](SOURCES.md#p4--sql-over-http) and [PgBouncer](SOURCES.md#c3--endpoint-selection) are separate decisions.

### Explore the other paths

| Flow | What to look for |
| --- | --- |
| `read-miss` | A local file cache miss leads to a page request. In this example the [pageserver](pageserver.kdl) fetches a layer and replays changes to reconstruct the requested page. Other reads can avoid either step. |
| `branch` | A child timeline consults its ancestor for data inherited at the branch point. |
| `commit` and `ingestion` | The synchronous commit waits for a quorum of safekeepers. Processing write-ahead log (WAL) records into layers and uploading them happen separately. The broker carries status information. The WAL stream goes directly to the pageserver. |
| `replication` | A read replica follows WAL and can read pages from the same storage service as the primary. |
| `placement` | The storage controller coordinates shard placement. One management action can affect several pageservers. A storage shard represents a partition of tenant data. |
| `upscale` | A VM monitor signals memory pressure. The example follows the case where the scheduler approves extra capacity on the same node. |
| `log-export` | When enabled, Postgres logs go through rsyslogd and an OpenTelemetry Collector to a customer destination. This is a Neon feature, independent of Nuanced's proposed trace extension. |

### Compare two checkpoints

The [WebSocket migration](websocket-migration.kdl) models a [published change to the driver path](SOURCES.md#m1--websocket-migration). Compare the two complete graphs. The driver and Postgres proxy keep their positions, the bridge disappears and the WebSocket connection changes destination. The checkpoints cover only this path. No rollout percentages, dates of deployment or intermediate states are assumed.

## How to read the files

The [KDL authoring study](format/README.md) tries a more concise version of the connection example. Its [six mock commits](format/REVIEW.md) show how changes to routing, flows, layouts and checkpoints would look in review.

These KDL v2 documents are sample data for evaluating authoring and Git diffs. The vocabulary is provisional. Nuanced has no loader or renderer yet.

- Read `system.kdl`, `proxy.kdl`, `compute.kdl` and `pageserver.kdl` together. Each `component` has an example-local key, a display name and logical ports. An `inside` property places it inside another component. A box can represent a whole service, a group of nodes or an internal responsibility.
- An `edge` names an interaction between an output and an input. A `wire` connects a parent input to a child input or a child output to a parent output. Neither asserts a physical network hop. `from` keys refer to [sources](SOURCES.md).
- A `flow` selects ordered interactions by edge key. A `reply` follows a previous interaction in reverse. Internal calls, retries and replies can be omitted. The examples illustrate possible paths and contain no captured traffic.
- The [layouts](layouts.kdl) select a flow, expanded components and a focal area. Positions are relative to the parent. The migration has its own local names and placement hints. Coordinates are examples for testing layout stability.
- The example omits deployment-specific infrastructure, customer data, production identifiers and undocumented service internals. Names and relationships are logical. The evidence index lists the public sources used for this example.
