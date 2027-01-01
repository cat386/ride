//! Сборка и cargo.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Команды сборки, запуска, тестов и отладки. `false` — команда не из этой группы.
    pub(in crate::ide) fn command_build(&mut self, app: &mut Program, c: u16) -> bool {
        let selected_target = self.project.as_ref().is_some_and(|p| !p.build.cargo_target.trim().is_empty());
        let needs_metadata = matches!(c, CM_RUN | CM_DEBUG | CM_TEST | CM_TEST_HERE | CM_TEST_AGAIN | CM_BUILD_OPTS)
            || selected_target && matches!(c, CM_BUILD | CM_CHECK);
        if needs_metadata && self.project.is_some() {
            if self.cfg.autosave && c != CM_BUILD_OPTS && self.job.is_none() {
                let errors = self.save_all(app);
                if !errors.is_empty() {
                    Self::error(app, &errors.join("\n"));
                    return true;
                }
            }
            if self.defer_until_metadata(app, c) {
                return true;
            }
        }
        match c {
            CM_CHECK => {
                let clippy = self.project.as_ref().is_some_and(|p| p.build.clippy);
                let tool = if clippy { "clippy" } else { "check" };
                self.cargo(app, &[tool, "--message-format=short"], tr("Проверка", "Check"), After::Nothing);
                true
            }
            CM_BUILD => {
                self.cargo(app, &["build", "--message-format=short"], tr("Сборка", "Build"), After::Nothing);
                true
            }
            CM_RUN => {
                if self.project.as_ref().is_some_and(|p| p.build.run_in_messages) {
                    self.run_in_messages(app);
                } else {
                    self.cargo(app, &["build", "--message-format=short"], tr("Сборка", "Build"), After::Run);
                }
                true
            }
            CM_DEBUG => {
                if self.debug_session.is_none() {
                    self.debug_build(app);
                }
                true
            }
            CM_BREAKPOINT => {
                self.toggle_breakpoint(app);
                true
            }
            CM_BREAKPOINTS_CLEAR => {
                self.clear_breakpoints(app);
                true
            }
            CM_TEST => {
                self.run_tests(app, Vec::new(), tr("все тесты", "all tests").into());
                true
            }
            CM_TEST_HERE => {
                self.test_here(app);
                true
            }
            CM_TEST_RESULTS => {
                self.show_test_results(app);
                true
            }
            CM_TEST_FAILED => {
                self.retry_failed_tests(app);
                true
            }
            CM_TEST_AGAIN => {
                let (args, label) = self.last_test.clone().unwrap_or_else(|| (Vec::new(), tr("все тесты", "all tests").into()));
                self.run_tests(app, args, label);
                true
            }
            CM_CLEAN => {
                self.cargo(app, &["clean"], tr("Очистка", "Clean"), After::Nothing);
                true
            }
            CM_BUILD_OPTS => {
                self.build_options(app);
                true
            }
            CM_BUILD_WINDOW => {
                self.show_build_window(app);
                true
            }
            CM_STOP => {
                self.metadata.command = None;
                if let Some(j) = &self.job {
                    j.kill();
                }
                true
            }
            _ => false,
        }
    }
}
