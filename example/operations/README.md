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
