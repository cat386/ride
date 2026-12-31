//! Проект → Зависимости: список из Cargo.toml; добавить (`cargo add`),
//! удалить (`cargo remove`), обновить версии (`cargo update`) — в фоне,
//! вывод в окне сообщений. Cargo.toml после правки перечитывается сам.

use crate::i18n::tr;
use super::imports::*;

impl Ide {
    /// Список зависимостей из `Cargo.toml`; выбор открывает файл на строке
    /// зависимости.
    pub(in crate::ide::commands_glue) fn dependencies(&mut self, app: &mut Program) {
        let Some(dir) = self.base_dir() else { return };
        let cargo_toml = dir.join("Cargo.toml");
        let text = match std::fs::read_to_string(&cargo_toml) {
            Ok(t) => t,
            Err(e) => return self.say(app, &format!("{}: {e}", cargo_toml.display())),
        };
        let deps = match crate::model::cargo_dependencies(&text) {
            Ok(d) => d,
            Err(e) => return self.say_localized(app, crate::ui_variants!("Cargo.toml не разобран: {e}", "Couldn't parse Cargo.toml: {e}")),
        };
        let mut rows: Vec<String> = deps.iter().map(|d| format!("{:<22} {}{}", d.name, d.detail, if d.dev { "   [dev]" } else { "" })).collect();
        if rows.is_empty() {
            rows.push(tr("(зависимостей нет)", "(no dependencies)").into());
        }
        let actions = [(tr("~Д~обавить...", "~A~dd..."), cm::YES), (tr("~У~далить", "~R~emove"), cm::NO), (tr("О~б~новить версии", "~U~pdate versions"), cm::OK)];
        let Some((cmd, i)) = dialogs::list_actions(app, tr("Зависимости — Cargo.toml", "Dependencies — Cargo.toml"), rows, &actions) else { return };
        match cmd {
            cm::YES => {
                let Some(spec) = input_box(app, tr("Добавить зависимость", "Add Dependency"), tr("~П~акет (и флаги)", "~P~ackage (and flags)"), "", 200, tr("~Д~обавить", "~A~dd"))
                else {
                    return;
                };
                let args = crate::model::split_args(&spec);
                if args.is_empty() {
                    return;
                }
                let mut all = vec!["add"];
                all.extend(args.iter().map(String::as_str));
                self.cargo(app, &all, tr("Зависимости", "Dependencies"), After::Nothing);
            }
            cm::NO => {
                let Some(d) = deps.get(i) else { return };
                let question = crate::ui_format!("Удалить зависимость {} из Cargo.toml?", "Remove dependency {} from Cargo.toml?", d.name);
                let flags = tvision::mf::CONFIRMATION | tvision::mf::YES_BUTTON | tvision::mf::NO_BUTTON;
                if dialogs::message_box_rect(app, tvision::Rect::new(0, 0, 54, 9), &question, flags, true) != cm::YES {
                    return;
                }
                let mut all = vec!["remove", d.name.as_str()];
                if d.dev {
                    all.push("--dev");
                }
                self.cargo(app, &all, tr("Зависимости", "Dependencies"), After::Nothing);
            }
            _ => self.cargo(app, &["update"], tr("Обновление зависимостей", "Updating dependencies"), After::Nothing),
        }
    }
}
