//! Запуск тестов: все, под курсором (F7) и повтор последнего (Shift+F7).

use super::imports::*;
use crate::testpick;

impl Ide {
    /// `cargo test` с аргументами `args` (цель, фильтр, `-- --exact`);
    /// `label` — что запускается, для сообщений и повтора.
    pub(in crate::ide) fn run_tests(&mut self, app: &mut Program, args: Vec<String>, label: String) {
        let busy = self.job.is_some();
        let mut all = vec!["test".to_string(), "--message-format=short".to_string()];
        all.extend(args.iter().cloned());
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        // Если сборка уже идёт, `cargo` скажет об этом сам.
        self.cargo(app, &refs, "Тесты", After::Nothing);
        if busy || self.job.is_none() {
            return;
        }
        self.test_counts = Some(Default::default());
        self.say(app, &format!("— Запуск: {label}"));
        self.last_test = Some((args, label));
    }

    /// Ctrl+F9 в режиме «Запуск в окне сообщений»: `cargo run` в фоне, вывод
    /// программы — в сообщениях (паники с местом — ошибки, F8 к ним),
    /// «Сборка → Остановить» прерывает. Ввода с клавиатуры у программы нет.
    pub(in crate::ide) fn run_in_messages(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let opts = self.project.as_ref().map(|p| p.build.clone()).unwrap_or_default();
        let mut args = vec!["run".to_string(), "--message-format=short".to_string()];
        if opts.package.trim().is_empty() {
            let file = Self::windows::<CodeWindow>(app).last().and_then(|&id| app.find::<CodeWindow>(id)).map(|w| w.path());
            if let Some(p) = model::cargo_layout(&dir).run_package(file.as_deref()) {
                args.extend(["-p".to_string(), p]);
            }
        }
        args.push("--".into());
        args.extend(opts.program_args());
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        self.cargo(app, &refs, "Запуск", After::Nothing);
    }

    /// Тест под курсором: функция `#[test]` — она одна, иначе тесты модуля
    /// под курсором (или все тесты цели).
    pub(in crate::ide) fn test_here(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let Some(w) = Self::current_window(app).and_then(|id| app.find::<CodeWindow>(id)) else {
            self.say(app, "Тест под курсором: перейдите в окно с кодом теста (F7 работает в редакторе).");
            return;
        };
        let path = model::normalize(&w.path());
        let text = w.editor().fe.editor.text();
        let line = w.editor().fe.editor.cursor().line;
        let layout = model::cargo_layout(&dir);
        let pkg_dir = layout.member_dir_for_file(&dir, &path);
        let target = path.strip_prefix(&pkg_dir).ok().and_then(|rel| testpick::test_at(rel, &text, line));
        let Some(target) = target else {
            self.say(app, "Тест под курсором: файл не относится к целям cargo — тесты ищутся в src/, tests/ и examples/.");
            return;
        };
        let mut args = target.args;
        // Файл участника workspace — его пакет (если пакет не задан в параметрах сборки).
        let package_set = self.project.as_ref().is_some_and(|p| !p.build.package.trim().is_empty());
        if !package_set {
            if let Some(m) = layout.members.iter().find(|m| m.dir == pkg_dir) {
                args.splice(0..0, ["-p".to_string(), m.name.clone()]);
            }
        }
        self.run_tests(app, args, target.label);
    }
}
