# Recorded sessions

Sessions of the TypeScript engine at `12c8a46`, which the Rust engine must match. The format is in
[tools/recorder/README.md](../tools/recorder/README.md). Do not edit them by hand; make them again with

```sh
node tools/recorder/cli.ts record   # --web PATH if the checkout is not ../rail-op-sim
node tools/recorder/cli.ts verify traces/*.json.gz
```

`log-*` are random command logs, `railway-*` random play on the hand-built test railways, `hand-*` written by hand
and `lea-valley-*` the scripted signaller. **Needs** is what is switched on at some point in the session.
**Snapshot** marks a session that starts from a saved state.

| Trace | Steps | Checkpoints | Needs | Snapshot | KB |
|---|---:|---:|---|---|---:|
| log-01 | 110 | 12 | nothing |  | 6 |
| log-02 | 74 | 9 | nothing |  | 5 |
| log-03 | 89 | 10 | nothing |  | 5 |
| log-04 | 85 | 10 | nothing |  | 6 |
| log-05 | 54 | 7 | nothing |  | 4 |
| log-06 | 19 | 3 | nothing |  | 3 |
| log-07 | 72 | 9 | nothing |  | 5 |
| log-08 | 99 | 11 | nothing |  | 6 |
| log-09 | 97 | 11 | nothing |  | 5 |
| log-10 | 75 | 9 | nothing |  | 6 |
| log-11 | 24 | 4 | nothing |  | 4 |
| log-12 | 95 | 11 | nothing |  | 5 |
| log-13 | 79 | 9 | nothing |  | 5 |
| log-14 | 79 | 9 | nothing |  | 6 |
| log-15 | 94 | 11 | delays, failures |  | 6 |
| log-16 | 104 | 12 | failures, trainFailures |  | 5 |
| log-17 | 100 | 11 | delays, failures |  | 5 |
| log-18 | 82 | 10 | failures |  | 5 |
| log-19 | 92 | 11 | failures |  | 6 |
| log-20 | 80 | 9 | failures |  | 5 |
| log-21 | 30 | 4 | nothing |  | 4 |
| log-22 | 21 | 4 | nothing |  | 4 |
| log-23 | 18 | 3 | delays, failures |  | 4 |
| log-24 | 96 | 11 | nothing |  | 6 |
| railway-01 | 1267 | 7 | nothing | yes | 17 |
| railway-02 | 1281 | 7 | nothing | yes | 17 |
| railway-03 | 1346 | 7 | nothing |  | 18 |
| railway-04 | 1421 | 7 | nothing | yes | 19 |
| railway-05 | 1049 | 6 | nothing |  | 14 |
| railway-06 | 812 | 5 | nothing |  | 13 |
| railway-07 | 914 | 5 | nothing | yes | 13 |
| railway-08 | 756 | 5 | nothing |  | 11 |
| railway-09 | 2029 | 10 | nothing | yes | 25 |
| railway-10 | 1628 | 8 | nothing |  | 21 |
| railway-11 | 1979 | 9 | nothing | yes | 24 |
| railway-12 | 1619 | 8 | nothing | yes | 21 |
| railway-13 | 2661 | 12 | failures |  | 31 |
| railway-14 | 2368 | 11 | failures | yes | 29 |
| railway-15 | 1807 | 9 | failures | yes | 24 |
| railway-16 | 61 | 2 | nothing | yes | 4 |
| hand-reminders-and-skips | 23 | 4 | nothing |  | 4 |
| hand-clock-and-signaller | 29 | 4 | nothing |  | 3 |
| hand-front-split-and-join | 6 | 2 | nothing |  | 3 |
| hand-rear-split-and-join | 6 | 2 | nothing |  | 3 |
| hand-shuttle-feeder | 5 | 2 | nothing |  | 3 |
| hand-shuttle-repeats | 5 | 2 | nothing |  | 3 |
| hand-follow-on | 6 | 2 | nothing |  | 3 |
| hand-coupling | 13 | 3 | nothing |  | 3 |
| hand-call-on | 5 | 2 | nothing |  | 3 |
| lea-valley-calm | 3506 | 19 | nothing |  | 368 |
| lea-valley-major | 7910 | 41 | delays, failures, trainFailures |  | 912 |
