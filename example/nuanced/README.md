# Nuanced inside Nuanced

Open this folder in Nuanced and follow the flow that explains how the flow reader works.

```sh
cargo run --locked -p nuanced-desktop -- example/nuanced --view editing --flow playback
```

Step from **Command palette** through **Flow playback** to **Live workspace**. Double-click **Scene layout** to expose the placement and routing steps. Toggle the reader's filter to watch the same projection change on screen.

## Six ways into the model

Open a layout from **Commands** or pass its name with `--view`. Use **Follow flow** or `--flow` for the walkthroughs.

| View | Flows | What to watch |
| --- | --- | --- |
| `overview` | All flows | The workspace feeds both the scene and the save path. The lower rows cover discovery and migration review. |
| `expanded` | All flows | All eight templates open together. Try relaxing the whole diagram. |
| `frame` | `first-frame`, `export-image` | The same geometry reaches either the canvas or a file. |
| `editing` | `playback`, `model-edit`, `relax`, `cancel`, `restore` | A preview can disappear before it reaches history. Undo starts from a recorded change. |
| `saving` | `save-layout`, `conflict` | Compare a successful write with the stop at the disk check. |
| `inspection` | `code-and-docs`, `catalogue`, `checkpoints`, `runbook`, `allocation` | Discover consumers, bind a runbook or follow a rollout snapshot into an open review. |

Try selecting **Fixed steps** inside **Relax selection** and choosing **Code and docs**. Nuanced finds the corresponding [source guide](SOURCE.md) using the markers in that file. The guide links to the Rust implementation. The scanner stays inside this example directory.

For a live experiment, leave the flow reader, Ctrl-click **Live workspace** and move **Undo history** in the template tab. Return to **editing** to see the change before saving. Undo in the template tab to restore the example.

## Relax the full diagram

```sh
cargo run --release --locked -p nuanced-desktop -- example/nuanced --view expanded
```

With nothing selected, choose **Relax layout** in the palette for 120 simulation steps. Watch **Fixed steps**, **Placement** and **Round trip** move towards their neighbours. Their starting offsets belong only to this view. **Undo** restores the whole diagram in one step.

To capture both states with the headless GPUI renderer, run `cargo test --release --locked -p nuanced-desktop expanded_walkthrough -- --ignored --nocapture`. The screenshots land in `target/frames/nuanced-expanded.png` and `target/frames/nuanced-relaxed.png`.

## How to read the arrows

[system.kdl](system.kdl) follows data and actions through one local application. Inputs, intermediate values and outputs are shown separately. A project can read the same files it will later save. A run can produce a migration that a later session opens. The arrows describe selected interactions and omit incidental calls and return values.

The [components](components/) group related work across Rust crates. [Template placements](defaults/) supply the internal geometry shared by the [views](views/). [Flows](flows.kdl) use the same named edges across all views. Following a flow illustrates the operation without executing it.

To check the example or export a diagram locally, run from the repository root with a new output filename.

```sh
cargo run --locked -p nuanced-kdl --bin nuanced-check -- example/nuanced
cargo run --locked -p nuanced-desktop -- example/nuanced --view saving --flow conflict --export target/conflict.svg
```
