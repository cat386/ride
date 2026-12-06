use crate::tasks::{Status, Task};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

pub trait TaskStore {
    fn load(&self) -> io::Result<Vec<Task>>;
    fn save(&mut self, tasks: &[Task]) -> io::Result<()>;
}

pub struct FileStore(pub PathBuf);

impl TaskStore for FileStore {
    fn load(&self) -> io::Result<Vec<Task>> {
        let text = match fs::read_to_string(&self.0) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        decode(&text)
    }

    fn save(&mut self, tasks: &[Task]) -> io::Result<()> {
        let mut name = self.0.as_os_str().to_owned();
        name.push(".tmp");
        let temp = PathBuf::from(name);
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let written = file.write_all(encode(tasks).as_bytes()).and_then(|()| file.sync_all());
        drop(file);
        let result = written.and_then(|()| fs::rename(&temp, &self.0));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

fn encode(tasks: &[Task]) -> String {
    let mut text = String::new();
    for task in tasks {
        let done = u8::from(task.status() == Status::Done);
        text.push_str(&format!("{}\t{done}\t{}\n", task.id(), task.title()));
    }
    text
}

fn decode(text: &str) -> io::Result<Vec<Task>> {
    let mut tasks: Vec<Task> = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, format!("Повреждённая запись в строке {}", index + 1));
        let mut fields = line.split('\t');
        let id: u64 = fields.next().ok_or_else(invalid)?.parse().map_err(|_| invalid())?;
        let status = match fields.next() {
            Some("0") => Status::Open,
            Some("1") => Status::Done,
            _ => return Err(invalid()),
        };
        let title = fields.next().ok_or_else(invalid)?;
        if id == 0 || fields.next().is_some() || tasks.iter().any(|task| task.id() == id) {
            return Err(invalid());
        }
        tasks.push(Task::new(id, title, status).map_err(|_| invalid())?);
    }
    Ok(tasks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{add, toggle};

    #[test]
    fn text_round_trip_and_bad_rows() {
        let mut tasks = Vec::new();
        let id = add(&mut tasks, "Купить хлеб").unwrap();
        toggle(&mut tasks, id).unwrap();
        assert_eq!(decode(&encode(&tasks)).unwrap(), tasks);
        assert!(decode("1\t2\tОшибка").is_err());
        assert!(decode("1\t0\tПервая\n1\t1\tВторая").is_err());
    }
}
