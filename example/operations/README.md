# Practice a storage drain

Run this fictional scenario from the repository root.

```sh
cargo run --locked -p nuanced-desktop -- example/operations
```

1. Choose **Commands → Review migration drain**. On the success path,
   compare the first two visits. Storage A stops accepting placements.
   The read routes stay the same.
2. End the comparison and choose **Run · rehearsal**. Select visit 4,
   when C is unavailable. **Flow · read-two** still reaches A. Next shows
   a failed retry, followed by rollback. Each attempt has its own outcome.
3. Return to visit 4. Choose **use-d**, then Next. The read now reaches D.
   Try **stop** to inspect a path ending before retirement. Switching paths
   keeps the closest matching visit, preferring the same outcome.
4. Return to the rehearsal to see the original attempts. Escape leaves
   review. The live model still has both shards on A.

![The second read reaches D after the alternate transfer](../../docs/runbook.png)

## Authoring the draft

[drain.kdl](drain.kdl) defines complete, independent checkpoints. A
`path` is one possible sequence. A `run` records what happened. Both list
`visit` entries naming a checkpoint and optionally an outcome. Visiting
the same state twice preserves a failed attempt without duplicating the
architecture. Revisiting an earlier state can represent a rollback.

A migration-local `flow` lists ordered `step` entries by scoped edge key.
The reviewer resolves it at each visit, so the endpoint can change. If a
step is unavailable, the reviewer reports that for the selected checkpoint.
Use the text files to edit paths, runs and flow definitions. The reviewer
does not execute operations or change a recorded run.

## Reuse the handoff procedure

Choose **Start run of handoff**, type `first a b` and press Enter. The
editor writes `migration-first.kdl` and opens it for review. The first
read goes to A. After the transfer, the read goes to B. Escape, then
try `second b c` to rehearse a different transfer.

[The procedure](handoff.kdl) declares its roles in argument order.
Choose distinct top-level components with the required ports. Their
keys, labels and persistent IDs are bound once. The procedure defines
the modelled subset of the initial state, changes to attributes, routes,
checkpoints and possible paths. Fixed components stay as written.

A run is a standalone migration document. Its snapshots and diffs remain
available after the procedure changes. Add a `run` itinerary to that file
to record actual visits. Starting a run performs no infrastructure actions,
promotes no checkpoint and leaves other editor drafts unsaved.

## Record a visit

After starting `first`, return to the diagram with Escape. Choose
**Record visit in first** and enter `actual before Transfer started`.
This creates the recorded itinerary `actual` inside that migration file
and opens the new visit. Repeat the command to append visits.

```text
actual before Destination unavailable
actual before Retrying transfer
actual drained Retry succeeded
actual before Rolled back
```

The first two words are the itinerary and checkpoint keys. The remaining
text is the outcome. Recording writes immediately and checks that the
previous visits are unchanged. Browsing, comparing and switching paths
remain read-only.
