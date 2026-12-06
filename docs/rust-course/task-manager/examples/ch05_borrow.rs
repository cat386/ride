enum Status {
    Open,
    Done,
}

struct Task {
    id: u64,
    title: String,
    status: Status,
}

fn add(tasks: &mut Vec<Task>, id: u64, title: &str) {
    tasks.push(Task { id, title: title.to_owned(), status: Status::Open });
}

fn complete(task: &mut Task) {
    task.status = Status::Done;
}

fn show(tasks: &[Task]) {
    for task in tasks {
        let mark = match task.status {
            Status::Open => ' ',
            Status::Done => 'x',
        };
        println!("[{mark}] {}. {}", task.id, task.title);
    }
}

fn main() {
    let mut tasks = Vec::new();
    let title = String::from("Изучить заимствования");
    add(&mut tasks, 1, &title);
    add(&mut tasks, 2, "Написать тесты");
    complete(&mut tasks[0]);
    show(&tasks);
    println!("Исходное название: {title}");
}
