# Recorded sessions

Sessions of the TypeScript engine at `12c8a46`, which the Rust engine must match. The format is in
[tools/recorder/README.md](../tools/recorder/README.md). Do not edit them by hand; make them again with

```sh
node tools/recorder/cli.ts record   # --web PATH if the checkout is not ../rail-op-sim
node tools/recorder/cli.ts verify traces/*.json.gz
```

`log-*` are random command logs, `railway-*` random play on the hand-built test railways, `hand-*` written by hand,
`test-*` what the web engine's own tests do, chosen to reach what the others do not, and `lea-valley-*` the scripted signaller. **Needs** is what is switched on at some point in the session.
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
| hand-clock-jumps | 19 | 3 | nothing |  | 4 |
| hand-long-log | 7 | 2 | nothing |  | 32 |
| hand-long-log-resumed | 5 | 2 | nothing | yes | 51 |
| hand-join-refusals | 9 | 2 | nothing |  | 3 |
| hand-missed-events | 29 | 4 | nothing |  | 4 |
| hand-split-nowhere | 4 | 2 | nothing |  | 3 |
| hand-upright-crossing | 5 | 2 | nothing |  | 2 |
| hand-delays | 54 | 7 | delays |  | 8 |
| hand-points-and-signal-failures | 47 | 6 | failures |  | 4 |
| hand-speed-restrictions | 45 | 6 | failures |  | 5 |
| hand-train-failures | 68 | 8 | trainFailures |  | 5 |
| test-callingOn-does-not-allow-calling-on-when-no-train-blocks-the-platform-1 | 3 | 2 | nothing |  | 2 |
| test-callingOn-lets-an-earlier-route-the-called-on-train-will-run-over-be-cancelled-1 | 7 | 2 | nothing |  | 3 |
| test-callingOn-still-holds-the-train-when-the-session-is-saved-and-resumed-2 | 3 | 2 | nothing | yes | 3 |
| test-clockJump-is-refused-while-running-and-unless-it-is-a-whole-number-of-minutes-forward-1 | 6 | 2 | nothing |  | 2 |
| test-clockJump-logs-minutes-hours-and-combined-jumps-at-the-pre-jump-time-1 | 3 | 2 | nothing |  | 2 |
| test-control-keeps-both-reminders-and-the-lower-speed-limit-when-trains-join-1 | 1 | 2 | nothing | yes | 2 |
| test-control-refuses-timetable-commands-to-a-train-that-has-finished-its-timetable-1 | 6 | 2 | nothing |  | 2 |
| test-control-refuses-to-join-onto-a-moving-train-1 | 1 | 2 | nothing | yes | 2 |
| test-control-refuses-to-step-a-train-into-the-one-ahead-1 | 3 | 2 | nothing | yes | 2 |
| test-control-withdraws-a-call-on-when-the-signaller-takes-the-train-over-1 | 4 | 2 | nothing |  | 3 |
| test-control-is-refused-when-that-train-has-s-1-1 | 1 | 2 | nothing | yes | 2 |
| test-control-is-refused-with-no-train-ahead-or-while-moving-1 | 1 | 2 | nothing | yes | 2 |
| test-control-turns-round-a-train-that-faces-the-one-joining-it-1 | 4 | 2 | nothing | yes | 2 |
| test-control-keeps-a-route-a-train-ahead-is-still-using-1 | 1 | 2 | nothing | yes | 2 |
| test-control-keeps-the-part-from-the-next-signal-on-and-that-signal-clear-1 | 2 | 2 | nothing | yes | 2 |
| test-control-authorises-passing-a-red-signal-without-recording-a-SPAD-and-updates-wait-after-reversing-onto-a-red-1 | 9 | 2 | nothing | yes | 3 |
| test-control-forgets-the-station-a-train-was-created-at-once-it-is-driven-away-and-handed-back-1 | 8 | 2 | nothing |  | 3 |
| test-control-joins-two-stopped-trains-only-when-both-are-under-signaller-control-1 | 8 | 2 | nothing | yes | 2 |
| test-control-only-restores-timetable-control-at-the-station-where-signaller-control-was-taken-1 | 15 | 3 | nothing |  | 3 |
| test-control-refuses-becomeNewService-when-there-is-no-follow-on-or-it-does-not-call-at-current-stop-1 | 3 | 2 | nothing |  | 3 |
| test-control-arrives-when-it-stands-s-3-1 | 7 | 2 | nothing |  | 3 |
| test-control-reverses-a-stationary-train-under-signaller-control-and-rejects-invalid-reversals-1 | 9 | 2 | nothing | yes | 2 |
| test-control-is-refused-for-one-booked-at-a-later-stop-1 | 3 | 2 | nothing |  | 3 |
| test-control-skips-timetabled-actions-only-while-stopped-in-timetable-mode-and-never-to-a-finish-action-1 | 10 | 2 | nothing |  | 3 |
| test-control-takes-control-of-a-moving-train-without-braking-holds-speed-to-signallerSpeedKmh-stops-moves-forwards-and-restores-timetable-1 | 14 | 3 | nothing |  | 3 |
| test-crossings-let-no-route-be-set-over-them-while-they-rise-by-themselves-1 | 8 | 2 | nothing |  | 2 |
| test-crossings-wreck-a-train-that-runs-onto-them-with-the-barriers-up-1 | 2 | 2 | nothing | yes | 2 |
| test-departures-forgets-the-train-when-only-part-of-its-route-is-cancelled-1 | 636 | 65 | nothing | yes | 14 |
| test-departures-measures-the-last-section-only-as-far-back-as-the-nearest-points-1 | 636 | 65 | nothing | yes | 14 |
| test-departures-runs-the-train-at-least-100-m-on-when-the-last-signal-is-far-back-1 | 1085 | 110 | nothing | yes | 21 |
| test-departures-takes-a-minute-for-each-step-behind-a-train-at-20-km-h-or-less-1 | 1996 | 201 | nothing | yes | 36 |
| test-diagonals-is-offered-only-while-nothing-holds-the-other-diagonal-1 | 5 | 2 | nothing |  | 3 |
| test-diagonals-refuses-a-route-that-would-start-beside-the-corner-1 | 2 | 2 | nothing |  | 2 |
| test-diagonals-refuses-a-route-while-a-train-stands-on-the-other-diagonal-1 | 2 | 2 | nothing | yes | 2 |
| test-diagonals-cancels-a-route-when-a-train-runs-across-it-1 | 5 | 2 | nothing | yes | 3 |
| test-diagonals-does-not-stop-a-train-short-of-a-corner-another-train-holds-so-they-crash-1 | 2 | 2 | nothing | yes | 3 |
| test-diagonals-holds-a-service-whose-start-a-route-crosses-1 | 5 | 2 | nothing |  | 3 |
| test-failures-is-told-one-at-a-time-each-stopping-the-clock-and-the-points-work-again-1 | 6 | 2 | failures | yes | 2 |
| test-manualCrossings-counts-every-cell-of-a-crossing-over-several-tracks-1 | 1 | 2 | nothing | yes | 2 |
| test-manualCrossings-counts-every-cell-of-a-crossing-over-several-tracks-2 | 3 | 2 | nothing |  | 2 |
| test-oldSession-opens-a-session-saved-by-an-older-build-and-plays-it-to-the-end-1 | 9 | 2 | nothing | yes | 4 |
| test-reminders-has-no-departure-to-choose-where-the-action-has-one-time-1 | 3 | 2 | nothing |  | 3 |
| test-reminders-prunes-unfired-reminders-across-shuttle-repeats-while-still-firing-a-reminder-on-the-transition-itself-1 | 306 | 32 | nothing |  | 8 |
| test-reminders-is-refused-for-a-join-and-for-an-action-that-has-happened-1 | 3 | 2 | nothing |  | 2 |
| test-reminders-is-refused-where-the-action-already-has-a-warning-1 | 3 | 2 | nothing |  | 3 |
| test-reminders-keeps-one-reminder-when-set-twice-1 | 4 | 2 | nothing |  | 3 |
| test-routeCancel-name-11-1 | 2 | 2 | nothing |  | 2 |
| test-routeCancel-name-2-1 | 2 | 2 | nothing |  | 2 |
| test-routeCancel-name-6-1 | 2 | 2 | nothing |  | 2 |
| test-routeLock-holds-an-automatic-one-under-the-train-and-cancels-it-the-same-way-1 | 279 | 29 | nothing | yes | 8 |
| test-routeLock-refuses-to-cancel-from-one-signal-to-the-next-1 | 5 | 2 | nothing | yes | 2 |
| test-routeLock-keep-the-route-from-being-locked-while-they-move-1 | 3 | 2 | nothing | yes | 3 |
| test-routeLock-cannot-be-cancelled-until-the-lock-ends-1 | 4 | 2 | nothing | yes | 2 |
| test-routeLock-does-not-hold-any-other-route-1 | 4 | 2 | nothing | yes | 3 |
| test-routeLock-does-not-bring-a-train-on-at-an-exit-over-it-1 | 3 | 2 | nothing | yes | 3 |
| test-routeLock-refuses-a-route-over-track-that-crosses-a-locked-diagonal-1 | 4 | 2 | nothing | yes | 2 |
| test-routes-will-not-throw-a-crossover-while-its-other-end-is-locked-or-occupied-1 | 2 | 2 | nothing |  | 2 |
| test-routes-will-not-cancel-a-route-from-a-flyover-1 | 3 | 2 | nothing |  | 2 |
| test-routes-carries-a-section-on-through-paired-linked-tracks-1 | 1 | 2 | nothing |  | 2 |
| test-routes-leaves-a-section-into-buffers-alone-1 | 1 | 2 | nothing |  | 2 |
| test-routes-refuses-an-automatic-route-into-buffers-1 | 2 | 2 | nothing |  | 2 |
| test-scoring-counts-what-is-passed-over-when-a-train-becomes-its-follow-on-service-early-1 | 3 | 2 | nothing |  | 3 |
| test-screenWarnings-shows-a-split-that-cannot-happen-1 | 2 | 2 | nothing |  | 2 |
| test-screenWarnings-shows-a-train-that-has-no-power-to-depart-1 | 2 | 2 | nothing |  | 2 |
| test-screenWarnings-shows-a-train-waiting-to-join-1 | 2 | 2 | nothing |  | 2 |
| test-serviceIndex-runs-the-first-service-when-an-imported-timetable-repeats-a-ref-1 | 2 | 2 | nothing |  | 2 |
| test-signalFailures-brakes-for-one-that-has-failed-without-a-SPAD-and-shows-as-now-on-an-automatic-route-1 | 2 | 2 | failures | yes | 3 |
| test-signalFailures-may-fail-it-in-passing-and-it-stays-red-until-its-repair-1 | 2 | 2 | nothing | yes | 2 |
| test-signalling-pass-the-aspect-on-along-one-route-through-several-of-them-1 | 1 | 2 | nothing |  | 2 |
| test-speedRestrictions-is-told-on-the-log-on-screen-and-in-a-message-and-is-lifted-later-1 | 12 | 3 | failures |  | 2 |
| test-speedRestrictions-does-nothing-when-the-piece-it-picks-is-already-restricted-1 | 2 | 2 | failures | yes | 2 |
| test-timetable-couples-a-train-the-signaller-drives-up-to-it-and-hands-back-1 | 7 | 2 | nothing |  | 3 |
| test-timetable-arrives-becomes-the-next-service-reverses-and-leaves-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-leaves-no-route-in-the-platform-for-the-next-arrival-to-be-refused-by-1 | 5 | 2 | nothing |  | 3 |
| test-timetable-logs-a-stop-it-ran-past-as-missed-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-reports-leaving-by-an-exit-it-was-not-booked-to-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-drops-a-train-that-has-nowhere-to-stand-and-says-so-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-holds-a-train-whose-next-service-does-not-exist-warning-once-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-keeps-a-train-whole-when-the-service-it-splits-into-does-not-exist-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-hands-a-feeder-over-to-the-shuttle-it-names-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-introduces-one-train-repeats-it-then-terminates-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-dwells-an-approaching-finishJoin-train-behind-its-partner-and-couples-unobstructed-1 | 2 | 2 | nothing |  | 3 |
| test-timetable-holds-a-split-while-another-train-stands-on-the-cells-it-needs-1 | 2 | 2 | nothing |  | 3 |
| test-timetable-holds-a-split-while-points-ahead-lie-against-it-then-splits-once-points-are-thrown-1 | 5 | 2 | nothing |  | 3 |
| test-timetable-merges-signallerMaxSpeed-reminder-and-lengthM-on-couple-1 | 3 | 2 | nothing | yes | 3 |
| test-timetable-resets-extraDwell-when-setting-off-so-the-next-stop-uses-normal-dwell-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-splits-a-train-that-overhangs-a-one-cell-platform-one-cell-each-way-1 | 2 | 2 | nothing |  | 3 |
| test-timetable-uses-the-straddle-and-behind-split-layouts-when-space-ahead-is-limited-1 | 2 | 2 | nothing |  | 3 |
| test-timetable-describes-0-kind-10-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-describes-0-kind-11-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-describes-0-kind-9-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-shows-a-stop-s-booked-times-or-the-one-it-has-1 | 2 | 2 | nothing |  | 2 |
| test-timetable-is-the-whole-reference-when-it-is-longer-1 | 2 | 2 | nothing |  | 2 |
| test-trainFailures-is-refused-to-a-failed-train-with-one-message-and-goes-ahead-after-a-repair-1 | 11 | 3 | nothing | yes | 3 |
| test-trainFailures-leaves-it-failed-with-name-to-be-repaired-1-1 | 3 | 2 | nothing | yes | 2 |
| test-trainFailures-can-be-set-only-before-the-clock-starts-and-only-to-a-whole-number-up-to-9-999-1 | 6 | 2 | trainFailures |  | 2 |
| test-trainRules-holds-a-departure-behind-it-and-says-so-once-1 | 5 | 2 | nothing | yes | 3 |
| test-trainRules-wreck-a-train-too-fast-to-stop-at-them-1 | 2 | 2 | nothing | yes | 2 |
| test-trainRules-keep-a-service-from-starting-on-them-1 | 4 | 2 | nothing |  | 3 |
| test-trainRules-does-not-leave-a-train-without-any-half-off-the-railway-1 | 2 | 2 | nothing | yes | 2 |
| test-trainRules-lets-a-train-without-any-coast-to-a-stand-1 | 5 | 2 | nothing | yes | 3 |
| test-warnings-warns-on-a-stop-s-arrival-and-not-its-departure-1 | 2 | 2 | nothing |  | 2 |
| test-warnings-warns-when-a-train-enters-the-railway-or-is-created-1 | 2 | 2 | nothing |  | 2 |
| lea-valley-calm | 3506 | 19 | nothing |  | 368 |
| lea-valley-major | 7910 | 41 | delays, failures, trainFailures |  | 912 |
