enum Status {
    Open,
    Done,
}

struct Task {
    id: u64,
    title: String,
    status: Status,
}

impl Task {
    fn line(&self) -> String {
        let mark = match self.status {
            Status::Open => ' ',
            Status::Done => 'x',
        };
        format!("[{mark}] {}. {}", self.id, self.title)
    }
}

fn main() {
    let tasks = vec![
        Task { id: 1, title: String::from("Установить Rust"), status: Status::Done },
        Task { id: 2, title: String::from("Запустить первую программу"), status: Status::Open },
    ];
    for task in &tasks {
        println!("{}", task.line());
    }
}
