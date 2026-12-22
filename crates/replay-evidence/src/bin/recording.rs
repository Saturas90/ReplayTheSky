//! Replay one explicit recording. No workspace, broker or live clock.
#![forbid(unsafe_code)]

use replay_evidence::adapters::recording::{MAX_BYTES, compare, replay};
use std::{
    env,
    fs::File,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "recording <local-file.json> [inclusive-RFC3339-cutoff]
recording --compare <recording.json> <polling.json> [inclusive-RFC3339-cutoff]
Example from the repository root
  recording fixtures/recording-synthetic.json 2025-01-02T03:04:05Z
  recording --compare fixtures/recording-synthetic.json fixtures/polling-synthetic.json
Use receivedAt in strict-received mode or scheduledAt in synthetic-strict-received mode.
Each record has a GCN topic and the exact message as a UTF-8 payload string,
or an explicit disconnect or reconnect event. Offsets require a partition.
A local archive receipt only establishes availability at retrieval.
Polls record requestedAt, topic, scope and an optional result on the same clock.
Signed TAI nanoseconds measure archive minus recorded receipt for matching editions.
These bounded histories cannot establish completeness.";
const READ: &str = "Cannot read local recording";

fn read(path: &Path) -> Result<Vec<u8>, &'static str> {
    if !path.is_file() {
        return Err(READ);
    }
    let mut bytes = vec![];
    File::open(path)
        .map_err(|_| READ)?
        .take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| READ)?;
    Ok(bytes)
}

fn run() -> Result<(), &'static str> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if matches!(args.as_slice(), [flag] if flag == "--help") {
        return writeln!(io::stdout(), "{USAGE}").map_err(|_| "Cannot write usage");
    }
    let (path, archive, end) = match args.as_slice() {
        [flag, path, archive, rest @ ..] if flag == "--compare" && rest.len() <= 1 => {
            (path, Some(archive), rest.first())
        }
        [path, rest @ ..] if path != "--compare" && rest.len() <= 1 => (path, None, rest.first()),
        _ => return Err(USAGE),
    };
    let cutoff = end
        .map(|s| s.to_str().ok_or("Invalid cutoff"))
        .transpose()?;
    let bytes = read(Path::new(path))?;
    let mut output = if let Some(path) = archive {
        compare(&bytes, &read(Path::new(path))?, cutoff)?
    } else {
        replay(&bytes, cutoff)?
    };
    output.push(b'\n');
    io::stdout()
        .write_all(&output)
        .map_err(|_| "Cannot write replay")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            let _ = writeln!(io::stderr(), "{reason}");
            ExitCode::FAILURE
        }
    }
}
