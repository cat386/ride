use super::*;

/// stdout и stderr читаются построчно (UTF-8, как пишут cargo и rustc),
/// «\r\n» на конце строки отбрасывается, код завершения доходит.
/// На Windows — латиница: встроенный `echo` у cmd пишет в канал в
/// кодировке консоли (CP866), а не в UTF-8, — это особенность cmd, не среды.
#[test]
fn captures_output() {
    let (prog, args, out, err): (&str, Vec<&str>, &str, &str) = if cfg!(windows) {
        ("cmd", vec!["/C", "echo hello&& echo oops 1>&2&& exit 3"], "hello", "oops")
    } else {
        ("sh", vec!["-c", "echo привет; echo ошибка >&2; exit 3"], "привет", "ошибка")
    };
    let mut j = Job::start(Path::new("."), prog, &args, "тест", After::Nothing).unwrap();
    let all = j.wait_all(Duration::from_secs(10));
    assert!(all.contains(&JobMsg::Line(out.into())), "{:?}", all);
    assert!(all.iter().any(|m| matches!(m, JobMsg::Line(s) if s.trim_end() == err)), "{:?}", all);
    assert_eq!(all.last(), Some(&JobMsg::Done(Some(3))), "{:?}", all);
}

#[test]
fn output_does_not_wait_for_a_full_batch_or_stream_close() {
    struct PausedReader {
        first: bool,
        gate: Receiver<()>,
    }

    impl Read for PausedReader {
        fn read(&mut self, dst: &mut [u8]) -> std::io::Result<usize> {
            if self.first {
                self.first = false;
                let text = b"first\r\nsecond\n";
                dst[..text.len()].copy_from_slice(text);
                return Ok(text.len());
            }
            let _ = self.gate.recv();
            Ok(0)
        }
    }

    let (release, gate) = channel();
    let (tx, rx) = channel();
    let reader = pump(PausedReader { first: true, gate }, tx);
    let output = rx.recv_timeout(Duration::from_secs(2));
    let _ = release.send(());
    reader.join().unwrap();
    let JobBatch::Lines(lines) = output.unwrap() else { panic!("ожидались строки") };
    assert_eq!(lines, ["first", "second"]);
}

#[test]
fn reading_part_of_a_batch_preserves_order_and_done() {
    let (send, rx) = channel();
    send.send(JobBatch::Lines(vec!["first".into(), "second".into()])).unwrap();
    send.send(JobBatch::Lines(vec!["third".into()])).unwrap();
    send.send(JobBatch::Done(Some(0))).unwrap();
    let mut job = Job {
        rx,
        lines: Vec::new().into_iter(),
        worker: None,
        what: "test".into(),
        started: Instant::now(),
        after: After::Nothing,
        finished: false,
        cargo_progress: false,
        stopped: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(job.next_message(), Some(JobMsg::Line("first".into())));
    assert!(!job.finished);
    assert_eq!(job.poll(), [JobMsg::Line("second".into()), JobMsg::Line("third".into()), JobMsg::Done(Some(0))]);
    assert!(job.finished);
    assert_eq!(job.next_message(), None);
}

#[test]
fn stops_after_parent_exits_with_inherited_output_open() {
    let exe = std::env::current_exe().unwrap();
    let args = ["--exact", "runner::tests::spawn_output_holder", "--nocapture"];
    let mut job = Job::start(Path::new("."), exe.to_str().unwrap(), &args, "тест", After::Nothing).unwrap();
    let ready = Instant::now();
    let mut saw_holder = false;
    let mut parent_exiting = false;
    while !(saw_holder && parent_exiting) && ready.elapsed() < Duration::from_secs(3) {
        for msg in job.poll() {
            if let JobMsg::Line(line) = msg {
                saw_holder |= line.starts_with("holder ready");
                parent_exiting |= line.starts_with("test result: ok.");
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    job.kill();
    let messages = job.wait_all(Duration::from_secs(2));
    assert!(saw_holder, "дочерний процесс не начал писать в унаследованный канал");
    assert!(parent_exiting, "родитель не закончил работу");
    assert_eq!(messages.last(), Some(&JobMsg::Done(None)), "{messages:?}");
    assert!(job.finished);
}

#[test]
#[allow(clippy::zombie_processes)] // Тесту нужен потомок, переживающий родителя.
fn spawn_output_holder() {
    if !std::env::args().any(|arg| arg == "--exact") {
        return;
    }
    Command::new(std::env::current_exe().unwrap()).args(["--exact", "runner::tests::hold_inherited_output", "--nocapture"]).spawn().unwrap();
    // Уходим раньше потомка. Его stdout остаётся подключён к каналу RIDE.
}

#[test]
fn hold_inherited_output() {
    if std::env::args().any(|arg| arg == "--exact") {
        println!("holder ready");
        std::thread::sleep(Duration::from_secs(8));
    }
}
