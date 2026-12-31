//! Параметры сборки в диалоге.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Диалог «Параметры сборки» проекта: прочитать, проверить и сохранить
    /// в `project.yaml`.
    pub(in crate::ide) fn build_options(&mut self, app: &mut Program) {
        let Some(opts) = self.project.as_ref().map(|p| p.build.clone()) else { return };
        let Some(workspace) = self.require_metadata(app) else { return };
        let packages: Vec<_> = workspace.packages.iter().map(|p| p.name.clone()).collect();
        let mut targets: Vec<_> = workspace.packages.iter().flat_map(|p| p.targets.iter().map(|t| t.selector())).collect();
        targets.sort();
        targets.dedup();
        let (cmd, d) = dialogs::exec(app, dialogs::build_options_dialog(&opts, &packages, &targets));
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
        if cmd == cm::YES {
            self.cargo(app, &["build", "--message-format=short"], tr("Сборка", "Build"), After::Nothing);
        }
    }
}
