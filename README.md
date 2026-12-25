# rail-op-sim, native

A desktop version of [rail-op-sim](https://github.com/jkwok678/rail-op-sim) in Rust, with [GPUI Kit](https://github.com/longbridge/gpui-kit) for the interface. It opens the same railway and timetable files as the web app.

## Based on

This is a port of my web app, [rail-op-sim](https://github.com/jkwok678/rail-op-sim). That app is in turn based on Albert Ball's [railway-dot-exe](https://github.com/AlbertBall/railway-dot-exe), better known as Railway Operation Simulator or RailOS. Much of the railway model, the track pieces, the signalling and the timetable structure come from there.

The larger railways and timetables here were converted from ones made by the RailOS community: [Lea Valley Lines](https://github.com/Railway-Op-Sim/GB-Lea-Valley-Lines), [Midland Main Line South](https://github.com/Railway-Op-Sim/GB-Midland-Main-Line-South) and [Llandudno Junction](https://github.com/Railway-Op-Sim/GB-LlandudnoJct).

This project is not run or endorsed by the RailOS team.

## Progress

The plan and progress are in [RUST_PORT_PLAN.md](RUST_PORT_PLAN.md).

## Running it

```sh
cargo run --release -p rail-app
cargo run --release -p rail-app -- path/to/railway.yaml path/to/timetable.yaml
cargo run -p rail-cli -- check path/to/railway.yaml [path/to/timetable.yaml]
cargo run -p rail-cli -- import-rly path/to/file.rly out.railway.yaml
cargo run -p rail-cli -- import-ttb path/to/file.ttb out.timetable.yaml
cargo run -p rail-cli -- export-ttb path/to/file.timetable.yaml out.ttb
cargo run -p rail-cli -- replay traces/*.json.gz      # plays recorded sessions, and names the first difference
```

Pick a railway or one of the five interactive tutorials on the first screen, or switch between Railway, Timetable and Operate modes. In Operate mode, click a signal and then the next one to set a route, and right-click a train for its orders. In Railway mode, place track and elements from the palette, select areas to move, copy, turn or edit speeds and lengths, add labels and background pictures, set the home view, and save the railway or export a PNG image of the map. In Timetable mode, write the services that run on a finished railway, follow the list of problems as you type, analyse the timetable for clashes, and save it or export it as a text list, spreadsheet or RailOS `.ttb`. You can also import RailOS `.rly` railways and `.ttb` timetables directly or via the RailOS import dialog. Press `?` for the keys; drag to pan, scroll or pinch to zoom. Sessions save as you play and are offered again at the next start; `--data DIR` keeps saves somewhere else.

Xcode is not needed. See [docs/RELEASE.md](docs/RELEASE.md) to bundle, sign and notarize a macOS `.app` and `.dmg`.

## Checking it

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/check-guards.sh
```

`cargo test` plays every recorded session in `traces/`, and the engine must do the same as the web app's to the last digit. After a change to the engine, also play some new ones, and more random play than usual:

```sh
node tools/recorder/cli.ts random --seed 7 --count 1000 --out DIR   # needs a checkout of rail-op-sim beside this one
cargo run --release -p rail-cli -- replay DIR/*.json.gz
PROPTEST_CASES=5000 cargo test -p rail-sim scenarios
```

`cargo test` alone leaves out the app, so it does not build GPUI. CI runs once for each push to a pull request, so run these first.

## Licence

[GPL-3.0](LICENSE), as it is derived from RailOS, which has the same licence.
