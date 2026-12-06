use process_monitor::{OperatingSystem, Source};
use std::io;
fn main() -> io::Result<()> {
    for process in OperatingSystem.snapshot()? {
        println!("{}", process.line());
    }
    Ok(())
}
