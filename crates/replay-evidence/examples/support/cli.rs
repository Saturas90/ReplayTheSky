use replay_evidence::adapters::snapshot;
use replay_evidence::core::correlation::{Evaluation, evaluate};
use replay_evidence::core::{Delivery, Snapshot};
use serde::Serialize;
use std::io::Write;
const USAGE: &str =
    "usage: replay <UTC cutoff, e.g. 2026-03-22T04:35:00Z> [--two-epochs] [--candidates]";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CandidateReplay<'a> {
    snapshot: &'a Snapshot,
    comparison_geometry: &'static str,
    position_policy: &'static str,
    evaluation: Evaluation<'a>,
}

pub fn run<'a>(
    mut args: impl Iterator<Item = String>,
    schedule: impl FnOnce(bool) -> Vec<Delivery<'a>>,
    mut output: impl Write,
) -> Result<(), Box<dyn std::error::Error>> {
    let cutoff = args.next().ok_or(USAGE)?;
    let mut two_epochs = false;
    let mut candidates = false;
    for arg in args {
        match arg.as_str() {
            "--two-epochs" if !two_epochs => two_epochs = true,
            "--candidates" if !candidates => candidates = true,
            _ => return Err(USAGE.into()),
        }
    }
    let schedule = schedule(two_epochs);
    let cutoff = chrono::DateTime::parse_from_rfc3339(&cutoff)?.to_utc();
    let result = snapshot(&schedule, cutoff)?;

    if candidates {
        let replay = CandidateReplay {
            snapshot: &result,
            comparison_geometry: "unit-vector great-circle separation",
            position_policy: "point-1",
            evaluation: evaluate(&result),
        };
        serde_json::to_writer_pretty(&mut output, &replay)?;
    } else {
        serde_json::to_writer_pretty(&mut output, &result)?;
    }
    writeln!(output)?;
    Ok(())
}
