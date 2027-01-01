//! Запуск cargo и опрос фоновой задачи.

use crate::i18n::tr;
use crate::toolwins::{BuildProgress, BuildWindow};
use super::imports::*;
use std::time::{Duration, Instant};

const OUTPUT_TIME_SLICE: Duration = Duration::from_millis(3);
const OUTPUT_LINES_PER_TURN: usize = 8192;
const OUTPUT_POLL_INTERVAL: Duration = Duration::from_millis(2);

pub(in crate::ide) struct Launch {
    args: Vec<String>,
    program_args: Vec<String>,
    executable: Option<PathBuf>,
    debug_target: Option<(String, String, String)>,
}

fn append_build_line(
    line: String,
    diagnostics: &mut Vec<crate::toolwins::MsgEntry>,
    entries: &mut Vec<crate::toolwins::MsgEntry>,
    shown: &mut Vec<String>,
) {
    let entry = parse_owned_cargo_line(line);
    if entry.loc.is_some() && matches!(entry.kind, MsgKind::Error | MsgKind::Warning) {
        diagnostics.push(entry.clone());
    }
    shown.push(entry.display_text());
    entries.push(entry);
}

fn build_output(
    line: String,
    launch: Option<&mut Launch>,
    progress: Option<&mut BuildProgress>,
    job: Option<&Job>,
) -> Option<String> {
    let mut progress = progress;
    if progress.as_mut().is_some_and(|p| p.observe(&line)) {
        return None;
    }
    let Ok(value) = crate::json::parse(&line) else {
        // Cargo itself reports failures such as a failed build script on stderr.
        // rustc diagnostics arrive as JSON; the human "could not compile"
        // summary is redundant and may arrive before stdout is drained.
        if let (Some(progress), Some(job)) = (progress, job) {
            let text = line.trim_start();
            if text.starts_with("error:") && !text.starts_with("error: could not compile ") {
                if progress.diagnostic("error", job.stopped()) {
                    job.kill();
                }
            } else if text.starts_with("warning:") && !text.contains(" generated ") {
                progress.diagnostic("warning", job.stopped());
            }
        }
        return Some(line);
    };
    match value.str("reason").as_str() {
        "compiler-artifact" => {
            if let Some(launch) = launch {
                if let (Some((package, kind, name)), Some(target), Some(path)) =
                    (&launch.debug_target, value.get("target"), value.get("executable").and_then(crate::json::Json::as_str))
                {
                    if value.str("package_id") == *package && target.str("name") == *name && target.strings("kind").contains(kind) {
                        launch.executable = Some(PathBuf::from(path));
                    }
                }
            }
            None
        }
        "compiler-message" => value.get("message").map(|msg| {
            if let (Some(progress), Some(job)) = (progress, job) {
                if progress.diagnostic(&msg.str("level"), job.stopped()) {
                    job.kill();
                }
            }
            msg.str("rendered")
        }),
        "build-script-executed" | "build-finished" => None,
        _ => Some(line),
    }
}

impl Ide {
    pub(in crate::ide) fn show_build_window(&mut self, app: &mut Program) {
        let desktop = app.desktop().group.vs.extent();
        let id = self.build_window.filter(|id| app.find::<BuildWindow>(*id).is_some()).unwrap_or_else(|| {
            let id = dialogs::insert(app, BuildWindow::new(BuildWindow::centered_bounds(desktop)));
            self.build_window = Some(id);
            id
        });
        if let Some(window) = app.find_mut::<BuildWindow>(id) {
            window.center(desktop);
        }
        self.refresh_build_window(app);
        app.focus(id);
        app.request_redraw();
    }

    pub(in crate::ide) fn refresh_build_window(&self, app: &mut Program) {
        if let Some(window) = self.build_window.and_then(|id| app.find_mut::<BuildWindow>(id)) {
            if window.update(self.build_progress.as_ref(), self.cfg.language) {
                app.request_redraw();
            }
        }
    }

    /// Запустить cargo с аргументами.
    pub fn cargo(&mut self, app: &mut Program, args: &[&str], what: &str, after: After) {
        let Some(dir) = self.base_dir() else { return };
        if self.job.is_some() {
            return Self::info_box(app, tr("\x03Сборка уже идёт.\n\x03Сборка → Остановить — прервать её.", "\x03A build is already running.\n\x03Choose Build → Stop to interrupt it."));
        }
        if self.cfg.autosave {
            let errs = self.save_all(app);
            if !errs.is_empty() {
                return Self::error(app, &errs.join("\n"));
            }
        }
        let mut opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
        let mut selection = Vec::new();
        let mut debug_target = None;
        if after != After::Nothing || args.first() == Some(&"run") {
            let legacy = model::split_args(&opts.extra);
            let legacy_target = legacy.iter().enumerate().find_map(|(index, arg)| {
                let (flag, name) = arg.split_once('=').or_else(|| Some((arg.as_str(), legacy.get(index + 1)?.as_str())))?;
                match flag {
                    "--bin" => Some(format!("bin:{name}")),
                    "--example" => Some(format!("example:{name}")),
                    _ => None,
                }
            });
            let selector = if opts.cargo_target.trim().is_empty() { legacy_target.as_deref().unwrap_or("") } else { opts.cargo_target.trim() };
            if legacy_target.as_deref().is_some_and(|legacy| legacy != selector) {
                return Self::error(app, tr("Цель Cargo и цель в дополнительных аргументах различаются.", "The Cargo target differs from the target in the extra arguments."));
            }
            let file = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)).map(|w| w.path());
            let Some(workspace) = self.require_metadata(app) else { return };
            let member_manifest =
                (model::cargo_path(&dir.to_string_lossy()) != model::cargo_path(&workspace.root.to_string_lossy())).then(|| dir.join("Cargo.toml"));
            let Some((package, target)) = workspace.runnable(opts.package.trim(), selector, file.as_deref().or(member_manifest.as_deref())) else {
                return Self::error(app, tr("В выбранном пакете нет подходящей программы Cargo.", "No matching Cargo program in the selected package."));
            };
            opts.package.clone_from(&package.name);
            // В старых настройках цель может быть задана в дополнительных аргументах.
            if legacy_target.as_deref() != Some(&target.selector()) {
                selection = target.args();
            }
            if after == After::Debug {
                debug_target = Some((package.id.clone(), target.kind.clone(), target.name.clone()));
            }
        } else if matches!(args.first(), Some(&("build" | "check" | "clippy" | "test")))
            && !opts.cargo_target.trim().is_empty()
            && !args.contains(&"-p")
        {
            let Some(workspace) = self.require_metadata(app) else { return };
            let mut candidates = workspace
                .packages
                .iter()
                .filter(|p| opts.package.trim().is_empty() || p.name == opts.package.trim())
                .flat_map(|p| p.targets.iter().map(move |t| (p, t)))
                .filter(|(_, t)| t.selector() == opts.cargo_target.trim());
            let Some((package, target)) = candidates.next().filter(|_| candidates.next().is_none()) else {
                return Self::error(app, tr("Укажите пакет и существующую цель Cargo в параметрах сборки.", "Select a package and an existing Cargo target in Build Options."));
            };
            opts.package.clone_from(&package.name);
            selection = target.args();
        }
        let mut all: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut extra = match args.first() {
            Some(&"clean") => opts.profile_args(),
            // Правка Cargo.toml: из параметров сборки годится только пакет.
            Some(&("add" | "remove" | "update")) if !opts.package.trim().is_empty() => vec!["-p".to_string(), opts.package.trim().to_string()],
            Some(&("add" | "remove" | "update")) => Vec::new(),
            Some(_) => opts.cargo_args(),
            None => Vec::new(),
        };
        if args.contains(&"-p") && !opts.package.trim().is_empty() {
            if let Some(index) = extra.iter().position(|arg| arg == "-p") {
                extra.drain(index..index + 2);
            }
        }
        extra.extend(selection);
        let tests = if args.first() == Some(&"test") {
            let cargo = self.cfg.cargo.clone();
            let Some(workspace) = self.require_metadata(app) else { return };
            Some(crate::testresults::TestRun::new(workspace, dir.clone(), cargo, extra.clone()))
        } else {
            None
        };
        let launch = (after != After::Nothing).then(|| {
            let program_args = opts.program_args();
            let mut args = extra.clone();
            if !program_args.is_empty() {
                args.push("--".into());
                args.extend(program_args.iter().cloned());
            }
            Launch { args, program_args, executable: None, debug_target }
        });
        let track_build = matches!(args.first(), Some(&("build" | "check" | "clippy")));
        if track_build || tests.is_some() {
            all.retain(|arg| arg != "--message-format=short");
            extra.push("--message-format=json-diagnostic-short".into());
            if tests.is_some() && !extra.iter().any(|arg| arg == "--no-fail-fast") {
                extra.push("--no-fail-fast".into());
            }
        }
        // Параметры cargo — до «--»: после него аргументы программы тестов.
        let at = all.iter().position(|a| a == "--").unwrap_or(all.len());
        all.splice(at..at, extra);
        let args: Vec<&str> = all.iter().map(|s| s.as_str()).collect();
        self.msgs(app).clear();
        self.build_diags.clear();
        self.problems_dirty = true;
        self.say(app, &format!("— {} ({}): {} {}", what, opts.profile_title(), self.cfg.cargo, args.join(" ")));
        let job = if tests.is_some() {
            Job::start_test(&dir, &self.cfg.cargo, &args)
        } else if track_build {
            Job::start_build(&dir, &self.cfg.cargo, &args, what, after)
        } else {
            Job::start(&dir, &self.cfg.cargo, &args, what, after)
        };
        match job {
            Ok(j) => {
                let started = j.started;
                self.job = Some(j);
                self.launch = launch;
                if track_build {
                    self.build_progress = Some(BuildProgress::new(started));
                    self.show_build_window(app);
                }
                if let Some(tests) = tests {
                    self.test_run = Some(tests);
                    self.test_counts = Some(Default::default());
                    self.refresh_test_window(app);
                }
            }
            Err(e) => {
                self.say(app, &e);
                if let Some(mut tests) = tests {
                    tests.finished = true;
                    tests.failed_job = true;
                    self.test_run = Some(tests);
                    self.publish_test_results(app);
                    app.notify(ToastLevel::Error, tr("Тесты", "Tests"), tr("Сбой запуска · Ctrl+Alt+2 — сообщения", "Launch failed · Ctrl+Alt+2 — messages"));
                } else {
                    Self::error(app, &e);
                }
            }
        }
    }

    /// Принять вывод фоновой задачи cargo: строки — в окно сообщений (с разбором
    /// мест ошибок и подсчётом тестов), по завершении — итог, пометки и, при
    /// успехе, запуск или отладка.
    pub(in crate::ide) fn poll_job(&mut self, app: &mut Program) {
        let Some(job) = &mut self.job else {
            self.schedule_job_output(app, false);
            return;
        };
        let deadline = Instant::now() + OUTPUT_TIME_SLICE;
        let mut entries = Vec::new();
        let mut shown = Vec::new();
        let mut code_done = None;
        let mut continue_soon = true;
        for _ in 0..OUTPUT_LINES_PER_TURN {
            match job.next_message() {
                Some(JobMsg::Line(l)) => {
                    let testing = self.test_counts.is_some();
                    let l = if testing {
                        self.test_run.as_mut().and_then(|run| run.consume(l)).unwrap_or_default()
                    } else if job.cargo_progress {
                        build_output(l, self.launch.as_mut(), self.build_progress.as_mut(), Some(job)).unwrap_or_default()
                    } else {
                        l
                    };
                    if !l.trim().is_empty() {
                        // Итоги тестов считаются по строкам «test result:» каждого бинарника.
                        if let Some(total) = self.test_counts.as_mut() {
                            if let Some(add) = crate::toolwins::test_result_counts(&l) {
                                total.add(add);
                            }
                        }
                        // Строка cargo разбирается на место (файл:строка:столбец) и вид; ошибки
                        // с местом запоминаются отдельно — для окна «Ошибки и предупреждения».
                        if !job.cargo_progress && !testing {
                            append_build_line(l, &mut self.build_diags, &mut entries, &mut shown);
                        } else {
                            for line in l.lines() {
                                append_build_line(line.to_owned(), &mut self.build_diags, &mut entries, &mut shown);
                            }
                        }
                    }
                }
                Some(JobMsg::Done(c)) => {
                    code_done = Some(c);
                    continue_soon = false;
                    break;
                }
                None => {
                    continue_soon = false;
                    break;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        if !entries.is_empty() {
            self.msgs(app).append_prepared(entries, shown);
            app.request_redraw();
        }
        self.schedule_job_output(app, continue_soon);

        // Подводим итог только после всех строк, предшествовавших Done.
        let Some(code) = code_done else { return };
        let job = self.job.take().unwrap_or_else(|| panic!("{}", tr("фоновая задача передала код завершения", "the worker reported an exit code")));
        let stopped = job.stopped();
        let secs = if self.test_counts.is_some() {
            self.test_run.as_ref().and_then(|run| run.started).unwrap_or(job.started).elapsed().as_secs_f32()
        } else {
            job.started.elapsed().as_secs_f32()
        };
        let (what, after) = (job.what, job.after);
        let (errs, warns) = self.msgs(app).counts();
        let mut ok = code == Some(0) && !stopped;
        let mut stopped_on_error = false;
        let mut build_counts = None;
        if let Some(progress) = self.build_progress.as_mut().filter(|_| job.cargo_progress) {
            stopped_on_error = stopped && progress.stopping_on_error();
            progress.finish(ok, stopped);
            build_counts = Some((progress.errors, progress.warnings));
        }
        let testing = self.test_counts.is_some();
        if testing {
            let missing = self.test_run.as_mut().and_then(|run| {
                let retry = run.active_retry.take()?;
                (ok && !run.retry_matched).then_some(retry.name)
            });
            if let Some(name) = missing {
                self.say_localized(app, crate::ui_variants!("— Тест не найден при повторе: {name}", "— Test not found on rerun: {name}"));
                ok = false;
            }
            if let Some(run) = &mut self.test_run {
                run.failed_job |= !ok;
                if !stopped && !run.remaining.is_empty() {
                    match self.start_next_failed_test(app) {
                        Ok(()) => return,
                        Err(error) => {
                            self.say(app, &error);
                            ok = false;
                        }
                    }
                }
                if let Some(run) = &mut self.test_run {
                    run.remaining.clear();
                    run.finished = true;
                    run.stopped = stopped;
                    run.failed_job |= !ok;
                    ok &= !run.failed_job;
                }
            }
        }
        // «Сборка», «Тесты», «Очистка» — разного рода, поэтому итог отдельным словом.
        let [result_ru, result_en] = if ok {
            ["успешно", "succeeded"]
        } else if stopped_on_error {
            ["остановлено из-за ошибки", "stopped on error"]
        } else if stopped {
            ["остановлено", "stopped"]
        } else {
            ["с ошибками", "failed"]
        };
        let [details_ru, details_en] = match self.test_counts.take().filter(|t| t.seen) {
            Some(t) => crate::ui_variants!("тестов: прошло {}, упало {}, пропущено {}", "tests: {} passed, {} failed, {} ignored", t.passed, t.failed, t.ignored),
            None => {
                let (errs, warns) = build_counts.unwrap_or((errs, warns));
                crate::ui_variants!("ошибок {errs}, предупреждений {warns}", "{errs} errors, {warns} warnings")
            }
        };
        let [what_ru, what_en] = match what.as_str() {
            "Проверка" | "Check" => ["Проверка", "Check"],
            "Сборка" | "Build" => ["Сборка", "Build"],
            "Очистка" | "Clean" => ["Очистка", "Clean"],
            "Тесты" | "Tests" => ["Тесты", "Tests"],
            "Сборка для отладки" | "Build for debugging" => ["Сборка для отладки", "Build for debugging"],
            _ => [what.as_str(), what.as_str()],
        };
        self.say_localized(app, [
            format!("— {what_ru}: {result_ru} за {secs:.1} с ({details_ru})"),
            format!("— {what_en}: {result_en} in {secs:.1} s ({details_en})"),
        ]);
        // Уведомление видно, даже если окно сообщений закрыто редактором. Перед
        // запуском и отладкой (экран отдаётся программе) успех не объявляем.
        if !ok || after == After::Nothing {
            let level = if ok {
                ToastLevel::Success
            } else if stopped && !stopped_on_error {
                ToastLevel::Info
            } else {
                ToastLevel::Error
            };
            let result = tr(result_ru, result_en);
            let details = tr(&details_ru, &details_en);
            app.notify(level, tr(what_ru, what_en), &crate::ui_format!("{result} за {secs:.1} с\n{details}", "{result} in {secs:.1} s\n{details}"));
        }
        // Пометки на полях окон кода — по свежему выводу.
        self.update_marks(app);
        // После неудачной сборки — курсор на первую ошибку с местом.
        if !ok && errs > 0 {
            if let Some(id) = self.messages {
                let first = app.find::<MessagesWindow>(id).and_then(|m| m.entries.iter().position(|e| e.kind == MsgKind::Error && e.loc.is_some()));
                if let Some(i) = first {
                    if let Some(m) = app.find_mut::<MessagesWindow>(id) {
                        m.focus(i);
                    }
                }
            }
        }
        if testing && self.test_run.is_some() {
            self.publish_test_results(app);
        }
        let launch = self.launch.take();
        if ok {
            if let Some(launch) = launch {
                if after == After::Run && !self.headless {
                    if let Some(dir) = self.base_dir() {
                        let args: Vec<_> = launch.args.iter().map(String::as_str).collect();
                        let code = app.suspended(|| crate::runner::run_foreground(&dir, &self.cfg.cargo, &args));
                        self.say_localized(app, crate::ui_variants!("— Программа завершилась, код {}", "— Program exited with code {}", code.map_or("?".into(), |code| code.to_string())));
                    }
                } else if after == After::Debug && (!self.headless || !self.cfg.debugger.trim().is_empty()) {
                    if let Some(binary) = launch.executable {
                        self.start_debugger(app, &binary, &launch.program_args);
                    } else {
                        Self::error(app, tr("Cargo не сообщил путь к исполняемому файлу.", "Cargo did not report an executable path."));
                    }
                }
            }
        }
    }

    fn schedule_job_output(&mut self, app: &mut Program, continue_soon: bool) {
        // Таймер сокращает ожидание терминала, сохраняя приоритет клавиш
        // и мыши. Цепочка команд в очереди отложила бы считывание ввода.
        if continue_soon {
            if self.job_output_timer.is_none() {
                self.job_output_timer = Some(app.ctx.start_repeating_timer(app.desktop_id, OUTPUT_POLL_INTERVAL));
            }
        } else if let Some(timer) = self.job_output_timer.take() {
            app.ctx.stop_timer(timer);
        }
    }

    /// Собрать отладочную версию; после успешной сборки запустить отладчик.
    pub fn debug_build(&mut self, app: &mut Program) {
        self.cargo(app, &["build", "--message-format=short"], tr("Сборка для отладки", "Build for debugging"), After::Debug);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_metadata_debug_uses_only_the_selected_executable() {
        let mut launch = Launch {
            args: Vec::new(),
            program_args: Vec::new(),
            executable: None,
            debug_target: Some(("workspace-package".into(), "bin".into(), "console".into())),
        };
        let artifact = |package: &str, kind: &str, path: &str| {
            format!(
                r#"{{"reason":"compiler-artifact","package_id":"{package}","target":{{"name":"console","kind":["{kind}"]}},"executable":"{path}"}}"#
            )
        };
        assert!(build_output(artifact("dependency", "bin", "wrong/console"), Some(&mut launch), None, None).is_none());
        assert!(build_output(artifact("workspace-package", "example", "wrong/example"), Some(&mut launch), None, None).is_none());
        assert!(launch.executable.is_none());
        assert!(build_output(artifact("workspace-package", "bin", "custom-output/debug/console"), Some(&mut launch), None, None).is_none());
        assert_eq!(launch.executable, Some(PathBuf::from("custom-output/debug/console")));
    }
}
