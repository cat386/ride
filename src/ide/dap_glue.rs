//! Окно и команды встроенного отладчика.

use std::path::Path;

use tvision::{Program, Rect, ToastLevel, ViewId};

use super::*;
use crate::{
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
                return Self::error(app, "Отладчик недоступен. Проверьте путь в параметрах среды.");
            };
            let points = self.breakpoint_list();
            match app.suspended(|| crate::debug::debug_binary_foreground(&dir, &debugger, binary, args, &points)) {
                Ok(code) => self.say(app, &format!("— Отладчик завершился, код {}", code.map_or("?".into(), |code| code.to_string()))),
                Err(error) => Self::error(app, &error),
            }
            return;
        }
        let adapter = if configured.is_empty() { "lldb-dap" } else { configured };
        match Session::start(adapter, binary, &dir, args) {
            Ok(session) => {
                self.debug_status.clone_from(&session.status);
                self.debug_session = Some(session);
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
        self.say(app, &format!("— Отладка: {error}"));
        app.notify(ToastLevel::Error, "Отладка", error);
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
        let id = self.debug_window.filter(|id| Self::alive(app, Some(*id))).unwrap_or_else(|| {
            let area = self.layout(app)[2];
            let bounds = Rect::new(area.a.x + area.width() / 2, area.a.y + area.height() / 3, area.b.x, area.b.y);
            dialogs::insert(app, DebugWindow::new(bounds))
        });
        self.debug_window = Some(id);
        self.refresh_debugger(app);
        app.focus(id);
    }

    fn refresh_debugger(&self, app: &mut Program) {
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
    }
}
