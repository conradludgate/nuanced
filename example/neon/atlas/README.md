# Neon atlas

[Record the demo locally](#record-the-demo) or run the desktop editor from the repository root.

```sh
cargo run --locked -p nuanced-desktop -- example/neon/atlas
```

This view brings the [public study through June 2025](../README.md) into one draft-1 project. The short codes in the model refer to the [source index](../SOURCES.md). The geometry is illustrative. The 47 components and 82 links include logical responsibilities, optional features and internal port wiring. They do not describe a particular deployment.

From left to right, follow connections through Proxy to primary compute, then trace WAL through Safekeepers or page reads through Pageservers. The upper lanes show the control plane and storage management. The lower lanes show autoscaling and log export.

## Repeat the experiment

1. Zoom into Proxy. Shift-drag from just below the title to the bottom right, staying inside the container. Ten components turn green.
2. Hold **R** for about two seconds. Watch the WebSocket upgrade, handshake, authentication and hash workers move into a row. Release to stop.
3. Repeat inside primary compute. Watch PgBouncer and PostgreSQL line up. Undo once to restore compute and again to restore Proxy.

[atlas.kdl](atlas.kdl) deliberately staggers the starting positions. The recording uses the editor's headless GPUI framebuffer with scripted camera movement, selection and fixed simulation steps. Playback speed demonstrates the interaction and does not measure rendering throughput.

## Record the demo

Use an empty output directory. The test resolves the path relative to the desktop crate. Run the encoder from the repository root.

```sh
NUANCED_RECORD=../../target/atlas-frames cargo test --release --locked -p nuanced-desktop record_neon_relaxation -- --ignored
ffmpeg -framerate 24 -i target/atlas-frames/%04d.png -c:v libx264 -crf 15 -pix_fmt yuv420p -movflags +faststart target/atlas.mp4
```
