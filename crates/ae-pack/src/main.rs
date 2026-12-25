//! `ae-pack OUT NAME=DIR...`: writes the files under each DIR into the archive OUT as
//! `NAME/<path>` (scripts/stage-port.sh uses it for `game.tar`), then opens it again to check it.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, roots)) = args.split_first() else {
        eprintln!("usage: ae-pack OUT NAME=DIR...");
        return ExitCode::from(2);
    };
    let mut pairs = Vec::new();
    for root in roots {
        let Some((name, dir)) = root.split_once('=') else {
            eprintln!("ae-pack: {root}: expected NAME=DIR");
            return ExitCode::from(2);
        };
        pairs.push((name, Path::new(dir)));
    }
    if pairs.is_empty() {
        eprintln!("usage: ae-pack OUT NAME=DIR...");
        return ExitCode::from(2);
    }
    let out = Path::new(out);
    let result = ae_pack::write(out, &pairs).and_then(|count| {
        let pack = ae_pack::Pack::open(out)?;
        if pack.len() != count {
            return Err(std::io::Error::other(format!("wrote {count} files but the archive lists {}", pack.len())));
        }
        Ok(count)
    });
    match result {
        Ok(count) => {
            println!("{}: {count} files", out.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ae-pack: {error}");
            ExitCode::FAILURE
        }
    }
}
