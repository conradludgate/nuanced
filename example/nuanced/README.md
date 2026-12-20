# Nuanced inside Nuanced

Open this folder in Nuanced and follow the flow that explains how the flow reader works.

```sh
cargo run --locked -p nuanced-desktop -- example/nuanced --view editing --flow playback
```

Step from **Command palette** through **Flow playback** to **Live workspace**. Double-click **Scene layout** to expose the placement and routing steps. Toggle the reader's filter to watch the same projection change on screen.

## Four perspectives on one model

Use **Commands** to open another layout or pass its key with `--view`. The existing `overview` and `expanded` keys still work.

| Perspective | Layout key | What to look for |
| --- | --- | --- |
| [Architecture](views/architecture.kdl) | `architecture` | Read left to right from selected modules to their crates and direct dependencies. Flow reader belongs to desktop, while Flow resolver belongs to core. |
| [Runtime](views/runtime.kdl) | `runtime` | Follow `switch-tab`, `camera` or `relax`. The active document, tab camera and cached routes have different lifetimes. |
| [Workflows](views/00-overview.kdl) | `overview` | Follow `runbook` from the command palette through role binding, checkpoint creation and the shared layout engine. Expand Scene layout to see the same router used by `first-frame`. |
| [Everything](views/expanded.kdl) | `expanded` | Inspect all eight open templates alongside the three workspace crates and twelve direct external libraries. |

The runbook has two inputs. Follow `roles` to see where the procedure comes from, then `runbook` to see the active model supply the bindings. Both paths meet at Start run.

### Focused walkthroughs

| Layout | Flows | What to watch |
| --- | --- | --- |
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

To capture both states with the headless GPUI renderer, run `cargo test --release --locked -p nuanced-desktop expanded_walkthrough -- --ignored --nocapture`. The test captures all four perspectives and the relaxed state in `target/frames/nuanced-*.png`. The overview capture selects the runbook flow.

## What the views can express

All layouts share component identities. [The walkthrough test](../../crates/kdl/tests/nuanced.rs) checks that switching views keeps the same model in memory. It checks the static links separately from the 17 flows.

- **One parent per component.** The flow reader and resolver stay inside Flow playback. [Membership edges](dependencies.kdl) connect them to different crates. The architecture view can hide their siblings, but it cannot move them into crate containers. The remaining group headers and unused port dots are visible in the screenshot.
- **Visibility is explicit.** The architecture layout lists the runtime edges and wires to hide. Adding a dependency requires hiding it in each operational view. A filter by relationship kind would let new edges inherit the intended visibility.
- **All arrows look alike.** In Everything, module membership, Cargo dependencies and runtime traffic share a stroke. A line style per relationship would make that diagram easier to read.
- **Flows are linear.** The two inputs to Start run need separate walkthroughs. The request for checkpoint layout and the returned frames are explicit edges, so both directions remain visible.

## How to read the arrows

[system.kdl](system.kdl) follows data and actions through one local application. Inputs, intermediate values and outputs are shown separately. A project can read the same files it will later save. A run can produce a migration that a later session opens. The arrows describe selected interactions and omit incidental calls and return values.

The [components](components/) group related work across Rust crates. [Template placements](defaults/) supply the internal geometry shared by the [views](views/). [Flows](flows.kdl) use the same named edges across all views. Following a flow illustrates the operation without executing it.

To check the example or export a diagram locally, run from the repository root with a new output filename.

```sh
cargo run --locked -p nuanced-kdl --bin nuanced-check -- example/nuanced
cargo run --locked -p nuanced-desktop -- example/nuanced --view saving --flow conflict --export target/conflict.svg
```
