use std::io::Write;
use std::path::Path;

use ae1_render::Game;
use primitive_app::{HEIGHT, WIDTH};

const DIR: &str = "/mnt/us/ancient-empires-1";
const LOG: &str = "/mnt/us/ancient-empires-1/log-port.txt";

fn log(line: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let _ = writeln!(f, "[ae1] {line}");
    }
}

fn main() -> Result<(), String> {
    log(&format!("start v{} {}x{}", env!("CARGO_PKG_VERSION"), WIDTH, HEIGHT));
    std::panic::set_hook(Box::new(|info| log(&format!("panic: {info}"))));
    let directory = Path::new(DIR);
    let result = primitive_app::run(Game::new(directory, WIDTH, HEIGHT), directory);
    match &result {
        Ok(()) => log("exit"),
        Err(e) => log(&format!("error: {e}")),
    }
    result
}
