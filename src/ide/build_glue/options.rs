//! Параметры сборки в диалоге.

use super::imports::*;

impl Ide {
    /// Диалог «Параметры сборки» проекта: прочитать, проверить и сохранить
    /// в `project.yaml`.
    pub(in crate::ide) fn build_options(&mut self, app: &mut Program) {
        let Some(p) = &self.project else { return };
        let packages: Vec<String> = model::cargo_layout(&p.dir).members.iter().map(|m| m.name.clone()).collect();
        let (cmd, d) = dialogs::exec(app, dialogs::build_options_dialog(&p.build, &packages));
        if cmd != cm::OK && cmd != cm::YES {
            return;
        }
        let opts = match dialogs::read_build_options(&d.get_data()) {
            Ok(o) => o,
            Err(e) => return Self::error(app, &e),
        };
        let p = self.project.as_mut().unwrap();
        p.build = opts;
        if let Err(e) = p.save() {
            return Self::error(app, &e);
        }
        if cmd == cm::OK {
            self.cargo(app, &["build", "--message-format=short"], "Сборка", After::Nothing);
        }
    }
}
