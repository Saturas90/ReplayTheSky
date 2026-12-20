//! Offline check for the two pinned IRSA quadrant archives in Case A.
#![forbid(unsafe_code)]

use replay_evidence::adapters::case_a::irsa;
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).is_some() {
        return Err("this offline check takes no arguments".into());
    }
    let folder = irsa::write_report()?;
    writeln!(
        std::io::stdout().lock(),
        "Verified both IRSA trios in {folder}"
    )?;
    Ok(())
}
