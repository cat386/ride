//! Текст справки (`help.txt`, формат tvhc), встроенный в программу при сборке.

/// Текст справки (формат tvhc), встроен в программу.
pub const HELP_SOURCE: &str = include_str!("../help.txt");
