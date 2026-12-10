//! Run configurations (like GoLand's "Go Build" and "Go Test") and the test
//! runner model fed by `go test -json`.

use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `go run <package>`.
    Package,
    /// `go test -run <pattern> <package>`.
    Test { pattern: String },
    /// `go test -bench <pattern> <package>`.
    Benchmark { pattern: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RunConfig {
    pub name: String,
    pub kind: Kind,
    /// `.` or `./dir`.
    pub package: String,
    /// Program arguments, split on whitespace.
    pub args: String,
    /// `KEY=value` pairs separated by spaces.
    pub env: String,
}

impl RunConfig {
    pub fn app(package: &str) -> Self {
        let name = if package == "." { "go build .".to_owned() } else { format!("go build {package}") };
        Self { name, kind: Kind::Package, package: package.to_owned(), args: String::new(), env: String::new() }
    }

    pub fn tests(package: &str) -> Self {
        Self {
            name: format!("go test {package}"),
            kind: Kind::Test { pattern: String::new() },
            package: package.to_owned(),
            args: String::new(),
            env: String::new(),
        }
    }

    /// The configuration a gutter ▶ creates for `func_name` in `package`.
    pub fn for_function(package: &str, func_name: &str) -> Self {
        let pattern = format!("^{func_name}$");
        let kind = if func_name == "main" {
            return Self::app(package);
        } else if func_name.starts_with("Benchmark") {
            Kind::Benchmark { pattern }
        } else {
            Kind::Test { pattern }
        };
        Self { name: func_name.to_owned(), kind, package: package.to_owned(), args: String::new(), env: String::new() }
    }

    pub fn is_test(&self) -> bool {
        !matches!(self.kind, Kind::Package)
    }

    /// Arguments for `go`.
    pub fn go_args(&self) -> Vec<String> {
        let mut args: Vec<String> = match &self.kind {
            Kind::Package => vec!["run".into(), self.package.clone()],
            Kind::Test { pattern } => {
                let mut a = vec!["test".into(), "-json".into(), "-v".into()];
                if !pattern.is_empty() {
                    a.extend(["-run".into(), pattern.clone()]);
                }
                a.push(self.package.clone());
                a
            }
            Kind::Benchmark { pattern } => {
                vec!["test".into(), "-json".into(), "-run".into(), "^$".into(), "-bench".into(), pattern.clone(), self.package.clone()]
            }
        };
        let extra: Vec<String> = self.args.split_whitespace().map(str::to_owned).collect();
        if !extra.is_empty() {
            if self.is_test() {
                args.push("-args".into());
            }
            args.extend(extra);
        }
        args
    }

    /// Delve launch arguments: (mode, program arguments).
    pub fn debug_args(&self) -> (&'static str, Vec<String>) {
        let mut args: Vec<String> = match &self.kind {
            Kind::Package => Vec::new(),
            Kind::Test { pattern } if pattern.is_empty() => vec!["-test.v".into()],
            Kind::Test { pattern } => vec!["-test.v".into(), "-test.run".into(), pattern.clone()],
            Kind::Benchmark { pattern } => vec!["-test.run".into(), "^$".into(), "-test.bench".into(), pattern.clone()],
        };
        args.extend(self.args.split_whitespace().map(str::to_owned));
        (if self.is_test() { "test" } else { "debug" }, args)
    }

    pub fn env_pairs(&self) -> Vec<(String, String)> {
        self.env.split_whitespace().filter_map(|kv| kv.split_once('=').map(|(k, v)| (k.to_owned(), v.to_owned()))).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TestStatus {
    Running,
    Passed,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TestNode {
    pub package: String,
    /// Full name; subtests contain `/`.
    pub name: String,
    pub status: TestStatus,
    pub elapsed: Option<f64>,
    pub output: Vec<String>,
}

/// Results of one `go test -json` run.
#[derive(Default, Debug)]
pub struct TestRun {
    pub tests: Vec<TestNode>,
    /// Package results (`None` = still running).
    pub packages: Vec<(String, Option<TestStatus>)>,
}

impl TestRun {
    /// Consumes one line of `go test -json` output; returns console text to show.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            return Some(line.to_owned());
        };
        let action = event["Action"].as_str().unwrap_or_default();
        let package = event["Package"].as_str().unwrap_or_default().to_owned();
        let output = event["Output"].as_str().map(|s| s.trim_end_matches('\n').to_owned());
        let Some(test) = event["Test"].as_str() else {
            match action {
                "start" if !self.packages.iter().any(|p| p.0 == package) => self.packages.push((package, None)),
                "pass" | "fail" | "skip" => {
                    let status = status_of(action);
                    match self.packages.iter_mut().find(|p| p.0 == package) {
                        Some(p) => p.1 = Some(status),
                        None => self.packages.push((package, Some(status))),
                    }
                }
                _ => {}
            }
            return output;
        };
        let index = match self.tests.iter().position(|t| t.package == package && t.name == test) {
            Some(i) => i,
            None => {
                self.tests.push(TestNode { package, name: test.to_owned(), status: TestStatus::Running, elapsed: None, output: Vec::new() });
                self.tests.len() - 1
            }
        };
        let node = &mut self.tests[index];
        match action {
            "pass" | "fail" | "skip" => {
                node.status = status_of(action);
                node.elapsed = event["Elapsed"].as_f64();
            }
            "output" => {
                if let Some(o) = &output {
                    node.output.push(o.clone());
                }
            }
            _ => {}
        }
        output
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        let count = |s: TestStatus| self.tests.iter().filter(|t| t.status == s).count();
        (count(TestStatus::Passed), count(TestStatus::Failed), count(TestStatus::Skipped))
    }

    pub fn failed_pattern(&self) -> Option<String> {
        let failed: Vec<&str> = self.tests.iter().filter(|t| t.status == TestStatus::Failed && !t.name.contains('/')).map(|t| t.name.as_str()).collect();
        (!failed.is_empty()).then(|| format!("^({})$", failed.join("|")))
    }
}

fn status_of(action: &str) -> TestStatus {
    match action {
        "pass" => TestStatus::Passed,
        "fail" => TestStatus::Failed,
        _ => TestStatus::Skipped,
    }
}

/// Where to run `config` from: a project holding several Go modules (a folder of
/// services) runs a package inside the module that contains it, with the package
/// made relative to that module. Otherwise the project folder, unchanged.
pub fn in_module(root: &Path, config: &RunConfig) -> (PathBuf, RunConfig) {
    let package = root.join(config.package.trim_start_matches("./"));
    let module = package.ancestors().take_while(|d| *d != root).find(|d| d.join("go.mod").is_file());
    let Some(module) = module else {
        return (root.to_owned(), config.clone());
    };
    let rel = package.strip_prefix(module).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let package = if rel.is_empty() || rel == "." { ".".to_owned() } else { format!("./{rel}") };
    (module.to_owned(), RunConfig { package, ..config.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_go_arguments() {
        assert_eq!(RunConfig::app(".").go_args(), ["run", "."]);
        let mut t = RunConfig::for_function("./pkg", "TestAdd");
        t.args = "-x 1".into();
        assert_eq!(t.go_args(), ["test", "-json", "-v", "-run", "^TestAdd$", "./pkg", "-args", "-x", "1"]);
        assert_eq!(t.debug_args(), ("test", vec!["-test.v".into(), "-test.run".into(), "^TestAdd$".into(), "-x".into(), "1".into()]));
        assert_eq!(RunConfig::for_function(".", "main").kind, Kind::Package);
        let mut e = RunConfig::app(".");
        e.env = "A=1 B=x=y".into();
        assert_eq!(e.env_pairs(), [("A".into(), "1".into()), ("B".into(), "x=y".into())]);
    }

    #[test]
    fn parses_go_test_json() {
        let mut run = TestRun::default();
        let lines = [
            r#"{"Action":"start","Package":"p"}"#,
            r#"{"Action":"run","Package":"p","Test":"TestA"}"#,
            r#"{"Action":"output","Package":"p","Test":"TestA","Output":"=== RUN   TestA\n"}"#,
            r#"{"Action":"pass","Package":"p","Test":"TestA","Elapsed":0.01}"#,
            r#"{"Action":"run","Package":"p","Test":"TestB"}"#,
            r#"{"Action":"output","Package":"p","Test":"TestB","Output":"    b_test.go:9: boom\n"}"#,
            r#"{"Action":"fail","Package":"p","Test":"TestB","Elapsed":0}"#,
            r#"{"Action":"fail","Package":"p","Elapsed":0.2}"#,
            "# build noise",
        ];
        let console: Vec<String> = lines.iter().filter_map(|l| run.handle_line(l)).collect();
        assert_eq!(run.counts(), (1, 1, 0));
        assert_eq!(run.tests[1].output, ["    b_test.go:9: boom"]);
        assert_eq!(run.packages, [("p".to_owned(), Some(TestStatus::Failed))]);
        assert_eq!(run.failed_pattern().as_deref(), Some("^(TestB)$"));
        assert_eq!(console, ["=== RUN   TestA", "    b_test.go:9: boom", "# build noise"]);
    }

    #[test]
    fn runs_packages_inside_their_module() {
        let root = std::env::temp_dir().join(format!("sleepgo-modules-{}", std::process::id()));
        std::fs::create_dir_all(root.join("svc/cmd/api")).unwrap();
        std::fs::write(root.join("svc/go.mod"), "module svc\n").unwrap();
        let (dir, config) = in_module(&root, &RunConfig::app("./svc/cmd/api"));
        assert_eq!((dir, config.package.as_str()), (root.join("svc"), "./cmd/api"));
        let (dir, config) = in_module(&root, &RunConfig::app("./svc"));
        assert_eq!((dir, config.package.as_str()), (root.join("svc"), "."));
        let (dir, config) = in_module(&root, &RunConfig::app("."));
        assert_eq!((dir, config.package.as_str()), (root.clone(), "."));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
