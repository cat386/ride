//! Клиент DAP для локальной отладки через lldb-dap.

mod transport;

use crate::i18n::tr;
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::json::Json;
use transport::{Input, Transport};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const STOP_TIMEOUT: Duration = Duration::from_secs(2);

type Breakpoints = BTreeMap<PathBuf, Vec<usize>>;
type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Starting,
    Running,
    Stopped,
    Resuming,
    Closing,
    Finished,
}

#[derive(Clone, Debug)]
pub(crate) struct Frame {
    pub id: i64,
    pub name: String,
    pub location: Option<(PathBuf, usize, usize)>,
}

#[derive(Clone, Copy)]
enum Request {
    Initialize,
    Launch,
    Breakpoints,
    Configured,
    Threads(u64),
    Stack(u64),
    Scopes(u64),
    Variables(u64, usize),
    Resume,
    Pause,
    Disconnect,
}

#[derive(Default)]
pub(crate) struct Update {
    pub redraw: bool,
    pub jump: Option<Frame>,
    pub output: Vec<String>,
}

pub(crate) struct Session {
    transport: Transport,
    seq: i64,
    pending: HashMap<i64, (Request, Instant)>,
    initialized: bool,
    configuration_done: bool,
    supports_configuration_done: bool,
    launch_args: Option<Json>,
    start_time: Instant,
    closing: Option<Instant>,
    breakpoints: Breakpoints,
    pause_requested: bool,
    thread: Option<i64>,
    epoch: u64,
    locals_epoch: u64,
    pub state: State,
    pub status: String,
    pub frames: Vec<Frame>,
    pub selected: usize,
    pub locals: Vec<(String, Vec<String>)>,
}

impl Session {
    pub fn start(adapter: &str, executable: &Path, dir: &Path, args: &[String]) -> Result<Self> {
        let transport = Transport::spawn(adapter, dir)?;
        Self::connect(transport, executable, dir, args)
    }

    fn connect(transport: Transport, executable: &Path, dir: &Path, args: &[String]) -> Result<Self> {
        let mut session = Self {
            transport,
            seq: 0,
            pending: HashMap::new(),
            initialized: false,
            configuration_done: false,
            supports_configuration_done: false,
            launch_args: Some(Json::obj(vec![
                ("program", path(executable)),
                ("cwd", path(dir)),
                ("args", Json::Arr(args.iter().map(|arg| Json::s(arg)).collect())),
                ("stopOnEntry", Json::Bool(false)),
                ("runInTerminal", Json::Bool(false)),
            ])),
            start_time: Instant::now(),
            closing: None,
            breakpoints: BTreeMap::new(),
            pause_requested: false,
            thread: None,
            epoch: 0,
            locals_epoch: 0,
            state: State::Starting,
            status: tr("Запуск адаптера…", "Starting adapter…").into(),
            frames: Vec::new(),
            selected: 0,
            locals: Vec::new(),
        };
        session.request(
            "initialize",
            Json::obj(vec![
                ("adapterID", Json::s("lldb-dap")),
                ("clientID", Json::s("ride")),
                ("pathFormat", Json::s("path")),
                ("linesStartAt1", Json::Bool(true)),
                ("columnsStartAt1", Json::Bool(true)),
                ("supportsVariableType", Json::Bool(true)),
                ("supportsRunInTerminalRequest", Json::Bool(false)),
            ]),
            Request::Initialize,
        )?;
        Ok(session)
    }

    fn request(&mut self, command: &str, args: Json, kind: Request) -> Result<()> {
        self.seq += 1;
        self.transport.send(Json::obj(vec![
            ("seq", Json::i(self.seq)),
            ("type", Json::s("request")),
            ("command", Json::s(command)),
            ("arguments", args),
        ]))?;
        self.pending.insert(self.seq, (kind, Instant::now()));
        Ok(())
    }

    pub fn poll(&mut self, points: &[(PathBuf, usize)]) -> Result<Update> {
        let mut update = Update::default();
        // Ограничиваем обработку сообщений одним циклом простоя: адаптер может
        // непрерывно присылать stdout, а интерфейс должен оставаться отзывчивым.
        let limit = Instant::now() + Duration::from_millis(3);
        for _ in 0..128 {
            match self.transport.next() {
                Some(Input::Message(message)) => self.receive(&message, &mut update)?,
                Some(Input::Stderr(line)) => update.output.push(line),
                Some(Input::Closed(error)) => {
                    if self.state == State::Closing {
                        self.finish(tr("Сессия завершена", "Session ended"), &mut update);
                    } else if self.state != State::Finished {
                        return Err(error);
                    }
                }
                None => break,
            }
            if self.state == State::Finished || Instant::now() >= limit {
                break;
            }
        }
        if self.state == State::Finished {
            return Ok(update);
        }
        if self.closing.is_some_and(|start| start.elapsed() >= STOP_TIMEOUT) {
            self.finish(tr("Сессия остановлена", "Session stopped"), &mut update);
        } else if self.state != State::Closing {
            if self.state == State::Starting && self.start_time.elapsed() >= REQUEST_TIMEOUT
                || self.pending.values().any(|(kind, sent)| self.current(*kind) && sent.elapsed() >= REQUEST_TIMEOUT)
            {
                return Err(tr("Адаптер DAP не ответил вовремя.", "DAP adapter timed out.").into());
            }
            if self.initialized {
                if !self.pending.values().any(|(kind, _)| matches!(kind, Request::Breakpoints)) {
                    self.sync_breakpoints(points)?;
                }
                if !self.configuration_done && !self.pending.values().any(|(kind, _)| matches!(kind, Request::Breakpoints)) {
                    self.configuration_done = true;
                    if self.supports_configuration_done {
                        self.request("configurationDone", Json::Null, Request::Configured)?;
                    }
                }
            }
        }
        Ok(update)
    }

    fn sync_breakpoints(&mut self, points: &[(PathBuf, usize)]) -> Result<()> {
        let mut desired: Breakpoints = BTreeMap::new();
        for (path, line) in points {
            desired.entry(path.clone()).or_default().push(*line);
        }
        for lines in desired.values_mut() {
            lines.sort_unstable();
            lines.dedup();
        }
        // Пачка ограничена, чтобы остановка или пауза адаптера не превращались
        // в очередь из сотен запросов setBreakpoints за один цикл интерфейса.
        let paths: Vec<_> = desired.keys().chain(self.breakpoints.keys().filter(|p| !desired.contains_key(*p))).cloned().collect();
        let mut sent = 0;
        for file in paths {
            let lines = desired.get(&file).map_or(&[][..], Vec::as_slice);
            if self.breakpoints.get(&file).map_or(&[][..], Vec::as_slice) == lines {
                continue;
            }
            self.request(
                "setBreakpoints",
                Json::obj(vec![
                    ("source", Json::obj(vec![("path", path(&file))])),
                    ("breakpoints", Json::Arr(lines.iter().map(|&line| Json::obj(vec![("line", Json::i(line as i64))])).collect())),
                ]),
                Request::Breakpoints,
            )?;
            if lines.is_empty() {
                self.breakpoints.remove(&file);
            } else {
                self.breakpoints.insert(file, lines.to_vec());
            }
            sent += 1;
            if sent == 32 {
                break;
            }
        }
        Ok(())
    }

    fn receive(&mut self, message: &Json, update: &mut Update) -> Result<()> {
        match message.str("type").as_str() {
            "response" => {
                let Some((kind, _)) = self.pending.remove(&message.int("request_seq", -1)) else {
                    return Ok(());
                };
                if !self.current(kind) {
                    return Ok(());
                }
                if !message.bool("success", false) {
                    let command = message.str("command");
                    let detail = message.str("message");
                    match kind {
                        Request::Breakpoints
                        | Request::Threads(_)
                        | Request::Stack(_)
                        | Request::Scopes(_)
                        | Request::Variables(..)
                        | Request::Resume
                        | Request::Pause => {
                            if matches!(kind, Request::Resume) {
                                self.state = State::Stopped;
                            }
                            if matches!(kind, Request::Pause) {
                                self.pause_requested = false;
                            }
                            self.status = format!("{command}: {detail}");
                            update.redraw = true;
                        }
                        Request::Disconnect => self.finish(tr("Сессия остановлена", "Session stopped"), update),
                        _ => return Err(format!("DAP {command}: {detail}")),
                    }
                } else {
                    self.response(kind, message.get("body").unwrap_or(&Json::Null), update)?;
                }
            }
            "event" => self.event(&message.str("event"), message.get("body").unwrap_or(&Json::Null), update)?,
            "request" => {
                self.seq += 1;
                self.transport.send(Json::obj(vec![
                    ("seq", Json::i(self.seq)),
                    ("type", Json::s("response")),
                    ("request_seq", Json::i(message.int("seq", 0))),
                    ("command", Json::s(&message.str("command"))),
                    ("success", Json::Bool(false)),
                    ("message", Json::s(tr("Запрос адаптера не поддерживается", "Adapter request is unsupported"))),
                ]))?;
            }
            _ => {}
        }
        Ok(())
    }

    fn current(&self, request: Request) -> bool {
        // Эпохи отсеивают ответы на stack/locals и threads после того, как
        // отладчик остановился заново: иначе старое состояние могло бы перезаписать новую остановку.
        if self.state == State::Closing {
            return matches!(request, Request::Disconnect);
        }
        match request {
            Request::Threads(epoch) | Request::Stack(epoch) => epoch == self.epoch,
            Request::Scopes(epoch) | Request::Variables(epoch, _) => epoch == self.locals_epoch,
            Request::Resume => self.state == State::Resuming,
            _ => true,
        }
    }

    fn response(&mut self, kind: Request, body: &Json, update: &mut Update) -> Result<()> {
        match kind {
            Request::Initialize => {
                self.supports_configuration_done = body.bool("supportsConfigurationDoneRequest", false);
                if let Some(args) = self.launch_args.take() {
                    self.request("launch", args, Request::Launch)?;
                }
            }
            Request::Launch if self.state == State::Starting => {
                self.state = State::Running;
                self.status = tr("Программа выполняется", "Program running").into();
                update.redraw = true;
            }
            Request::Breakpoints => {
                for point in body.arr("breakpoints").iter().filter(|p| !p.bool("verified", false)) {
                    let message = point.str("message");
                    if !message.is_empty() {
                        update.output.push(crate::ui_format!("Точка останова: {message}", "Breakpoint: {message}"));
                    }
                }
            }
            Request::Threads(_) => {
                self.thread = body.arr("threads").first().and_then(|t| t.get("id")?.as_i64());
                if self.state == State::Stopped {
                    self.load_stack()?;
                }
            }
            Request::Stack(_) => {
                self.frames = body
                    .arr("stackFrames")
                    .iter()
                    .filter_map(|f| {
                        let id = f.get("id")?.as_i64()?;
                        let location = f.get("source").and_then(|source| {
                            let file = source.get("path")?.as_str().filter(|s| !s.is_empty())?;
                            let line = usize::try_from(f.int("line", 0)).ok().filter(|n| *n > 0)?;
                            Some((PathBuf::from(file), line, f.int("column", 1).max(1) as usize))
                        });
                        Some(Frame { id, name: f.str("name"), location })
                    })
                    .collect();
                if let Some(frame) = self.frames.first().cloned() {
                    update.jump = Some(frame);
                    self.select_frame(0)?;
                }
                update.redraw = true;
            }
            Request::Scopes(epoch) => {
                for scope in body.arr("scopes").iter().filter(|scope| {
                    let hint = scope.str("presentationHint");
                    let name = scope.str("name");
                    hint == "locals" || hint == "arguments" || matches!(name.as_str(), "Locals" | "Arguments")
                }) {
                    let reference = scope.int("variablesReference", 0);
                    if reference <= 0 {
                        continue;
                    }
                    let index = self.locals.len();
                    self.locals.push((scope.str("name"), Vec::new()));
                    self.request("variables", Json::obj(vec![("variablesReference", Json::i(reference))]), Request::Variables(epoch, index))?;
                }
                update.redraw = true;
            }
            Request::Variables(_, index) => {
                if let Some((_, values)) = self.locals.get_mut(index) {
                    *values = body
                        .arr("variables")
                        .iter()
                        .map(|var| {
                            let name = safe_text(&var.str("name"));
                            let value = safe_text(&var.str("value"));
                            let ty = safe_text(&var.str("type"));
                            if ty.is_empty() {
                                format!("{name} = {value}")
                            } else {
                                format!("{name}: {ty} = {value}")
                            }
                        })
                        .collect();
                }
                update.redraw = true;
            }
            Request::Resume => self.running(update),
            Request::Pause => {}
            Request::Disconnect => self.finish(tr("Сессия завершена", "Session ended"), update),
            _ => {}
        }
        Ok(())
    }

    fn event(&mut self, event: &str, body: &Json, update: &mut Update) -> Result<()> {
        if event == "output" {
            if let Some(output) = body.get("output").and_then(Json::as_str) {
                update.output.push(output.into());
            }
            return Ok(());
        }
        if event == "terminated" && self.state != State::Closing {
            self.stop()?;
            update.redraw = true;
        }
        if self.state == State::Closing {
            return Ok(());
        }
        match event {
            "initialized" => self.initialized = true,
            "stopped" => {
                self.invalidate();
                self.state = State::Stopped;
                self.thread = body.get("threadId").and_then(Json::as_i64).filter(|id| *id > 0);
                self.status = crate::ui_format!("Остановлено: {}", "Stopped: {}", body.str("reason"));
                if self.thread.is_some() {
                    self.load_stack()?;
                } else {
                    self.request("threads", Json::Null, Request::Threads(self.epoch))?;
                }
                update.redraw = true;
            }
            "continued" if matches!(self.state, State::Stopped | State::Resuming) => self.running(update),
            "exited" => {
                update.output.push(crate::ui_format!("Код завершения программы: {}", "Program exit code: {}", body.int("exitCode", 0)));
            }
            _ => {}
        }
        Ok(())
    }

    fn load_stack(&mut self) -> Result<()> {
        let Some(thread) = self.thread else { return Ok(()) };
        self.request(
            "stackTrace",
            Json::obj(vec![("threadId", Json::i(thread)), ("startFrame", Json::i(0)), ("levels", Json::i(100))]),
            Request::Stack(self.epoch),
        )
    }

    pub fn select_frame(&mut self, index: usize) -> Result<()> {
        let Some(frame) = self.frames.get(index).filter(|_| self.state == State::Stopped) else {
            return Ok(());
        };
        let id = frame.id;
        self.selected = index;
        self.locals.clear();
        self.locals_epoch += 1;
        self.request("scopes", Json::obj(vec![("frameId", Json::i(id))]), Request::Scopes(self.locals_epoch))
    }

    pub fn can_step(&self) -> bool {
        self.state == State::Stopped && self.thread.is_some()
    }

    pub fn can_pause(&self) -> bool {
        self.state == State::Running && !self.pause_requested
    }

    pub fn resume(&mut self, command: &str) -> Result<()> {
        if let Some(thread) = self.thread.filter(|_| self.can_step()) {
            self.request(command, Json::obj(vec![("threadId", Json::i(thread))]), Request::Resume)?;
            self.state = State::Resuming;
            self.status = tr("Продолжение выполнения…", "Continuing…").into();
        }
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        if self.can_pause() {
            // LLDB приостанавливает весь процесс, даже до первой остановки потока.
            self.request("pause", Json::obj(vec![("threadId", Json::i(self.thread.unwrap_or(0)))]), Request::Pause)?;
            self.pause_requested = true;
        }
        Ok(())
    }

    pub fn stop(&mut self) -> Result<()> {
        if !matches!(self.state, State::Closing | State::Finished) {
            self.request("disconnect", Json::obj(vec![("terminateDebuggee", Json::Bool(true))]), Request::Disconnect)?;
            self.state = State::Closing;
            self.closing = Some(Instant::now());
            self.status = tr("Завершение сессии…", "Ending session…").into();
            self.invalidate();
        }
        Ok(())
    }

    pub fn shutdown(mut self) {
        let start = Instant::now();
        if self.stop().is_ok() {
            while self.state != State::Finished && start.elapsed() < STOP_TIMEOUT {
                if self.poll(&[]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.transport.stop_and_wait();
    }

    fn invalidate(&mut self) {
        self.epoch += 1;
        self.locals_epoch += 1;
        self.frames.clear();
        self.locals.clear();
        self.selected = 0;
        self.pause_requested = false;
        self.pending.retain(|_, (kind, _)| {
            !matches!(kind, Request::Threads(_) | Request::Stack(_) | Request::Scopes(_) | Request::Variables(..) | Request::Pause | Request::Resume)
        });
    }

    fn running(&mut self, update: &mut Update) {
        self.invalidate();
        self.state = State::Running;
        self.status = tr("Программа выполняется", "Program running").into();
        update.jump = None;
        update.redraw = true;
    }

    fn finish(&mut self, status: &str, update: &mut Update) {
        self.invalidate();
        self.state = State::Finished;
        self.status = status.into();
        update.jump = None;
        update.redraw = true;
    }
}

fn path(path: &Path) -> Json {
    Json::s(&crate::model::cargo_path(&path.to_string_lossy()))
}

pub(crate) fn safe_text(text: &str) -> String {
    text.chars().take(2000).map(|c| if c.is_control() { ' ' } else { c }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, SyncSender};

    struct Adapter {
        requests: Receiver<String>,
        replies: SyncSender<Input>,
    }

    impl Adapter {
        fn request(&self, action: &str) -> Json {
            let request = crate::json::parse(&self.requests.try_recv().expect(action)).unwrap();
            assert_eq!(request.str("command"), action);
            request
        }

        fn reply(&self, request: &Json, body: Json) {
            self.send(Json::obj(vec![
                ("type", Json::s("response")),
                ("request_seq", Json::i(request.int("seq", -1))),
                ("success", Json::Bool(true)),
                ("body", body),
            ]));
        }

        fn event(&self, name: &str, body: Json) {
            self.send(Json::obj(vec![("type", Json::s("event")), ("event", Json::s(name)), ("body", body)]));
        }

        fn send(&self, json: Json) {
            self.replies.send(Input::Message(json)).unwrap();
        }
    }

    fn session() -> (Session, Adapter) {
        let (transport, requests, replies) = Transport::mock();
        (Session::connect(transport, Path::new("program"), Path::new("."), &["one arg".into()]).unwrap(), Adapter { requests, replies })
    }

    fn args(request: &Json) -> &Json {
        request.get("arguments").unwrap()
    }

    fn stack(id: i64, line: i64) -> Json {
        Json::obj(vec![(
            "stackFrames",
            Json::Arr(vec![
                Json::obj(vec![
                    ("id", Json::i(id)),
                    ("name", Json::s("leaf")),
                    ("line", Json::i(line)),
                    ("source", Json::obj(vec![("path", Json::s("src/main.rs"))])),
                ]),
                Json::obj(vec![("id", Json::i(id + 1)), ("name", Json::s("caller"))]),
            ]),
        )])
    }

    #[test]
    fn dap_configures_breakpoints_and_inspects_current_frame_after_steps() {
        let (mut client, adapter) = session();
        let init = adapter.request("initialize");
        adapter.reply(&init, Json::obj(vec![("supportsConfigurationDoneRequest", Json::Bool(true))]));
        let points = [(PathBuf::from("src/main.rs"), 8)];
        client.poll(&points).unwrap();
        let launch = adapter.request("launch");
        assert_eq!(args(&launch).strings("args"), ["one arg"]);
        adapter.event("initialized", Json::Null);
        client.poll(&points).unwrap();
        let breakpoints = adapter.request("setBreakpoints");
        assert_eq!(args(&breakpoints).arr("breakpoints")[0].int("line", 0), 8);
        assert!(adapter.requests.try_recv().is_err(), "wait for breakpoint acknowledgement");
        adapter.reply(&breakpoints, Json::Null);
        client.poll(&points).unwrap();
        adapter.reply(&adapter.request("configurationDone"), Json::Null);
        adapter.reply(&launch, Json::Null);
        adapter.event("stopped", Json::obj(vec![("threadId", Json::i(5)), ("reason", Json::s("breakpoint"))]));
        client.poll(&points).unwrap();
        let frames = adapter.request("stackTrace");
        assert_eq!(args(&frames).int("threadId", 0), 5);
        adapter.reply(&frames, stack(42, 8));
        let update = client.poll(&points).unwrap();
        assert_eq!(update.jump.unwrap().location.unwrap().1, 8);
        let abandoned = adapter.request("scopes");
        client.select_frame(1).unwrap();
        let scopes = adapter.request("scopes");
        assert_eq!(args(&scopes).int("frameId", 0), 43);
        let locals = Json::obj(vec![(
            "scopes",
            Json::Arr(vec![
                Json::obj(vec![("name", Json::s("Locals")), ("variablesReference", Json::i(7))]),
                Json::obj(vec![("name", Json::s("Registers")), ("variablesReference", Json::i(8))]),
            ]),
        )]);
        adapter.reply(&scopes, locals.clone());
        adapter.reply(&abandoned, locals);
        client.poll(&points).unwrap();
        let variables = adapter.request("variables");
        assert_eq!(args(&variables).int("variablesReference", 0), 7);
        assert!(adapter.requests.try_recv().is_err(), "ignore stale scopes and registers");
        adapter.reply(
            &variables,
            Json::obj(vec![(
                "variables",
                Json::Arr(vec![Json::obj(vec![("name", Json::s("x")), ("type", Json::s("u32")), ("value", Json::s("41"))])]),
            )]),
        );
        client.poll(&points).unwrap();
        assert_eq!(client.locals[0].1, ["x: u32 = 41"]);

        client.resume("next").unwrap();
        let step = adapter.request("next");
        assert_eq!(args(&step).int("threadId", 0), 5);
        adapter.event("stopped", Json::obj(vec![("threadId", Json::i(5)), ("reason", Json::s("step"))]));
        adapter.reply(&step, Json::Null);
        client.poll(&[]).unwrap();
        assert!(client.can_step(), "a late step response must not resume a new stop");
        let frames = adapter.request("stackTrace");
        let cleared = adapter.request("setBreakpoints");
        assert!(args(&cleared).arr("breakpoints").is_empty());
        adapter.reply(&frames, stack(52, 9));
        adapter.reply(&cleared, Json::Null);
        assert_eq!(client.poll(&[]).unwrap().jump.unwrap().location.unwrap().1, 9);

        client.stop().unwrap();
        let _ = adapter.request("scopes");
        let stop = adapter.request("disconnect");
        assert!(args(&stop).bool("terminateDebuggee", false));
        adapter.reply(&stop, Json::Null);
        client.poll(&[]).unwrap();
        assert!(client.state == State::Finished);
    }

    #[test]
    fn dap_debug_panes_keep_independent_positions_at_80x24() {
        tvision::locale::set_language(tvision::locale::Language::Ru);
        use crate::{
            dialogs::{self, Config},
            ide::{self, Ide},
            toolwins::DebugWindow,
        };
        use tvision::{platform::HeadlessBackend, *};

        let mut backend = HeadlessBackend::new(80, 24);
        backend.esc_budget = 0;
        let mut app = Program::new(Box::new(backend), Some(ide::menu_bar()), Some(ide::status_line()));
        let mut ide = Ide::new(Config { language: tvision::locale::Language::Ru, lsp_enabled: false, ..Config::default() }, true);
        let (mut client, _adapter) = session();
        client.state = State::Stopped;
        client.frames = (0..45).map(|id| super::Frame { id, name: format!("frame_{id:02}"), location: None }).collect();
        client.locals = vec![("Locals".into(), (0..40).map(|index| format!("variable_{index:02} = {index}")).collect())];

        let mut window = DebugWindow::new(app.desktop().group.vs.extent());
        window.update("Остановлено", Some(&client));
        let id = dialogs::insert(&mut app, window);
        let send = |app: &mut Program, ide: &mut Ide, key: KeyEvent| {
            app.put_event(Event::KeyDown(key));
            app.pump(ide);
            app.redraw();
        };
        let position = |app: &Program, locals: bool| {
            let window = app.find::<DebugWindow>(id).unwrap();
            let list = window.win.group.find::<ListBox>(if locals { window.locals_id } else { window.list_id }).unwrap();
            (list.focused, list.top_item)
        };
        let end = KeyEvent::new(Key::End, Mods::CTRL);
        send(&mut app, &mut ide, end);
        let stack = position(&app, false);
        assert!(stack.0 == 44 && stack.1 > 0, "{stack:?}");
        assert!(app.screen_text().contains("Остановлено"));
        assert!(!app.screen_text().contains("variable_00"));

        send(&mut app, &mut ide, kb::key(Key::Tab));
        assert!(app.screen_text().contains("[Переменные]"));
        assert!(app.screen_text().contains("variable_00"));
        assert!(!app.screen_text().contains("frame_44"));
        assert!(app.find::<DebugWindow>(id).unwrap().selected_frame().is_none());
        send(&mut app, &mut ide, end);
        let locals = position(&app, true);
        assert!(locals.0 == 40 && locals.1 > 0, "{locals:?}");
        send(&mut app, &mut ide, kb::key(Key::BackTab));
        assert!(app.screen_text().contains("[Стек]"));
        assert_eq!(position(&app, false), stack);
        send(&mut app, &mut ide, kb::key(Key::Tab));
        assert_eq!(position(&app, true), locals);

        client.state = State::Running;
        app.find_mut::<DebugWindow>(id).unwrap().update(tr("Программа выполняется", "Program running"), Some(&client));
        app.redraw();
        assert!(!app.screen_text().contains("variable_"));
        send(&mut app, &mut ide, kb::key(Key::Tab));
        assert!(!app.screen_text().contains("frame_"));
    }

    #[test]
    fn dap_reports_adapter_timeout_and_bounds_shutdown() {
    tvision::locale::set_language(tvision::locale::Language::Ru);
        let (mut client, adapter) = session();
        let _ = adapter.request("initialize");
        client.start_time -= REQUEST_TIMEOUT;
        assert!(client.poll(&[]).err().unwrap().contains("не ответил"));
        client.stop().unwrap();
        let _ = adapter.request("disconnect");
        client.closing = Some(Instant::now() - STOP_TIMEOUT);
        client.poll(&[]).unwrap();
        assert!(client.state == State::Finished);
    }
}
