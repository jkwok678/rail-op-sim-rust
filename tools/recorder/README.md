# Recorder

Records sessions of the TypeScript engine, for the Rust engine to be checked against. It needs Node 22.18 to 25
(Node 26 can no longer run TypeScript with enums)
and a checkout of rail-op-sim with its packages installed. Nothing is installed here and nothing is written to the
checkout.

```sh
node tools/recorder/cli.ts record                                  # remakes traces/
node tools/recorder/cli.ts random --seed 7 --count 500 --out DIR   # new random sessions, for the weekly job
node tools/recorder/cli.ts tests --out DIR                         # every session the web engine's own tests play
node tools/recorder/cli.ts verify FILE...                          # replays traces in the TypeScript engine
node tools/recorder/cli.ts stats [FILE...]                         # which commands, refusals and log lines they reach
```

`--web PATH` names the checkout; the default is `../rail-op-sim` beside this repository. Recording is refused when
`packages/shared` or `test-data` differs from the checkout's commit. Type check with
`node ../rail-op-sim/node_modules/typescript/bin/tsc -p tools/recorder` (the types assume the default checkout).

## A trace

One gzip file holding one JSON object in the canonical form below. The gzip header has no time, name or system, so the
same session gives the same bytes.

| Field | What it is |
|---|---|
| `format` | 1 |
| `name`, `source.commit` | The session, and the web commit it was recorded from |
| `needs` | Sorted, from `delays`, `failures` (points, signals and speed restrictions) and `trainFailures`: what the state has switched on at any point. Empty means the session needs none of them |
| `railway` | `serializeMap` output, the railway file form |
| `timetable` | The timetable file form |
| `options.seed`, `options.chances` | The engine's seed and its full chances |
| `options.snapshot` | Sometimes. The engine is resumed from it, as `createEngine` does with a snapshot |
| `steps` | `{cmd, result, digest}` for `handle`, `{advance, digest}` for `advance` |
| `checkpoints` | `{after, snapshot, view, log, timetables}` |

Sessions are recorded from the reloaded `railway` and `timetable`, so a trace alone reproduces them.

A snapshot is there for random play on the test railways and for many of the web tests (`test-*`), which write trains
straight into the state. The session starts from the state after that; if it was running, its first step is `run`, as a
resumed engine is always paused.

The web tests are played with a stand-in for `vitest` whose expectations all pass, so only the engine's calls count.
Tests that replace engine modules or draw their setup at random are left out. `chosenTests.ts` lists the ones kept in
`traces/`: each reached a branch of the engine that no session before it did, found by measuring coverage.

## Replaying

1. Load `railway` and `timetable` and create the engine from `options`.
2. Drain the log, take checkpoint `after: 0` and compare it.
3. For each step: call `handle(cmd)` and compare the result, or call `advance(seconds)`. Then drain the log, compare
   the digest, and if a checkpoint has `after` equal to the number of steps taken, compare it.

At a checkpoint, `log` is every line drained since the checkpoint before (from the engine's start for the first),
`snapshot` and `view` are what `snapshot()` and `view()` give, and `timetables` is what `drainTimetables()` gives.
`drainTimetables` sends only what changed since it was last called, so call it at checkpoints and nowhere else.
`drainChanges` is never called.

## Digest

FNV-1a, 64 bit (offset `0xcbf29ce484222325`, prime `0x100000001b3`), over the UTF-8 bytes of the canonical form of

```
{"logCut": …, "maxLateness": …, "newLog": […], "state": …}
```

`state`, `maxLateness` and `logCut` are those of `snapshot()` after the step. `newLog` is the lines drained after the
step. The snapshot's whole `log` is left out, as hashing up to 2,000 lines every step would grow with the square of
the session; every line is in the `newLog` of one step (or in checkpoint 0), and checkpoints hold the snapshot's log
in full. The view is not in the digest, so an engine without one can still be checked.

## Canonical form

- JSON with no spaces or line breaks (the file ends in one newline, which is not part of the form).
- Object keys sorted by UTF-16 code unit. For number keys such as those of `timetables`, that is as strings, so `"10"`
  comes before `"2"`.
- A field whose value is `undefined` is left out. `null` is written.
- Numbers as JavaScript's `String(x)` writes them: the shortest digits that read back the same, no `.0` on whole
  numbers, and an exponent (`1e-7`, `1e+21`) below 1e-6 or from 1e21. In Rust this is the `ryu-js` crate.
- Negative zero is `-0`. It must be read back as the float -0.0.
- `NaN` and the infinities cannot be written. The recorder stops if it meets one.
- Strings as `JSON.stringify` writes them: `\"`, `\\`, `\b`, `\t`, `\n`, `\f`, `\r`, other characters below U+0020 as
  `\u00xx` in lower case, everything else as itself. The recorder stops at a lone surrogate, and at a `Map`, `Set` or
  class instance.
