use std::path::Path;

use ae2_runtime::{verify_reference_midlet, Runtime};
use ae2_view::View;
use primitive_app::{HEIGHT, WIDTH};

fn open(directory: &Path) -> Result<View, String> {
    let java = directory.join("runtime/jre/bin/java");
    let emulator = directory.join("runtime/freej2me-lr.jar");
    let game = directory.join("game/AE2-en.jar");
    let state = directory.join("state");
    for (file, label) in [
        (&java, "runtime/jre/bin/java"),
        (&emulator, "runtime/freej2me-lr.jar"),
        (&game, "game/AE2-en.jar"),
    ] {
        if !file.is_file() {
            return Err(format!("Add {label} to the app folder, then reopen."));
        }
    }
    verify_reference_midlet(&game).map_err(|error| format!("Check game/AE2-en.jar. {error}"))?;
    let runtime = Runtime::start(&java, &emulator, &state, &game)
        .map_err(|error| format!("Java ME startup failed. {error}"))?;
    let capture_path = directory
        .join("capture-frames")
        .is_file()
        .then(|| directory.join("capture.ppm"));
    Ok(View::new(runtime, WIDTH, HEIGHT, capture_path))
}

fn main() -> Result<(), String> {
    let directory = Path::new("/mnt/us/ancient-empires-fan");
    let view = open(directory).unwrap_or_else(|error| View::unavailable(error, WIDTH, HEIGHT));
    primitive_app::run(view, directory)
}
