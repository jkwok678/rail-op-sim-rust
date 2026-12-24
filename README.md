# rail-op-sim, native

A desktop version of [rail-op-sim](https://github.com/jkwok678/rail-op-sim) in Rust, with [GPUI Kit](https://github.com/longbridge/gpui-kit) for the interface. It opens the same railway and timetable files as the web app.

The plan and progress are in [RUST_PORT_PLAN.md](RUST_PORT_PLAN.md).

## Running it

```sh
cargo run --release -p rail-app                       # opens Lea Valley
cargo run --release -p rail-app -- path/to/railway.yaml
cargo run -p rail-cli -- check path/to/railway.yaml
```

Drag to pan, scroll or pinch to zoom, F to fit the railway. Xcode is not needed. There are no trains yet: that is the next phase.

## Checking it

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/check-guards.sh
```

`cargo test` alone leaves out the app, so it does not build GPUI. CI runs once for each push to a pull request, so run these first.

## Licence

GPL-3.0, as it is derived from RailOS.
