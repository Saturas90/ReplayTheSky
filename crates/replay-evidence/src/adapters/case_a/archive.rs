//! Independently dated Case A inputs. The GCN creation timestamps document
//! publication alone. No versioned text, local capture, cone reply or image
//! has a March availability bound. The synthetic schedule is not an index.
use super::media;
use crate::adapters::{decode_entry, validate};
use crate::core::time::{Format, Rounding, Scale, Tai, Time};
use crate::core::{Evidence, Mode, Request, Snapshot, UtcTime, trigger_conflicts};

struct Publication {
    number: &'static str,
    created_ms: i64,
    bytes: &'static [u8],
}

// Original distribution notices, independent of the current paraphrases.
const PUBLICATIONS: [Publication; 3] = [
    Publication {
        number: "44068",
        created_ms: 1774098103196,
        bytes: include_bytes!("../../../../../fixtures/a/evidence/44068.json"),
    },
    Publication {
        number: "44075",
        created_ms: 1774153952742,
        bytes: include_bytes!("../../../../../fixtures/a/evidence/44075.json"),
    },
    Publication {
        number: "44084",
        created_ms: 1774220780415,
        bytes: include_bytes!("../../../../../fixtures/a/evidence/44084.json"),
    },
];

const EXPOSURES: [(&str, &[u8]); 2] = [
    (
        "2461121.8162615998",
        include_bytes!("../../../../../fixtures/a/evidence/march22.json"),
    ),
    (
        "2461125.8217592998",
        include_bytes!("../../../../../fixtures/a/evidence/march26.json"),
    ),
];

enum Item {
    Report(&'static Publication),
    Exposure(&'static str, &'static [u8]),
}

pub struct Archive {
    items: Vec<(Tai, Item)>,
    mode: Mode,
}

impl Archive {
    pub fn new(mode: Mode, two_epochs: bool) -> Option<Self> {
        let mut items = Vec::new();
        if matches!(mode, Mode::StrictPublic | Mode::Reconstruction) {
            for report in &PUBLICATIONS {
                let at = Tai::from_utc(UtcTime::from_timestamp_millis(report.created_ms)?)?;
                items.push((at, Item::Report(report)));
            }
        }
        if mode == Mode::Reconstruction {
            for &(jd, bytes) in &EXPOSURES[..if two_epochs { 2 } else { 1 }] {
                let at = Time::parse(jd, Format::Jd(Scale::Utc), Rounding::Exact)?;
                if at.earliest != at.latest {
                    return None;
                }
                items.push((at.latest, Item::Exposure(jd, bytes)));
            }
        }
        items.sort_by_key(|(at, _)| *at);
        Some(Self { items, mode })
    }

    pub fn changes(&self) -> impl Iterator<Item = Tai> + '_ {
        self.items.iter().map(|(at, _)| *at)
    }

    pub fn notices(&self, cutoff: Tai) -> impl Iterator<Item = (&'static str, i64)> + '_ {
        self.items.iter().filter_map(move |(at, item)| match item {
            Item::Report(report) if self.mode == Mode::StrictPublic && *at <= cutoff => {
                Some((report.number, report.created_ms))
            }
            _ => None,
        })
    }

    pub fn prefix(&self, cutoff: Tai) -> Result<Snapshot, String> {
        let through = cutoff.utc().ok_or("unsupported archive cutoff")?;
        let mut entries = Vec::new();
        if self.mode == Mode::Reconstruction {
            for (at, item) in self.items.iter().take_while(|(at, _)| *at <= cutoff) {
                let instant = at.utc().ok_or("unsupported archive date")?;
                let (scope, bytes) = match item {
                    Item::Report(report) => (Request::Circular(report.number.into()), report.bytes),
                    Item::Exposure(_, bytes) => (Request::History(media::OBJECT.into()), *bytes),
                };
                let entry = decode_entry(scope, bytes, instant, Vec::new(), Some(through))?;
                match (&entry.evidence, item) {
                    (Evidence::Circular(report), Item::Report(_)) => {
                        validate(report.published_at == instant, "publication")?
                    }
                    (Evidence::History(history), Item::Exposure(jd, _)) => validate(
                        matches!(history.rows.as_slice(), [row] if row.jd == *jd && row.observed_at == instant),
                        "archive exposure",
                    )?,
                    _ => return Err("unindexed archive input".into()),
                }
                entries.push(entry);
            }
        }
        Ok(Snapshot {
            mode: self.mode,
            cutoff: through,
            conflicting_wxt_triggers: trigger_conflicts(&entries),
            entries,
        })
    }
}
