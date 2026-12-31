//! Запуск тестов: все, под курсором (F7) и повтор последнего (Shift+F7).

use crate::i18n::tr;
use super::imports::*;
use crate::{testpick, toolwins::TestResultsWindow};
use tvision::ViewId;

impl Ide {
    /// `cargo test` с аргументами `args` (цель, фильтр, `-- --exact`);
    /// `label` — что запускается, для сообщений и повтора.
    pub(in crate::ide) fn run_tests(&mut self, app: &mut Program, args: Vec<String>, label: String) {
        let busy = self.job.is_some();
        let mut all = vec!["test".to_string(), "--message-format=short".to_string()];
        all.extend(args.iter().cloned());
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        // Если сборка уже идёт, `cargo` скажет об этом сам.
        self.cargo(app, &refs, tr("Тесты", "Tests"), After::Nothing);
        if busy || self.job.is_none() {
            return;
        }
        self.say_localized(app, crate::ui_variants!("— Запуск: {label}", "— Running: {label}"));
        self.last_test = Some((args, label));
    }

    pub(in crate::ide) fn show_test_results(&mut self, app: &mut Program) {
        if let Some(id) = self.ensure_test_window(app) {
            app.focus(id);
            app.request_redraw();
        }
    }

    fn ensure_test_window(&mut self, app: &mut Program) -> Option<ViewId> {
        self.project.as_ref()?;
        if let Some(id) = self.test_results.filter(|id| Self::alive(app, Some(*id))) {
            return Some(id);
        }
        let current = Self::current_window(app);
        let id = dialogs::insert(app, TestResultsWindow::new(self.result_bounds(app)));
        self.test_results = Some(id);
        self.refresh_test_window(app);
        if let Some(current) = current {
            app.focus(current);
        }
        Some(id)
    }

    pub(super) fn publish_test_results(&mut self, app: &mut Program) {
        if Self::alive(app, self.test_results) {
            self.refresh_test_window(app);
        } else {
            self.ensure_test_window(app);
        }
    }

    pub(in crate::ide) fn relabel_test_results(&self, app: &mut Program) {
        let Some(window) = self.test_results.and_then(|id| app.find_mut::<TestResultsWindow>(id)) else { return };
        window.relabel_rows(self.test_report().rows);
    }

    fn test_report(&self) -> crate::testresults::Report {
        self.test_run.as_ref().map_or_else(
            || crate::testresults::Report {
                rows: vec![(tr("Запустите тесты из меню «Сборка».", "Run tests from the Build menu.").into(), None)],
                ..Default::default()
            },
            |run| run.report(),
        )
    }

    pub(super) fn refresh_test_window(&self, app: &mut Program) {
        let Some(window) = self.test_results.and_then(|id| app.find_mut::<TestResultsWindow>(id)) else { return };
        window.set_results(self.test_report());
        app.request_redraw();
    }

    pub(in crate::ide) fn goto_test_result(&mut self, app: &mut Program, list: ViewId) {
        let Some((file, row, column)) = self
            .test_results
            .and_then(|id| app.find::<TestResultsWindow>(id))
            .filter(|window| window.list_id == list)
            .and_then(TestResultsWindow::selected)
            .cloned()
        else {
            return;
        };
        self.open_file(app, &PathBuf::from(file), Some((row, column)));
    }

    pub(in crate::ide) fn retry_failed_tests(&mut self, app: &mut Program) {
        if self.job.is_some() {
            return;
        }
        let Some(previous) = self.test_run.as_ref().filter(|run| run.can_retry()) else { return };
        let next = previous.restart();
        if self.cfg.autosave {
            let errors = self.save_all(app);
            if !errors.is_empty() {
                return Self::error(app, &errors.join("\n"));
            }
        }
        let previous = self.test_run.replace(next);
        self.msgs(app).clear();
        self.build_diags.clear();
        self.problems_dirty = true;
        self.say_localized(app, crate::ui_variants!("— Повтор упавших тестов", "— Rerunning failed tests"));
        match self.start_next_failed_test(app) {
            Ok(()) => {
                self.test_counts = Some(Default::default());
                self.refresh_test_window(app);
            }
            Err(error) => {
                self.test_run = previous;
                Self::error(app, &error);
            }
        }
    }

    pub(super) fn start_next_failed_test(&mut self, app: &mut Program) -> Result<(), String> {
        let run = self.test_run.as_mut().expect("test run");
        let retry = run.remaining.pop_front().expect("pending test");
        let refs: Vec<_> = retry.args.iter().map(String::as_str).collect();
        let job = Job::start_test(&run.dir, &run.cargo, &refs)?;
        let line = crate::ui_format!("— Повтор: {} {}", "— Rerun: {} {}", run.cargo, retry.args.join(" "));
        run.active_retry = Some(retry);
        run.retry_matched = false;
        self.job = Some(job);
        self.say(app, &line);
        Ok(())
    }

    /// Ctrl+F9 в режиме «Запуск в окне сообщений»: `cargo run` в фоне, вывод
    /// программы — в сообщениях (паники с местом — ошибки, F8 к ним),
    /// «Сборка → Остановить» прерывает. Ввода с клавиатуры у программы нет.
    pub(in crate::ide) fn run_in_messages(&mut self, app: &mut Program) {
        let opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
        let mut args = vec!["run".to_string(), "--message-format=short".to_string()];
        args.push("--".into());
        args.extend(opts.program_args());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.cargo(app, &refs, tr("Запуск", "Running"), After::Nothing);
    }

    /// Тест под курсором: функция `#[test]` — она одна, иначе тесты модуля
    /// под курсором (или все тесты цели).
    pub(in crate::ide) fn test_here(&mut self, app: &mut Program) {
        let Some(w) = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)) else {
            self.say_localized(app, crate::ui_variants!("Тест под курсором: перейдите в окно с кодом теста (F7 работает в редакторе).", "Test at cursor: open the test source in an editor before pressing F7."));
            return;
        };
        let path = model::normalize(&w.path());
        let text = w.editor().fe.editor.text();
        let line = w.editor().fe.editor.cursor().line;
        let selector = self.project.as_ref().map(|p| p.build.cargo_target.clone()).unwrap_or_default();
        let Some(workspace) = self.require_metadata(app) else { return };
        let Some((package, target, modules)) = workspace.test_target(&path, &selector) else {
            self.say_localized(app, crate::ui_variants!("Тест под курсором: файл не относится к тестируемой цели Cargo.", "Test at cursor: the file does not belong to a testable Cargo target."));
            return;
        };
        let mut args = vec!["-p".into(), package.name.clone()];
        args.extend(target.args());
        let target = testpick::test_in_target(args, modules, &text, line);
        self.run_tests(app, target.args, target.label);
    }
}
