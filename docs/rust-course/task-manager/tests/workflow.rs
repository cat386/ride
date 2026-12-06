use task_manager::tasks::{Status, TaskError, add, delete, toggle};

#[test]
fn task_lifecycle() {
    let mut tasks = Vec::new();
    let id = add(&mut tasks, "  Купить хлеб  ").unwrap();
    assert_eq!(tasks[0].title(), "Купить хлеб");
    assert_eq!(tasks[0].status(), Status::Open);
    toggle(&mut tasks, id).unwrap();
    assert_eq!(tasks[0].status(), Status::Done);
    delete(&mut tasks, id).unwrap();
    assert_eq!(toggle(&mut tasks, id), Err(TaskError::NotFound(id)));
}
