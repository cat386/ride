use super::*;
use std::time::{Duration, Instant};
use tvision::widgets::progress::ProgressBar;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Running,
    StoppingOnError,
    Succeeded,
    Failed,
    Stopped,
    StoppedOnError,
}

impl Phase {
    fn title(self) -> &'static str {
        match self {
            Self::Running => tr("Выполняется", "Running"),
            Self::StoppingOnError => {
                tr("Остановка из-за ошибки…", "Stopping on error…")
            }
            Self::Succeeded => tr("Завершено", "Succeeded"),
            Self::Failed => tr("Сбой сборки", "Build failed"),
            Self::Stopped => tr("Остановлено", "Stopped"),
            Self::StoppedOnError => {
                tr("Остановлено из-за ошибки", "Stopped on error")
            }
        }
    }
}

pub(crate) struct BuildProgress {
    started: Instant,
    finished: Option<Duration>,
    phase: Phase,
    units: Option<(i64, i64)>,
    crates: Vec<String>,
    last_started: Option<String>,
    pub(crate) errors: usize,
    pub(crate) warnings: usize,
    revision: usize,
}

impl BuildProgress {
    pub(crate) fn new(started: Instant) -> Self {
        Self {
            started,
            finished: None,
            phase: Phase::Running,
            units: None,
            crates: Vec::new(),
            last_started: None,
            errors: 0,
            warnings: 0,
            revision: 0,
        }
    }

    /// Consume transient Cargo progress frames, keeping ordinary stderr in Messages.
    pub(crate) fn observe(&mut self, line: &str) -> bool {
        let line = line.trim();
        if let Some(frame) = line
            .strip_prefix("Building [")
            .and_then(|frame| frame.split_once(']'))
        {
            let tail = frame.1.trim();
            let (units, crates) = tail.split_once(':').unwrap_or((tail, ""));
            if let Some((done, total)) = units.trim().split_once('/') {
                if let (Ok(done), Ok(total)) = (done.parse(), total.parse()) {
                    if (0..=total).contains(&done) && total > 0 {
                        self.units = Some((done, total));
                        self.crates = crates
                            .split(',')
                            .map(str::trim)
                            .filter(|name| !name.is_empty())
                            .map(str::to_owned)
                            .collect();
                        self.last_started = None;
                        self.revision += 1;
                        return true;
                    }
                }
            }
        }
        if let Some(name) = line
            .strip_prefix("Compiling ")
            .or_else(|| line.strip_prefix("Checking "))
            .and_then(|rest| rest.split_whitespace().next())
        {
            self.last_started = Some(name.to_owned());
            self.revision += 1;
        }
        false
    }

    pub(crate) fn diagnostic(
        &mut self,
        level: &str,
        already_stopped: bool,
    ) -> bool {
        match level {
            "error" => {
                self.errors += 1;
                self.revision += 1;
                if self.phase == Phase::Running && !already_stopped {
                    self.phase = Phase::StoppingOnError;
                    return true;
                }
            }
            "warning" => {
                self.warnings += 1;
                self.revision += 1;
            }
            _ => {}
        }
        false
    }

    pub(crate) fn stopping_on_error(&self) -> bool {
        self.phase == Phase::StoppingOnError
    }

    pub(crate) fn finish(&mut self, ok: bool, stopped: bool) {
        self.finished = Some(self.started.elapsed());
        self.phase = if ok {
            if let Some((_, total)) = self.units {
                self.units = Some((total, total));
            }
            Phase::Succeeded
        } else if stopped && self.stopping_on_error() {
            Phase::StoppedOnError
        } else if stopped {
            Phase::Stopped
        } else {
            Phase::Failed
        };
        self.revision += 1;
    }
}

type RenderKey = (Option<Instant>, usize, u64, tvision::locale::Language);

pub struct BuildWindow {
    pub win: Window,
    status: ViewId,
    diagnostics: ViewId,
    bar: ViewId,
    heading: ViewId,
    crates: ViewId,
    stop: ViewId,
    rendered: Option<RenderKey>,
}

impl BuildWindow {
    pub(crate) fn centered_bounds(desktop: Rect) -> Rect {
        let width = desktop.width().min(52);
        let height = desktop.height().min(14);
        let x = desktop.a.x + (desktop.width() - width) / 2;
        let y = desktop.a.y + (desktop.height() - height) / 2;
        Rect::new(x, y, x + width, y + height)
    }

    pub(crate) fn center(&mut self, desktop: Rect) {
        let bounds = Self::centered_bounds(desktop);
        if self.vs().bounds() != bounds {
            self.change_bounds(bounds);
        }
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.crates) {
            let rows = list.vs.size.y.max(1);
            list.top_item =
                list.top_item.min(list.range().saturating_sub(rows as usize));
            list.focus_item(list.focused);
            let focused = list.focused as i32;
            let last = list.range().saturating_sub(1) as i32;
            let scroll = list.v_scroll;
            if let Some(bar) =
                scroll.and_then(|id| self.win.group.find_mut::<ScrollBar>(id))
            {
                bar.set_params(focused, 0, last, (rows - 1).max(1), 1);
            }
        }
    }

    pub(crate) fn new(bounds: Rect) -> Self {
        let mut win = Window::new(bounds, tr("Сборка", "Build"), 0);
        win.palette = tool_palette();
        win.group.vs.grow_mode = 0;
        let area = win.interior();
        let mut text = |y| {
            let mut view =
                StaticText::new(Rect::new(1, y, area.b.x, y + 1), "");
            view.vs.grow_mode = gf::GROW_HI_X;
            win.add(view)
        };
        let status = text(1);
        let diagnostics = text(2);
        let heading = text(4);
        let mut bar = ProgressBar::new(Rect::new(1, 3, area.b.x, 4), 100);
        bar.vs.grow_mode = gf::GROW_HI_X;
        let bar = win.add(bar);
        let scroll = win.standard_scroll_bar(true);
        let mut list = ListBox::new(
            Rect::new(1, 5, area.b.x, (area.b.y - 2).max(6)),
            1,
            Some(scroll),
        );
        list.vs.grow_mode = gf::GROW_HI_X | gf::GROW_HI_Y;
        let crates = win.add(list);
        let y = (area.b.y - 1).max(6);
        let mut button = Button::new(
            Rect::new(1, y, 16, y + 1),
            tr("Остановить", "Stop"),
            CM_STOP,
            bf::COMPACT,
        );
        button.vs.grow_mode = gf::GROW_LO_Y | gf::GROW_HI_Y;
        let stop = win.add(button);
        win.select(crates);
        Self {
            win,
            status,
            diagnostics,
            bar,
            heading,
            crates,
            stop,
            rendered: None,
        }
    }

    pub(crate) fn update(
        &mut self,
        progress: Option<&BuildProgress>,
        language: tvision::locale::Language,
    ) -> bool {
        let elapsed = progress.map_or(0, |p| {
            p.finished.unwrap_or_else(|| p.started.elapsed()).as_secs()
        });
        let key = (
            progress.map(|p| p.started),
            progress.map_or(0, |p| p.revision),
            elapsed,
            language,
        );
        if self.rendered == Some(key) {
            return false;
        }
        self.rendered = Some(key);
        self.win.title = tr("Сборка", "Build").into();
        let mut put = |id, text| {
            if let Some(view) = self.win.group.find_mut::<StaticText>(id) {
                view.text = text;
            }
        };
        let timer = format!(
            "{:02}:{:02}:{:02}",
            elapsed / 3600,
            elapsed / 60 % 60,
            elapsed % 60
        );
        let status = progress
            .map_or(tr("Нет сборки", "No build"), |p| p.phase.title());
        put(
            self.status,
            crate::ui_format!(
                "{status}   Время {timer}",
                "{status}   Elapsed {timer}"
            ),
        );
        let (errors, warnings) =
            progress.map_or((0, 0), |p| (p.errors, p.warnings));
        put(
            self.diagnostics,
            crate::ui_format!(
                "Ошибки: {errors}   Предупреждения: {warnings}",
                "Errors: {errors}   Warnings: {warnings}"
            ),
        );
        let current = progress.filter(|p| p.finished.is_none());
        let use_last = current
            .is_some_and(|p| p.crates.is_empty() && p.last_started.is_some());
        put(
            self.heading,
            if use_last {
                tr("Последний запущенный крейт", "Last crate started")
            } else {
                tr("Текущие крейты", "Active crates")
            }
            .into(),
        );

        let units = progress.and_then(|p| p.units);
        let complete = progress.is_some_and(|p| p.phase == Phase::Succeeded);
        if let Some(bar) = self.win.group.find_mut::<ProgressBar>(self.bar) {
            let (done, total) = units.unwrap_or((i64::from(complete), 1));
            bar.set_range(0, total);
            bar.set_value(done);
            bar.indeterminate = units.is_none() && current.is_some();
            bar.caption = Some(if units.is_some() {
                let left = total - done;
                crate::ui_format!(
                    "{done}/{total}   Осталось {left}",
                    "{done}/{total}   {left} remaining"
                )
            } else if complete {
                "100%".into()
            } else {
                tr("Объём неизвестен", "Total unknown").into()
            });
        }
        let items: &[String] = current.map_or(&[], |p| {
            if use_last {
                p.last_started.as_slice()
            } else {
                p.crates.as_slice()
            }
        });
        if let Some(list) = self.win.group.find_mut::<ListBox>(self.crates) {
            if list.items != items {
                let top = list.top_item;
                let row = list.focused;
                list.set_items(items.to_vec());
                list.top_item = top.min(
                    items.len().saturating_sub(list.vs.size.y.max(1) as usize),
                );
                list.focus_item(row);
            }
        }
        if let Some(stop) = self.win.group.find_mut::<Button>(self.stop) {
            stop.title = tr("Остановить", "Stop").into();
        }
        true
    }
}

impl View for BuildWindow {
    tool_window_view!(24, 9);

    fn handle_event(&mut self, event: &mut Event, ctx: &mut Ctx) {
        if ctx.command_enabled(CM_STOP) {
            enter_to_command(&self.win, self.stop, event, ctx, CM_STOP);
        }
        self.win.handle_window_event(event, ctx);
    }
}
