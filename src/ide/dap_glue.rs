//! Окно и команды встроенного отладчика.

use crate::i18n::tr;
use std::path::{Path, PathBuf};

use tvision::{Program, ToastLevel, ViewId};

use super::*;
use crate::{
    codeedit::CodeWindow,
    dap::{self, Frame, Session, State},
    dialogs,
    toolwins::DebugWindow,
};

impl Ide {
    pub(super) fn start_debugger(&mut self, app: &mut Program, binary: &Path, args: &[String]) {
        let Some(dir) = self.base_dir() else { return };
        let configured = self.cfg.debugger.trim();
        let executable = Path::new(configured).file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
        if matches!(executable.as_str(), "lldb" | "rust-lldb" | "gdb" | "gdb-multiarch" | "rust-gdb") {
            if self.headless {
                return;
            }
            let Some(debugger) = crate::debug::resolve(configured) else {
                return Self::error(app, tr("Отладчик недоступен. Проверьте путь в параметрах среды.", "Debugger unavailable. Check its path in Settings."));
            };
            let points = self.breakpoint_list();
            match app.suspended(|| crate::debug::debug_binary_foreground(&dir, &debugger, binary, args, &points)) {
                Ok(code) => self.say_localized(app, crate::ui_variants!("— Отладчик завершился, код {}", "— Debugger exited with code {}", code.map_or("?".into(), |code| code.to_string()))),
                Err(error) => Self::error(app, &error),
            }
            return;
        }
        let adapter = if configured.is_empty() { "lldb-dap" } else { configured };
        match Session::start(adapter, binary, &dir, args) {
            Ok(session) => {
                self.debug_status.clone_from(&session.status);
                self.debug_session = Some(session);
                self.refresh_debugger(app);
                self.show_debugger(app);
            }
            Err(error) => self.debug_error(app, &error),
        }
    }

    pub(super) fn poll_debugger(&mut self, app: &mut Program) {
        if self.debug_session.is_none() {
            return;
        }
        let points = self.breakpoint_list();
        let session = self.debug_session.as_mut().unwrap();
        let update = match session.poll(&points) {
            Ok(update) => update,
            Err(error) => return self.debug_error(app, &error),
        };
        self.debug_status.clone_from(&session.status);
        if session.state == State::Finished {
            self.debug_session = None;
        }
        for output in update.output {
            for line in output.lines().filter(|line| !line.trim().is_empty()) {
                self.say(app, &format!("DAP: {}", dap::safe_text(line)));
            }
        }
        if let Some(frame) = update.jump {
            self.open_debug_frame(app, &frame);
        }
        if update.redraw {
            self.refresh_debugger(app);
        }
    }

    fn debug_error(&mut self, app: &mut Program, error: &str) {
        self.debug_session = None;
        self.debug_status = error.into();
        self.say_localized(app, crate::ui_variants!("— Отладка: {error}", "— Debugger: {error}"));
        app.notify(ToastLevel::Error, tr("Отладка", "Debug"), error);
        self.refresh_debugger(app);
    }

    pub(super) fn debug_command(&mut self, app: &mut Program, command: u16) -> bool {
        if command == CM_DEBUG_WINDOW {
            self.show_debugger(app);
            return true;
        }
        if !matches!(command, CM_DEBUG_CONTINUE | CM_DEBUG_NEXT | CM_DEBUG_STEP_IN | CM_DEBUG_STEP_OUT | CM_DEBUG_PAUSE | CM_DEBUG_STOP) {
            return false;
        }
        if let Some(session) = &mut self.debug_session {
            let result = match command {
                CM_DEBUG_CONTINUE => session.resume("continue"),
                CM_DEBUG_NEXT => session.resume("next"),
                CM_DEBUG_STEP_IN => session.resume("stepIn"),
                CM_DEBUG_STEP_OUT => session.resume("stepOut"),
                CM_DEBUG_PAUSE => session.pause(),
                CM_DEBUG_STOP => session.stop(),
                _ => unreachable!(),
            };
            match result {
                Ok(()) => {
                    self.debug_status.clone_from(&session.status);
                    self.refresh_debugger(app);
                }
                Err(error) => self.debug_error(app, &error),
            }
        }
        true
    }

    pub(super) fn goto_debug_frame(&mut self, app: &mut Program, list: ViewId) {
        let Some(index) = self
            .debug_window
            .and_then(|id| app.find::<DebugWindow>(id))
            .filter(|window| window.list_id == list)
            .and_then(DebugWindow::selected_frame)
        else {
            return;
        };
        let Some(session) = &mut self.debug_session else { return };
        let Some(frame) = session.frames.get(index).cloned() else { return };
        if let Err(error) = session.select_frame(index) {
            return self.debug_error(app, &error);
        }
        self.open_debug_frame(app, &frame);
        self.refresh_debugger(app);
    }

    fn open_debug_frame(&mut self, app: &mut Program, frame: &Frame) {
        if let (Some((file, row, col)), Some(dir)) = (&frame.location, self.base_dir()) {
            let path = dir.join(file);
            if path.is_file() {
                self.open_file(app, &path, Some((*row, *col)));
            }
        }
    }

    fn show_debugger(&mut self, app: &mut Program) {
        let id = if let Some(id) = self.debug_window.filter(|id| Self::alive(app, Some(*id))) {
            id
        } else {
            let id = dialogs::insert(app, DebugWindow::new(self.debugger_bounds(app)));
            self.debug_window = Some(id);
            self.refresh_debugger(app);
            id
        };
        app.focus(id);
    }

    fn execution_location(&self) -> Option<(PathBuf, usize)> {
        let session = self.debug_session.as_ref().filter(|s| s.state == State::Stopped)?;
        let (file, row, _) = session.frames.first()?.location.as_ref()?;
        Some((self.base_dir()?.join(file), row.checked_sub(1)?))
    }

    pub(in crate::ide) fn mark_debug_execution(&self, app: &mut Program, id: ViewId) {
        if let Some(window) = app.find_mut::<CodeWindow>(id) {
            let line = self.execution_location().filter(|(path, _)| super::same_file(path, &window.path())).map(|(_, line)| line);
            if window.set_execution_line(line) {
                app.request_redraw();
            }
        }
    }

    fn sync_debug_execution(&self, app: &mut Program) {
        for id in Self::windows::<CodeWindow>(app) {
            self.mark_debug_execution(app, id);
        }
    }

    pub(super) fn refresh_debugger(&self, app: &mut Program) {
        self.sync_debug_execution(app);
        if let Some(window) = self.debug_window.and_then(|id| app.find_mut::<DebugWindow>(id)) {
            window.update(&self.debug_status, self.debug_session.as_ref());
            app.request_redraw();
        }
    }

    pub(super) fn close_debugger(&mut self, app: &mut Program) {
        if let Some(session) = &mut self.debug_session {
            if session.stop().is_err() {
                self.debug_session = None;
            }
        }
        if let Some(id) = self.debug_window.take() {
            app.desktop_mut().group.remove(id);
        }
        self.debug_status.clear();
        self.sync_debug_execution(app);
    }
}
