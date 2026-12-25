//! The two commands, run as a user runs them.

// why: the lints let test helpers unwrap only inside a test module.
#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    fn run(arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_rail-cli"))
            .args(arguments)
            .output()
            .unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
    }

    fn file(name: &str, contents: &str) -> String {
        let path = scratch(name);
        std::fs::write(&path, contents).unwrap();
        path.to_str().unwrap().to_owned()
    }

    const RAILWAY: &str = "version: 1\nimageSize: 16\ntracks: []\nnamedLocations: []\nconcourses: []\nparapets: []\ntexts: []\n";

    #[test]
    fn checks_a_railway() {
        let path = file("good.yaml", RAILWAY);
        let output = run(&["check", &path]);
        assert!(output.status.success());
        assert!(
            String::from_utf8(output.stdout)
                .unwrap()
                .contains("0 tracks")
        );
    }

    #[test]
    fn checks_a_timetable_on_a_railway() {
        let railway = file("empty.yaml", RAILWAY);
        let check = |name: &str, services: &str| {
            let contents = format!("version: 1\nstartTime: 05:00\nservices:{services}\n");
            let output = run(&["check", &railway, &file(name, &contents)]);
            let said = String::from_utf8(output.stdout).unwrap();
            let lines: Vec<String> = said.lines().skip(1).map(str::to_owned).collect();
            (output.status.code(), lines)
        };

        let incomplete = "warning: The railway is not complete, so these checks may be judging a half-built map. [railway-incomplete]";

        let (status, said) = check("no-services.yaml", " []");
        assert_eq!(status, Some(0));
        assert!(said[0].ends_with("no-services.yaml: 0 services, 2 issues"));
        assert_eq!(
            said[1..],
            [
                "warning: The timetable has no services. [no-services]",
                incomplete,
            ]
        );

        let service = "\n  - ref: 1A01\n    actions:\n      - kind: startNew\n        time: 06:00\n        rear: {gx: 0, gy: 0}\n        front: {gx: 1, gy: 0}\n      - kind: finishRemainHere";
        let (status, said) = check("bad-service.yaml", service);
        assert_eq!(status, Some(1));
        assert_eq!(
            said[1..],
            [
                "error: \"1A01\": \"1A01\" puts a new train on the railway, so it needs a train type. [missing-train]",
                incomplete,
                "error: \"1A01\" action 1: There is no track at (0, 0) to start a train on. [start-not-track]",
            ]
        );
    }

    #[test]
    fn converts_a_railway() {
        let input = file("in.yaml", RAILWAY);
        let out = scratch("out.yaml");
        let output = run(&["convert", &input, out.to_str().unwrap()]);
        assert!(output.status.success());
        assert_eq!(std::fs::read_to_string(out).unwrap(), RAILWAY);
    }

    #[test]
    fn a_bad_file_gets_one_helpful_line() {
        for (name, contents, expected) in [
            ("old.yaml", "version: 9\n", "Unsupported map version: 9"),
            ("broken.yaml", "version: [\n", "not valid YAML"),
            (
                "field.yaml",
                &RAILWAY.replace("imageSize: 16", "imageSize: big"),
                "imageSize: ",
            ),
        ] {
            let path = file(name, contents);
            let output = run(&["check", &path]);
            assert_eq!(output.status.code(), Some(1), "{name}");
            let said = String::from_utf8(output.stderr).unwrap();
            assert_eq!(said.lines().count(), 1, "{said}");
            assert!(said.contains(expected) && said.contains(name), "{said}");
        }
    }

    #[test]
    fn a_missing_file_or_command_fails() {
        assert_eq!(run(&["check", "no-such-file"]).status.code(), Some(1));
        assert_eq!(run(&[]).status.code(), Some(2));
    }
}
