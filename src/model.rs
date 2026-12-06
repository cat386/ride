//! Модель проекта RIDE.
//!
//! * [`Project`] — каталог проекта Cargo + состояние среды в
//!   `.ride/project.yaml`;
//! * [`BuildOptions`] — параметры cargo;
//! * `cargo` — сведения из `Cargo.toml` (имя пакета, участники workspace).

pub use crate::names::{is_crate_name, is_ident, is_keyword};

mod build_options;
mod cargo;
mod project;

pub use build_options::*;
pub use cargo::*;
pub use project::*;

#[cfg(test)]
mod tests;
