//! Сборка и cargo.

use super::imports::*;

impl Ide {
    /// Команды сборки, запуска, тестов и отладки. `false` — команда не из этой группы.
    pub(in crate::ide::commands_glue) fn command_build(&mut self, app: &mut Program, c: u16) -> bool {
        match c {
            CM_CHECK => {
                let clippy = self.project.as_ref().is_some_and(|p| p.build.clippy);
                let tool = if clippy { "clippy" } else { "check" };
                self.cargo(app, &[tool, "--message-format=short"], "Проверка", After::Nothing);
                true
            }
            CM_BUILD => {
                self.cargo(app, &["build", "--message-format=short"], "Сборка", After::Nothing);
                true
            }
            CM_RUN => {
                if self.project.as_ref().is_some_and(|p| p.build.run_in_messages) {
                    self.run_in_messages(app);
                } else {
                    self.cargo(app, &["build", "--message-format=short"], "Сборка", After::Run);
                }
                true
            }
            CM_DEBUG => {
                self.debug_build(app);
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
                self.run_tests(app, Vec::new(), "все тесты".into());
                true
            }
            CM_TEST_HERE => {
                self.test_here(app);
                true
            }
            CM_TEST_AGAIN => {
                let (args, label) = self.last_test.clone().unwrap_or_else(|| (Vec::new(), "все тесты".into()));
                self.run_tests(app, args, label);
                true
            }
            CM_CLEAN => {
                self.cargo(app, &["clean"], "Очистка", After::Nothing);
                true
            }
            CM_BUILD_OPTS => {
                self.build_options(app);
                true
            }
            CM_STOP => {
                if let Some(j) = &self.job {
                    j.kill();
                }
                true
            }
            _ => false,
        }
    }
}
