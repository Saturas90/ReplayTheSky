//! Explicit offline operations on the private local workspace.
#![forbid(unsafe_code)]

use replay_evidence::adapters::sqlite::recovery;
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "Stop all workspace writers and eviction first. Use private local directories.
recovery backup <workspace> <new-generation>
recovery restore <generation> <new-destination>
Both targets must be new. Only snapshot or workspace is complete.
Keep the original store until replay and evidence checks pass.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [help] if help == "--help" => {
            let _ = writeln!(io::stdout(), "{USAGE}");
            return ExitCode::SUCCESS;
        }
        [operation, source, target] if operation == "backup" => {
            recovery::backup(Path::new(source), Path::new(target))
                .map(|()| "Backup verified in snapshot.")
        }
        [operation, source, target] if operation == "restore" => {
            recovery::restore(Path::new(source), Path::new(target))
                .map(|()| "Restored to workspace. Verify replay before switching.")
        }
        _ => {
            let _ = writeln!(io::stderr(), "{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(message) => {
            let _ = writeln!(io::stdout(), "{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            let _ = writeln!(io::stderr(), "Recovery failed. {error}.");
            ExitCode::FAILURE
        }
    }
}
