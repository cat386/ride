fn main() {
    // Одно наблюдение. В следующих главах данные предоставит ОС.
    let pid: u32 = 42;
    let name = "Редактор";
    let memory_kib: u64 = 12_288;
    println!("PID {pid}  {name}  {} МиБ", memory_kib / 1024);
}
