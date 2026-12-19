# Nuanced

Nuanced is a proposed architecture diagram tool for exploring systems at different levels of detail, following requests and planning migrations.

Imagine following a purchase from Checkout to Payments. Zoom into Payments to see how the router chooses a processor. Step through a migration to see the new processor take over while the rest of the diagram stays in place.

The goal is to keep the architecture model in Git so teams can share component definitions and arrange their own views of the same system.

## Project status

Nuanced is in the design phase. There is no runnable implementation yet.

- [Design notes](docs/design.md) walk through the Payments example, proposed integrations and open questions.
- [Draft specification](docs/spec.md) describes the intended behaviour using [Tracey](https://tracey.bearcove.eu/) requirement identifiers.
- [Proposed v1 scope](docs/v1.md) groups requirements by priority and describes four walkthroughs for evaluating the release.
- [Testing strategy](docs/testing.md) defines the first end-to-end regression and how to check geometry, interaction, screenshots and performance.
- [Rust architecture](docs/architecture.md) proposes crate boundaries and an implementation sequence for the first desktop milestone.
- [Neon example](example/neon/) explores a public architecture through connection, storage and scaling flows.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
