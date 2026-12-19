//! Inspect each frozen selection independently. Nothing is fetched or saved.
#![forbid(unsafe_code)]
use replay_evidence::adapters::circulars::case_b::{Selection::*, replay};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut views = vec![];
    for (selection, instant) in [
        (V2Only, "2026-12-16T12:30:00Z"),
        (V2AndPublication, "2026-12-16T12:30:00Z"),
        (Supplemented, "2026-12-16T12:30:00Z"),
        (Supplemented, "2026-12-16T13:08:16.224Z"),
        (SyntheticReceipts, "2026-12-16T13:15:00Z"),
        (SyntheticReceipts, "2026-12-16T13:21:00Z"),
        (SyntheticReceipts, "2026-12-16T13:31:00Z"),
        (SyntheticAmendment, "2026-12-16T13:59:59Z"),
        (SyntheticAmendment, "2026-12-16T14:00:00Z"),
        (SyntheticAmendment, "2026-12-16T15:00:00Z"),
        (Supplemented, "2026-12-16T13:58:48.358Z"),
        (Supplemented, "2026-12-18T10:25:28.435Z"),
        (ComparisonOnly, "2026-12-18T10:25:28.435Z"),
    ] {
        views.push(json!({"selection":selection, "snapshot":replay(selection,instant.parse()?)?}));
    }
    let output = json!({
        "archiveNote": "GCN group hints for 46456 and 46462 differ. This undated archive observation is outside the replay and supplies no identity.",
        "views": views,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}
