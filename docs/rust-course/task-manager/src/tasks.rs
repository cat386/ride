use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Open,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    id: u64,
    title: String,
    status: Status,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TaskError {
    InvalidTitle,
    NoIds,
    NotFound(u64),
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTitle => write!(f, "Введите название без управляющих символов"),
            Self::NoIds => write!(f, "Закончились номера задач"),
            Self::NotFound(id) => write!(f, "Задача №{id} не найдена"),
        }
    }
}

impl std::error::Error for TaskError {}

impl Task {
    pub(crate) fn new(id: u64, title: &str, status: Status) -> Result<Self, TaskError> {
        let title = title.trim();
        if title.is_empty() || title.chars().any(char::is_control) {
            return Err(TaskError::InvalidTitle);
        }
        Ok(Self { id, title: title.to_owned(), status })
    }

    pub fn id(&self) -> u64 {
        self.id
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn status(&self) -> Status {
        self.status
    }

    pub fn line(&self) -> String {
        let mark = match self.status {
            Status::Open => ' ',
            Status::Done => 'x',
        };
        format!("[{mark}] {}. {}", self.id, self.title)
    }
}

pub fn add(tasks: &mut Vec<Task>, title: &str) -> Result<u64, TaskError> {
    let last_id = tasks.iter().map(Task::id).max().unwrap_or(0);
    let id = last_id.checked_add(1).ok_or(TaskError::NoIds)?;
    tasks.push(Task::new(id, title, Status::Open)?);
    Ok(id)
}

pub fn toggle(tasks: &mut [Task], id: u64) -> Result<(), TaskError> {
    let task = tasks.iter_mut().find(|task| task.id == id).ok_or(TaskError::NotFound(id))?;
    task.status = match task.status {
        Status::Open => Status::Done,
        Status::Done => Status::Open,
    };
    Ok(())
}

pub fn delete(tasks: &mut Vec<Task>, id: u64) -> Result<(), TaskError> {
    let index = tasks.iter().position(|task| task.id == id).ok_or(TaskError::NotFound(id))?;
    tasks.remove(index);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_title_is_rejected() {
        let mut tasks = Vec::new();
        assert_eq!(add(&mut tasks, "   "), Err(TaskError::InvalidTitle));
        assert!(tasks.is_empty());
    }
}
