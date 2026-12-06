//! Запуск cargo и опрос фоновой задачи.

use super::imports::*;

impl Ide {
    /// Запустить cargo с аргументами.
    pub fn cargo(&mut self, app: &mut Program, args: &[&str], what: &str, after: After) {
        let Some(dir) = self.base_dir() else { return };
        if self.job.is_some() {
            return Self::info_box(app, "\x03Сборка уже идёт.\n\x03Сборка → Остановить — прервать её.");
        }
        if self.cfg.autosave {
            let errs = self.save_all(app);
            if !errs.is_empty() {
                return Self::error(app, &errs.join("\n"));
            }
        }
        let opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
        let mut all: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let extra = match args.first() {
            Some(&"clean") => opts.profile_args(),
            // Правка Cargo.toml: из параметров сборки годится только пакет.
            Some(&("add" | "remove" | "update")) if !opts.package.trim().is_empty() => vec!["-p".to_string(), opts.package.trim().to_string()],
            Some(&("add" | "remove" | "update")) => Vec::new(),
            Some(_) => opts.cargo_args(),
            None => Vec::new(),
        };
        // Параметры cargo — до «--»: после него аргументы программы тестов.
        let at = all.iter().position(|a| a == "--").unwrap_or(all.len());
        all.splice(at..at, extra);
        let args: Vec<&str> = all.iter().map(|s| s.as_str()).collect();
        self.msgs(app).clear();
        self.build_diags.clear();
        self.problems_dirty = true;
        self.say(app, &format!("— {} ({}): {} {}", what, opts.profile_title(), self.cfg.cargo, args.join(" ")));
        match Job::start(&dir, &self.cfg.cargo.clone(), &args, what, after) {
            Ok(j) => self.job = Some(j),
            Err(e) => {
                self.say(app, &e);
                Self::error(app, &e);
            }
        }
    }

    /// Принять вывод фоновой задачи cargo: строки — в окно сообщений (с разбором
    /// мест ошибок и подсчётом тестов), по завершении — итог, пометки и, при
    /// успехе, запуск или отладка.
    pub(in crate::ide) fn poll_job(&mut self, app: &mut Program) {
        let Some(job) = &mut self.job else { return };
        let msgs = job.poll();
        if msgs.is_empty() {
            return;
        }
        // Сведения о задаче копируются заранее: дальше `self` нужен целиком
        // (окно сообщений, пометки), а `job` его заимствует.
        let finished = job.finished;
        let what = job.what.clone();
        let after = job.after;
        let stopped = job.stopped();
        let secs = job.started.elapsed().as_secs_f32();
        let mut code_done = None;
        for m in msgs {
            match m {
                JobMsg::Line(l) => {
                    if !l.trim().is_empty() {
                        // Итоги тестов считаются по строкам «test result:» каждого бинарника.
                        if let (Some(total), Some(add)) = (self.test_counts.as_mut(), crate::toolwins::test_result_counts(&l)) {
                            total.add(add);
                        }
                        // Строка cargo разбирается на место (файл:строка:столбец) и вид; ошибки
                        // с местом запоминаются отдельно — для окна «Ошибки и предупреждения».
                        let e = parse_cargo_line(&l);
                        if e.loc.is_some() && matches!(e.kind, MsgKind::Error | MsgKind::Warning) {
                            self.build_diags.push(e.clone());
                        }
                        self.msgs(app).push(e);
                    }
                }
                JobMsg::Done(c) => code_done = Some(c),
            }
        }
        // Процесс ещё работает: итог подводится, когда придёт `Done`.
        if !finished {
            return;
        }
        self.job = None;
        let code = code_done.flatten();
        let (errs, warns) = self.msgs(app).counts();
        let ok = code == Some(0) && !stopped;
        // «Сборка», «Тесты», «Очистка» — разного рода, поэтому итог отдельным словом.
        let result = if ok {
            "успешно"
        } else if stopped {
            "остановлено"
        } else {
            "с ошибками"
        };
        let details = match self.test_counts.take().filter(|t| t.seen) {
            Some(t) => format!("тестов: прошло {}, упало {}, пропущено {}", t.passed, t.failed, t.ignored),
            None => format!("ошибок {errs}, предупреждений {warns}"),
        };
        self.say(app, &format!("— {what}: {result} за {secs:.1} с ({details})"));
        // Уведомление видно, даже если окно сообщений закрыто редактором. Перед
        // запуском и отладкой (экран отдаётся программе) успех не объявляем.
        if !ok || after == After::Nothing {
            let level = if ok {
                ToastLevel::Success
            } else if stopped {
                ToastLevel::Info
            } else {
                ToastLevel::Error
            };
            app.notify(level, &what, &format!("{result} за {secs:.1} с\n{details}"));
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
                    app.focus(id);
                }
            }
        }
        // Запуск и отладка забирают терминал: интерфейс приостанавливается
        // (`suspended`) и восстанавливается, когда программа завершится.
        if ok && !self.headless {
            if after == After::Run {
                if let Some(dir) = self.base_dir() {
                    let cargo = self.cfg.cargo.clone();
                    let opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
                    let mut extra = opts.cargo_args();
                    // Пакет не задан в параметрах: в workspace — участник, чей файл открыт
                    // последним (если у него есть программа).
                    if opts.package.trim().is_empty() {
                        let file = Self::windows::<CodeWindow>(app).last().and_then(|&id| app.find::<CodeWindow>(id)).map(|w| w.path());
                        if let Some(p) = model::cargo_layout(&dir).run_package(file.as_deref()) {
                            self.say(app, &format!("— Запуск пакета {} (cargo run -p {})", p, p));
                            extra.extend(["-p".to_string(), p]);
                        }
                    }
                    let prog = opts.program_args();
                    if !prog.is_empty() {
                        extra.push("--".into());
                        extra.extend(prog);
                    }
                    let extra: Vec<&str> = extra.iter().map(|s| s.as_str()).collect();
                    let code = app.suspended(|| crate::runner::run_foreground(&dir, &cargo, &extra));
                    self.say(app, &format!("— Программа завершилась, код {}", code.map(|c| c.to_string()).unwrap_or("?".into())));
                }
            } else if after == After::Debug {
                if let Some(dir) = self.base_dir() {
                    let Some(dbg) = debug::resolve(&self.cfg.debugger) else {
                        let msg = if self.cfg.debugger.trim().is_empty() {
                            "Не найден отладчик (rust-lldb, rust-gdb, lldb или gdb в PATH).\nУстановите инструменты Rust или укажите путь в Параметрах среды."
                        } else {
                            "Указанный отладчик недоступен — проверьте путь в Параметрах среды."
                        };
                        self.say(app, &format!("— {msg}"));
                        Self::error(app, msg);
                        return;
                    };
                    let mut opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
                    if opts.package.trim().is_empty() {
                        let file = Self::windows::<CodeWindow>(app).last().and_then(|&id| app.find::<CodeWindow>(id)).map(|w| w.path());
                        if let Some(p) = model::cargo_layout(&dir).run_package(file.as_deref()) {
                            opts.package = p;
                        }
                    }
                    let prog = opts.program_args();
                    let file = Self::windows::<CodeWindow>(app).last().and_then(|&id| app.find::<CodeWindow>(id)).map(|w| w.path());
                    let dbg_name = dbg.program.clone();
                    let breakpoints = self.breakpoint_list();
                    let points = match breakpoints.len() {
                        0 => "без точек останова (Ctrl+B — поставить)".to_string(),
                        n => format!("точек останова: {n}"),
                    };
                    self.say(app, &format!("— Отладка через {dbg_name}, {points}"));
                    let r = app.suspended(|| debug::debug_foreground(&dir, &dbg, &opts, &prog, file.as_deref(), &breakpoints));
                    match r {
                        Ok(code) => self.say(app, &format!("— Отладчик завершился, код {}", code.map(|c| c.to_string()).unwrap_or("?".into()))),
                        Err(e) => {
                            self.say(app, &format!("— {e}"));
                            Self::error(app, &e);
                        }
                    }
                }
            }
        }
    }

    /// Собрать отладочную версию; после успешной сборки запустить отладчик.
    pub fn debug_build(&mut self, app: &mut Program) {
        self.cargo(app, &["build", "--message-format=short"], "Сборка для отладки", After::Debug);
    }
}
