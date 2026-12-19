//! RIDE — запуск среды.
//!
//! `ride [каталог проекта | Cargo.toml | файлы...]`. Без аргументов
//! открывается последний проект. Состояние среды (открытые файлы,
//! параметры сборки, точки останова) хранится в `.ride/project.yaml`
//! каталога проекта и создаётся при первом открытии.

use ride::dialogs::Config;
use ride::ide::{menu_bar, status_line, Ide};
use tvision::*;

/// Точка входа: настройки, программа tvision с меню и строкой состояния,
/// тема из переменной окружения, файлы и проект из командной строки, цикл
/// событий.
fn main() -> std::io::Result<()> {
    locale::set_language(locale::Language::Ru);
    let mut ide = Ide::new(Config::load(), false);
    let backend = ride::hover::HoverBackend::new(tvision::platform::default_backend()?, ide.lsp_state.pointer.clone());
    let mut app = Program::new(Box::new(backend), Some(menu_bar()), Some(status_line()));
    app.set_idle_redraw_interval(Some(std::time::Duration::from_millis(500)));
    if tvision::color::color_mode() == tvision::color::ColorMode::Ansi16 {
        app.palette = tvision::color::palettes::APP_COLOR.to_vec();
    }
    if let Ok(path) = std::env::var(tvision::theme::THEME_ENV) {
        if let Ok(theme) = tvision::theme::Theme::load(&path) {
            app.set_theme(&theme);
        }
    }
    ide.startup(&mut app, std::env::args().skip(1).collect());
    app.run(&mut ide);
    ide.shutdown(&mut app);
    Ok(())
}
