//! No state a session passes through may be refused when it is resumed.

// why: clippy lets a test unwrap and index only inside a test or a `cfg(test)` module.
#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::thread;

    use rail_cli::trace::{Input, Trace};
    use rail_sim::engine::{Engine, EngineOptions};
    use rail_sim::graph::build_graph;
    use rail_sim::snapshot::{check_snapshot_fits, parse_engine_snapshot};

    fn traces() -> Vec<String> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../traces");
        let files: Vec<String> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|kind| kind == "gz"))
            .map(|path| path.to_str().unwrap().to_owned())
            .collect();
        assert!(files.len() > 100);
        files
    }

    /// The checkpoints as recorded, and then every step as the engine plays it.
    fn check(path: &str) {
        let trace = Trace::read(path).unwrap();
        let map = trace.railway().unwrap();
        let graph = build_graph(&map);
        for checkpoint in &trace.checkpoints {
            let snapshot = parse_engine_snapshot(&checkpoint.snapshot).unwrap();
            assert_eq!(
                check_snapshot_fits(&graph, &snapshot),
                Ok(()),
                "{path}, checkpoint after step {}",
                checkpoint.after
            );
        }
        let mut engine = Engine::new(EngineOptions {
            map: &map,
            timetable: trace.timetable().unwrap(),
            snapshot: trace.options.snapshot.clone(),
            seed: trace.options.seed,
            chances: trace.options.chances,
        })
        .unwrap();
        for (at, step) in trace.steps.iter().enumerate() {
            match &step.input {
                Input::Handle { command, .. } => {
                    engine.handle(command.clone());
                }
                Input::Advance(seconds) => engine.advance(*seconds),
            }
            assert_eq!(
                check_snapshot_fits(&graph, &engine.snapshot()),
                Ok(()),
                "{path}, step {}",
                at + 1
            );
        }
    }

    #[test]
    fn every_recorded_session_can_be_resumed_wherever_it_is() {
        let files = traces();
        let cores = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            let workers: Vec<_> = (0..cores)
                .map(|first| {
                    let files = &files;
                    scope.spawn(move || {
                        files
                            .iter()
                            .skip(first)
                            .step_by(cores)
                            .for_each(|f| check(f));
                    })
                })
                .collect();
            for worker in workers {
                assert!(worker.join().is_ok());
            }
        });
    }
}
