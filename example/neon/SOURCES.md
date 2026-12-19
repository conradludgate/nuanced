# Public evidence for the Neon example

The cutoff is 2025-06-30 at 23:59:59 UTC. Blog dates are original publication dates. Linked web pages can receive later edits. Code links point to immutable revisions selected by commit date on each public repository's default branch. A commit is evidence of an available implementation, not evidence of a particular production rollout.

Each `from` value in the model lists evidence keys below. A boundary wire uses the evidence for its parent and child. A flow inherits the evidence of its steps. Identifiers, grouping, coordinates and the choice of sample paths are editorial. The links describe behaviour available at different dates.

## D1 — Client transports

The driver supports HTTP queries and WebSocket sessions. These are alternative entry points.

- [@neondatabase/serverless hits 1.0.0](https://neon.com/blog/serverless-driver-ga) (Mar 25, 2025)
- [HTTP vs. WebSockets: Which protocol for your Postgres queries at the Edge](https://neon.com/blog/http-vs-websockets-for-postgres-queries-at-the-edge) (Jul 11, 2023)
- [Serverless driver README](https://github.com/neondatabase/serverless/blob/8a8dbb61e8850881da6fd6846ec9893fcd358cd6/README.md)

## P1 — Proxy interfaces

The proxy accepts Postgres TCP, WebSockets and SQL over HTTP. The model uses logical ports and leaves listener configuration open.

- [proxy/README.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/README.md)
- [proxy/src/binary/proxy.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/binary/proxy.rs#L389-L421)

## P2 — Session establishment

WebSocket upgrades feed the Postgres connection handler. The model groups authentication and subsequent compute connection work by responsibility.

- [Quicker serverless Postgres connections](https://neon.com/blog/quicker-serverless-postgres) (Mar 28, 2023)
- [proxy/src/serverless/mod.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/mod.rs#L416-L475)
- [proxy/src/serverless/websocket.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/websocket.rs#L128-L173)
- [proxy/src/pglb/mod.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/pglb/mod.rs)
- [proxy/src/proxy/mod.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/proxy/mod.rs#L38-L142)
- [proxy/src/auth/backend/classic.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/auth/backend/classic.rs)

## P3 — Independent cache decisions

Access data and compute location have distinct lookup paths. Missing access data can trigger a control plane call. A cached node address can avoid a wake request. Some connection failures invalidate a cached result and retry.

- [proxy/src/control_plane/client/cplane_proxy_v1.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/control_plane/client/cplane_proxy_v1.rs#L289-L453)
- [proxy/src/proxy/connect_compute.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/proxy/connect_compute.rs#L79-L141)

## P4 — SQL over HTTP

A request can authenticate and obtain a connection while the JSON payload is read. With reuse enabled the backend checks for an idle connection before opening one. The example chooses an existing direct session.

- [HTTP vs. WebSockets: Which protocol for your Postgres queries at the Edge](https://neon.com/blog/http-vs-websockets-for-postgres-queries-at-the-edge) (Jul 11, 2023)
- [proxy/src/serverless/sql_over_http.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/sql_over_http.rs#L687-L830)
- [proxy/src/serverless/backend.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/backend.rs#L165-L204)
- [proxy/src/serverless/conn_pool.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/conn_pool.rs)

## P5 — Supporting proxy work

Password hashing has a worker pool. Redis notifications can invalidate project data. The usage reporter can send measurements to an HTTP service. These are code capabilities, with no claim about regional configuration.

- [proxy/src/scram/threadpool.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/scram/threadpool.rs)
- [proxy/src/auth/backend/mod.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/auth/backend/mod.rs)
- [proxy/src/redis/notifications.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/redis/notifications.rs#L195-L255)
- [proxy/src/usage_metrics.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/usage_metrics.rs)
- [proxy/src/binary/proxy.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/binary/proxy.rs#L469-L510)

## C1 — Compute lifecycle

A connection can cause a suspended compute to start. The control plane also suspends inactive databases and has a backing database. The start edge abstracts orchestration.

- [Cold starts just got hot](https://neon.com/blog/cold-starts-just-got-hot) (Jul 25, 2023)
- [Postmortem: Delayed Start Compute Operations](https://neon.com/blog/postmortem-delayed-start-compute-operations) (May 21, 2025)

## C2 — Primary startup

The startup wrapper obtains the commit position from safekeepers, requests a base backup and starts Postgres. It also exposes readiness and activity information. The cold flow models this primary startup sequence.

- [compute_tools/README.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/compute_tools/README.md)
- [pageserver/src/page_service.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/pageserver/src/page_service.rs#L2535-L2564)

## C3 — Endpoint selection

A pooled endpoint uses PgBouncer. A direct connection bypasses it. The compute box groups both options logically.

- [PgBouncer: The one with prepared statements](https://neon.com/blog/pgbouncer-the-one-with-prepared-statements) (Feb 15, 2024)
- [compute_tools/src/pgbouncer.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/compute_tools/src/pgbouncer.rs)

## S1 — Commit durability

The proposer sends write-ahead log records to safekeepers. A synchronous commit waits for quorum acknowledgement. Page reconstruction and S3 archival are separate work.

- [Architecture decisions in Neon](https://neon.com/blog/architecture-decisions-in-neon) (Jul 08, 2022)
- [How we scale an open source, multi-tenant storage engine for Postgres written in Rust](https://neon.com/blog/how-we-scale-an-open-source-multi-tenant-storage-engine-for-postgres-written-rust) (Apr 15, 2024)
- [docs/safekeeper-protocol.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/safekeeper-protocol.md#L1-L17)

## S2 — WAL distribution

The broker distributes timeline status for source selection and peer coordination. WAL flows directly from safekeepers to consumers. A safekeeper can back up segments to remote storage.

- [docs/storage_broker.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/storage_broker.md)
- [safekeeper/src/wal_backup.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/safekeeper/src/wal_backup.rs)
- [docs/safekeeper-protocol.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/safekeeper-protocol.md#L11-L17)

## S3 — Pageserver storage

Incoming WAL becomes immutable layers. A lookup can combine an image with deltas and use Postgres redo. Layer files can be transferred to and from S3. Cached data can avoid a download.

- [Persistent Structures: 2000x Speedup in Neon's WAL Indexing](https://neon.com/blog/persistent-structures-in-neons-wal-indexing) (May 19, 2023)
- [Architecture decisions in Neon](https://neon.com/blog/architecture-decisions-in-neon) (Jul 08, 2022)
- [docs/pageserver.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/pageserver.md)
- [docs/pageserver-storage.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/pageserver-storage.md)
- [docs/pageserver-services.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/pageserver-services.md)
- [pageserver/src/walredo.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/pageserver/src/walredo.rs)

## S4 — Reading sharded data

A representative read checks the local file cache. A remote request identifies a page and log position. Relation blocks are striped across storage shards, so one request need only reach the responsible shard.

- [How we scale an open source, multi-tenant storage engine for Postgres written in Rust](https://neon.com/blog/how-we-scale-an-open-source-multi-tenant-storage-engine-for-postgres-written-rust) (Apr 15, 2024)
- [pgxn/neon/pagestore_smgr.c](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/pgxn/neon/pagestore_smgr.c#L1373-L1441)
- [pageserver/src/page_service.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/pageserver/src/page_service.rs#L1110-L1140)

## S5 — Placement and recovery

The controller reconciles tenant shards across pageservers, manages generations, persists selected state in Postgres and can notify the control plane about new placements. The incident review describes heartbeats and failover.

- [Incident Review: Pageserver outage in us-east-1](https://neon.com/blog/incident-review-pageserver-outage-in-us-east-1) (Aug 21, 2024)
- [docs/storage_controller.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/storage_controller.md)
- [storage_controller/src/compute_hook.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/storage_controller/src/compute_hook.rs)

## S6 — Storage maintenance

The scrubber works on remote objects associated with pageservers and safekeepers, including data left behind after deletion.

- [storage_scrubber/README.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/storage_scrubber/README.md)

## R1 — Read replicas

Read-only compute can follow WAL from safekeepers and share page storage with the primary. The replica is collapsed in this example.

- [Introducing Same-Region Read Replicas to Serverless Postgres](https://neon.com/blog/introducing-same-region-read-replicas-to-serverless-postgres) (Jul 11, 2023)
- [docs/safekeeper-protocol.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/safekeeper-protocol.md#L11-L17)

## B1 — Branching

A project contains branches and compute endpoints. A child timeline can read inherited data from its ancestor at the branch point. An example read needs no full database copy.

- [Understanding Neon’s object hierarchy](https://neon.com/blog/neon-object-hierarchy) (Jun 07, 2023)
- [ketteQ uses Neon branching for scenario analysis](https://neon.com/blog/database-branching-for-postgres-with-neon) (Dec 06, 2022)
- [Time Travel with Serverless Postgres](https://neon.com/blog/time-travel-with-postgres) (Dec 07, 2022)
- [docs/glossary.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/glossary.md)
- [docs/multitenancy.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/multitenancy.md)
- [docs/pageserver-storage.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/docs/pageserver-storage.md#L64-L72)

## A1 — Vertical scaling

The VM monitor can signal pressure to a node agent. The agent seeks scheduler approval for more resources. NeonVM manages the VM allocation. QEMU and live migration are described in the project but omitted from this successful in-place resize.

- [1 Year of Autoscaling Postgres: How it’s going, and what’s next](https://neon.com/blog/1-year-of-autoscaling-postgres-at-neon) (Apr 15, 2024)
- [Neon Autoscaling is Generally Available](https://neon.com/blog/neon-autoscaling-is-generally-available) (Aug 26, 2024)
- [Scaling serverless Postgres: How we implement autoscaling](https://neon.com/blog/scaling-serverless-postgres) (Mar 29, 2023)
- [Autoscaling project overview](https://github.com/neondatabase/autoscaling/blob/73415c0bb93dc7d76756c7e1b9c5a8ae21559315/README.md)
- [compute_tools/README.md](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/compute_tools/README.md)

## O1 — Optional log export

Postgres sends logs to rsyslogd. An OpenTelemetry Collector receives syslog over TCP, enriches records with Kubernetes metadata and exports them. The destination is generic.

- [How We Export Postgres Logs to Third-Party Services](https://neon.com/blog/logs-open-telemetry) (Jun 24, 2025)
- [compute_tools/src/rsyslog.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/compute_tools/src/rsyslog.rs)

## M1 — WebSocket migration

The March 2023 post describes an earlier standalone WebSocket bridge and the subsequent native WebSocket support in the main proxy. The endpoints in the example are logical and the dates of deployment are unspecified.

- [Quicker serverless Postgres connections](https://neon.com/blog/quicker-serverless-postgres) (Mar 28, 2023)
- [proxy/src/serverless/websocket.rs](https://github.com/neondatabase/neon/blob/5f3532970e769ea57ffb3fa8ee538b41ebea9b39/proxy/src/serverless/websocket.rs)
