//! Сборка cargo, вывод в сообщения, пометки в редакторе и окно проблем.

mod breakpoints;
mod imports;
mod job;
mod marks;
mod options;
mod problems;
mod testing;
pub(super) use job::Launch;
