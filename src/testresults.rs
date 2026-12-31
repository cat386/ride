//! Результаты стандартного тестового раннера Cargo.

use crate::i18n::tr;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::time::Instant;

use crate::cargo_metadata::Workspace;
use crate::{json::Json, model};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Suite {
    package: String,
    dir: PathBuf,
    target: String,
    kind: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Passed,
    Failed,
    Ignored,
}

type Location = (String, usize, usize);
/// Текст строки результатов и место в исходнике, если оно известно.
pub type TestResultRow = (String, Option<Location>);

#[derive(Default)]
pub(crate) struct Report {
    pub rows: Vec<TestResultRow>,
    pub groups: Vec<crate::toolwins::result_groups::Group>,
    pub failures: BTreeSet<usize>,
}

#[derive(Clone)]
struct Case {
    status: Status,
    location: Option<Location>,
}

pub(crate) struct Retry {
    pub args: Vec<String>,
    suite: Suite,
    pub name: String,
}

#[derive(Default)]
pub(crate) struct TestRun {
    packages: HashMap<String, (String, PathBuf)>,
    artifacts: HashMap<PathBuf, Suite>,
    libraries: Vec<Suite>,
    suites: BTreeMap<Suite, BTreeMap<String, Case>>,
    current: Option<Suite>,
    failure: Option<String>,
    reading_status: bool,
    pub dir: PathBuf,
    workspace_root: PathBuf,
    pub cargo: String,
    pub options: Vec<String>,
    pub remaining: VecDeque<Retry>,
    pub active_retry: Option<Retry>,
    pub retry_matched: bool,
    pub failed_job: bool,
    pub finished: bool,
    pub started: Option<Instant>,
    pub stopped: bool,
}

impl TestRun {
    pub fn new(workspace: &Workspace, dir: PathBuf, cargo: String, options: Vec<String>) -> Self {
        let packages = workspace.packages.iter().filter_map(|p| Some((p.id.clone(), (p.name.clone(), p.manifest.parent()?.to_path_buf())))).collect();
        Self {
            packages,
            dir,
            workspace_root: workspace.root.clone(),
            cargo,
            options: retry_options(options),
            started: Some(Instant::now()),
            ..Self::default()
        }
    }

    pub fn restart(&self) -> Self {
        Self {
            packages: self.packages.clone(),
            dir: self.dir.clone(),
            workspace_root: self.workspace_root.clone(),
            cargo: self.cargo.clone(),
            options: self.options.clone(),
            remaining: self.failed_commands(),
            suites: self.suites.clone(),
            started: Some(Instant::now()),
            ..Self::default()
        }
    }

    /// Обрабатывает JSON Cargo и текст libtest, сохраняя исходный порядок потоков.
    pub fn consume(&mut self, line: String) -> Option<String> {
        if line.starts_with('{') {
            if let Ok(value) = crate::json::parse(&line) {
                match value.str("reason").as_str() {
                    "compiler-artifact" => {
                        self.artifact(&value);
                        return None;
                    }
                    "compiler-message" => return value.get("message").map(|m| m.str("rendered")),
                    "build-script-executed" | "build-finished" => return None,
                    _ => {}
                }
            }
        }
        let text = line.trim();
        if let Some(running) = text.strip_prefix("Running ") {
            let executable = running.rsplit_once(" (").and_then(|(_, path)| path.strip_suffix(')')).map(|path| path.trim_matches('`'));
            self.current = executable.and_then(|path| self.artifacts.get(&self.path(path))).cloned();
            self.failure = None;
            self.reading_status = true;
        } else if let Some(name) = text.strip_prefix("Doc-tests ") {
            let mut matching = self.libraries.iter().filter(|s| s.target == name);
            self.current = matching.next().filter(|_| matching.next().is_none()).cloned();
            self.failure = None;
            self.reading_status = true;
        } else if let Some(suite) = &self.current {
            if text == "failures:" || text == "successes:" || text.starts_with("test result:") {
                self.reading_status = false;
            }
            if self.reading_status {
                if let Some((name, status)) = test_status(text) {
                    if self.active_retry.as_ref().is_some_and(|retry| retry.suite == *suite && retry.name == name) {
                        self.retry_matched = true;
                    }
                    self.suites.entry(suite.clone()).or_default().insert(name.into(), Case { status, location: None });
                }
            }
            if let Some(header) = text.strip_prefix("---- ") {
                self.failure = header.strip_suffix(" stdout ----").or_else(|| header.strip_suffix(" stderr ----")).map(str::to_owned);
            }
            if let Some((file, row, column)) = panic_location(text) {
                let name = text.strip_prefix("thread '").and_then(|s| s.split_once('\'')).map(|(name, _)| name);
                let name = self.failure.as_deref().or(name);
                if let Some(case) = name.and_then(|name| self.suites.get_mut(suite)?.get_mut(name)).filter(|case| case.status == Status::Failed) {
                    if case.location.is_none() {
                        let root_path = self.workspace_root.join(file);
                        let path = if root_path.is_file() { root_path } else { suite.dir.join(file) };
                        if path.is_file() {
                            case.location = Some((path.to_string_lossy().into_owned(), row, column));
                        }
                    }
                }
            }
        }
        Some(line)
    }

    fn path(&self, path: &str) -> PathBuf {
        model::normalize(&self.dir.join(model::cargo_path(path)))
    }

    fn artifact(&mut self, value: &Json) {
        let Some((package, dir)) = self.packages.get(&value.str("package_id")) else { return };
        let Some(target) = value.get("target") else { return };
        let Some(kind) = target.strings("kind").into_iter().next() else { return };
        let kind = match kind.as_str() {
            "bin" | "example" | "test" | "bench" => kind,
            "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro" => "lib".into(),
            _ => return,
        };
        let suite = Suite { package: package.clone(), dir: dir.clone(), target: target.str("name"), kind };
        if target.bool("doctest", false) && suite.kind == "lib" {
            let doc = Suite { kind: "doc".into(), ..suite.clone() };
            if !self.libraries.contains(&doc) {
                self.libraries.push(doc);
            }
        }
        if value.get("profile").is_some_and(|p| p.bool("test", false)) {
            if let Some(path) = value.get("executable").and_then(Json::as_str) {
                self.artifacts.insert(self.path(path), suite);
            }
        }
    }

    pub fn report(&self) -> Report {
        let summary = if self.stopped {
            tr("Прогон остановлен", "Run stopped")
        } else if !self.finished {
            tr("Тесты выполняются…", "Running tests…")
        } else if self.suites.is_empty() {
            if self.failed_job {
                tr("Сбой запуска тестов · Ctrl+Alt+2 — сообщения", "Couldn't launch tests · Ctrl+Alt+2 — messages")
            } else {
                tr("Тесты не найдены", "No tests found")
            }
        } else {
            tr("Прогон завершён", "Run finished")
        };
        use crate::toolwins::result_groups::Group;
        let mut report = Report::default();
        let total: usize = self.suites.values().map(BTreeMap::len).sum();
        let failed = self.suites.values().flatten().filter(|(_, case)| case.status == Status::Failed).count();
        let ignored = self.suites.values().flatten().filter(|(_, case)| case.status == Status::Ignored).count();
        let summary =
            if total > 0 { crate::ui_format!("{summary} · всего {total}, упало {failed}, пропущено {ignored}", "{summary} · {total} total, {failed} failed, {ignored} ignored") } else { summary.into() };
        let rows = &mut report.rows;
        rows.push((summary, None));
        if self.suites.iter().any(|(suite, tests)| suite.kind == "doc" && tests.values().any(|case| case.status == Status::Failed)) {
            rows.push((tr("Упавшие доктесты можно повторить через cargo test --doc.", "Use cargo test --doc to rerun failed doctests.").into(), None));
        }
        let mut package: Option<(&str, usize)> = None;
        for (suite, tests) in &self.suites {
            if package.is_none_or(|(name, _)| name != suite.package) {
                package = Some((&suite.package, report.groups.len()));
                report.groups.push(Group { row: rows.len(), end: 0, total: 0, failed: Some(0) });
                rows.push((suite.package.clone(), None));
            }
            let failed = tests.values().filter(|case| case.status == Status::Failed).count();
            let target = report.groups.len();
            report.groups.push(Group { row: rows.len(), end: 0, total: tests.len(), failed: Some(failed) });
            rows.push((format!("  {} · {}", suite.kind, suite.target), None));
            for (name, case) in tests {
                let status = match case.status {
                    Status::Passed => tr("прошёл", "passed"),
                    Status::Failed => tr("упал", "failed"),
                    Status::Ignored => tr("пропущен", "ignored"),
                };
                let location = case.location.clone().or_else(|| {
                    if suite.kind != "doc" || case.status != Status::Failed {
                        return None;
                    }
                    let (file, _) = name.split_once(" - ")?;
                    let (_, row) = name.rsplit_once(" (line ")?;
                    let row = row.strip_suffix(')')?.parse().ok()?;
                    let root_path = self.workspace_root.join(file);
                    let path = if root_path.is_file() { root_path } else { suite.dir.join(file) };
                    path.is_file().then(|| (path.to_string_lossy().into_owned(), row, 1))
                });
                if case.status == Status::Failed {
                    report.failures.insert(rows.len());
                }
                rows.push((format!("    [{status}] {name}"), location));
            }
            report.groups[target].end = rows.len();
            if let Some((_, index)) = package {
                let group = &mut report.groups[index];
                group.end = rows.len();
                group.total += tests.len();
                *group.failed.as_mut().unwrap() += failed;
            }
        }
        report
    }

    pub fn can_retry(&self) -> bool {
        self.finished && self.suites.iter().any(|(suite, tests)| suite.kind != "doc" && tests.values().any(|case| case.status == Status::Failed))
    }

    fn options_for(&self, package: &str) -> Vec<String> {
        let mut result = Vec::new();
        let mut options = self.options.iter();
        while let Some(arg) = options.next() {
            let features = match arg.as_str() {
                "--features" | "-F" => options.next().map(String::as_str),
                arg => arg.strip_prefix("--features=").or_else(|| arg.strip_prefix("-F")),
            };
            let Some(features) = features else {
                result.push(arg.clone());
                continue;
            };
            // Cargo принимает префиксы участников workspace при общем прогоне.
            // При повторе -p выбирает один пакет, поэтому чужие флаги убираются.
            let selected: Vec<_> = features
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|f| !f.is_empty())
                .filter(|f| f.split_once('/').is_none_or(|(prefix, _)| prefix == package || !self.packages.values().any(|(name, _)| name == prefix)))
                .collect();
            if !selected.is_empty() {
                result.extend(["--features".into(), selected.join(",")]);
            }
        }
        result
    }

    fn failed_commands(&self) -> VecDeque<Retry> {
        let mut commands = VecDeque::new();
        // Повтор запускается для точного полного имени теста: регрессия должна
        // проверяться изолированно и не запускать соседние тесты того же suite.
        for (suite, tests) in self.suites.iter().filter(|(suite, _)| suite.kind != "doc") {
            for (name, case) in tests {
                if case.status != Status::Failed {
                    continue;
                }
                let mut args = vec![
                    "test".into(),
                    "--message-format=json-diagnostic-short".into(),
                    "-p".into(),
                    suite.package.clone(),
                    format!("--{}", suite.kind),
                ];
                if suite.kind != "lib" {
                    args.push(suite.target.clone());
                }
                args.extend(self.options_for(&suite.package));
                args.extend([name.clone(), "--".into(), "--exact".into()]);
                commands.push_back(Retry { args, suite: suite.clone(), name: name.clone() });
            }
        }
        commands
    }
}

fn test_status(line: &str) -> Option<(&str, Status)> {
    let (name, status) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
    let status = match status {
        "ok" => Status::Passed,
        "FAILED" => Status::Failed,
        "ignored" => Status::Ignored,
        text if text.starts_with("ignored, ") => Status::Ignored,
        _ => return None,
    };
    Some((name.strip_suffix(" - should panic").unwrap_or(name), status))
}

fn panic_location(line: &str) -> Option<(&str, usize, usize)> {
    let (_, location) = line.split_once("panicked at ")?;
    let mut parts = location.trim_end_matches(':').rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let row = parts.next()?.parse().ok()?;
    let file = parts.next()?.rsplit(", ").next()?;
    (!file.is_empty()).then_some((file, row, column))
}

/// Для точного повтора прежние профиль, платформа и features остаются,
/// а область запуска задаётся найденным пакетом и целью.
fn retry_options(options: Vec<String>) -> Vec<String> {
    let mut result = Vec::new();
    let mut options = options.into_iter();
    while let Some(arg) = options.next() {
        let (flag, value) = arg.split_once('=').map_or((arg.as_str(), None), |(f, v)| (f, Some(v)));
        match flag {
            "-p" | "--package" | "--exclude" | "--bin" | "--example" | "--test" | "--bench" | "--message-format" => {
                if value.is_none() {
                    options.next();
                }
            }
            "--workspace" | "--all" | "--all-targets" | "--lib" | "--doc" | "--bins" | "--examples" | "--tests" | "--benches" | "--no-run"
            | "--no-fail-fast" => {}
            _ if arg.starts_with("-p") && !arg.starts_with("--") => {}
            _ => result.push(arg),
        }
    }
    result
}
