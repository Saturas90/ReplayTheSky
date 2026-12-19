//! Point-source candidate paths over a normalized synthetic received prefix.

use super::{
    Circular, Detection, Evidence, History, Mention, Position, Receipt, Request, Snapshot, UtcTime,
};
use super::{
    angles::compare_to_circle,
    position::{PositionDecision, decide},
};
use chrono::TimeDelta;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Source<'a> {
    pub received_at: UtcTime,
    pub request: &'a Request,
    pub sha256: &'a str,
}

impl<'a> From<&'a Receipt> for Source<'a> {
    fn from(entry: &'a Receipt) -> Self {
        Self {
            received_at: entry.received_at,
            request: &entry.request,
            sha256: &entry.sha256,
        }
    }
}

impl<'a> Source<'a> {
    fn capture(entry: &'a Receipt, since: UtcTime, cutoff: UtcTime) -> Option<Self> {
        Some(Self {
            received_at: entry.capture_since(since, cutoff)?,
            ..Self::from(entry)
        })
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluation<'a> {
    pub rule: &'static str,
    pub cutoff: UtcTime,
    pub cones: Vec<Cone<'a>>,
    pub histories: Vec<HistoryRequest<'a>>,
    pub mentions: Vec<MentionResult<'a>>,
    pub detections: Vec<DetectionRecord<'a>>,
    pub candidates: Vec<Candidate<'a>>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cone<'a> {
    pub event: &'a str,
    pub origin: String,
    pub source: Source<'a>,
    pub position: &'a Position,
    pub status: ConeStatus<'a>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ConeStatus<'a> {
    Deferred(&'static str),
    Search {
        centre_deg: [f64; 2],
        radius_arcsec: f64,
        centre_deg_decimal: [&'a str; 2],
        radius_arcsec_decimal: &'a str,
        /// No replies means pending. An empty objects list is an answered cone.
        replies: Vec<CapturedCone<'a>>,
    },
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedCone<'a> {
    pub source: Source<'a>,
    pub objects: BTreeSet<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryCause<'a> {
    Cone {
        position: Source<'a>,
        reply: Source<'a>,
    },
    Named {
        report: Source<'a>,
    },
}

impl HistoryCause<'_> {
    fn known_at(&self) -> UtcTime {
        match self {
            Self::Cone { reply, .. } => reply.received_at,
            Self::Named { report } => report.received_at,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRequest<'a> {
    pub object_id: &'a str,
    pub causes: BTreeSet<HistoryCause<'a>>,
    pub replies: Vec<HistoryCoverage<'a>>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCoverage<'a> {
    pub source: Source<'a>,
    pub complete_bin_utc: Option<UtcTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionKey<'a> {
    pub object_id: &'a str,
    pub candid: &'a str,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionRecord<'a> {
    pub key: DetectionKey<'a>,
    pub variants: Vec<DetectionVariant<'a>>,
    pub conflicting_object_ids: Vec<&'a str>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectionVariant<'a> {
    pub measurement: &'a Detection,
    pub sources: BTreeSet<Source<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MentionState {
    Attached,
    Unresolved,
    Ambiguous,
    IncompleteCoverage,
    UnknownBand,
    ConflictingDetection,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MentionResult<'a> {
    pub event: &'a str,
    pub source: Source<'a>,
    pub claim: &'a Mention,
    pub matches: Vec<DetectionKey<'a>>,
    pub state: MentionState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Assessment {
    Supported,
    Proposed,
    Disputed,
    Unresolved,
    RejectedUnderCircle,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate<'a> {
    pub event: &'a str,
    pub detection: DetectionKey<'a>,
    pub assessment: Assessment,
    pub physical_identity: PhysicalIdentity,
    pub spatial: Vec<SpatialComparison<'a>>,
    /// Keep exact position, cone and history captures even when no distance
    /// can be computed. These are provenance, never numeric comparisons.
    #[serde(skip)]
    pub(crate) unmeasured_paths: BTreeSet<(Source<'a>, Source<'a>, Source<'a>)>,
    pub explicit_reports: Vec<Source<'a>>,
    pub timing: Option<Timing>,
    pub opposing_evidence: Vec<&'static str>,
    pub limits: Vec<&'static str>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PhysicalIdentity {
    Open,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Timing {
    AfterAllTriggers,
    BeforeAllTriggers,
    Unresolved,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpatialComparison<'a> {
    pub position: Source<'a>,
    pub localization: &'a Position,
    pub cone_reply: Source<'a>,
    pub history_replies: Vec<Source<'a>>,
    pub separation_arcsec: f64,
    pub inside_reported_circle: bool,
}

type CapturedHistories<'a> = BTreeMap<&'a str, Vec<(Source<'a>, &'a History)>>;
type TriggerTimes<'a> = BTreeMap<&'a str, BTreeSet<UtcTime>>;

fn cone_work<'a>(
    source: Source<'a>,
    report: &'a Circular,
    position: &'a Position,
    entries: &[&'a Receipt],
    cutoff: UtcTime,
) -> Cone<'a> {
    let origin = format!("GCN/{}/{}", report.number, position.instrument);
    let status = match decide(position) {
        PositionDecision::Deferred(reason) => ConeStatus::Deferred(reason),
        PositionDecision::Query {
            centre: [ra, dec],
            radius,
        } => {
            let replies = entries.iter().filter_map(|entry| {
                let Evidence::Cone(reply) = &entry.evidence else { return None };
                let matches_request = matches!(&entry.request, Request::Cone(key) if *key == origin)
                    && reply.origin == origin
                    && &reply.ra_deg == ra && &reply.dec_deg == dec
                    && &reply.radius_arcsec == radius;
                let capture = Source::capture(entry, source.received_at, cutoff)?;
                matches_request.then(|| CapturedCone {
                    source: capture,
                    objects: reply.objects.iter().map(String::as_str).collect(),
                })
            }).collect();
            ConeStatus::Search {
                centre_deg: [ra.value(), dec.value()],
                radius_arcsec: radius.value(),
                centre_deg_decimal: [ra.decimal(), dec.decimal()],
                radius_arcsec_decimal: radius.decimal(),
                replies,
            }
        }
    };
    Cone {
        origin,
        event: &report.event,
        source,
        position,
        status,
    }
}

fn scoped_histories<'a>(
    entries: &[&'a Receipt],
    causes: &BTreeMap<&'a str, BTreeSet<HistoryCause<'a>>>,
    cutoff: UtcTime,
) -> CapturedHistories<'a> {
    let mut scoped = CapturedHistories::new();
    for entry in entries {
        if let (Request::History(key), Evidence::History(history)) =
            (&entry.request, &entry.evidence)
            && *key == history.object_id
            && let Some(paths) = causes.get(key.as_str())
            && let Some(since) = paths.iter().map(HistoryCause::known_at).min()
            && let Some(capture) = Source::capture(entry, since, cutoff)
        {
            scoped
                .entry(&history.object_id)
                .or_default()
                .push((capture, history));
        }
    }
    scoped
}

fn detection_records<'a>(histories: &CapturedHistories<'a>) -> Vec<DetectionRecord<'a>> {
    let mut by_key = BTreeMap::<_, Vec<DetectionVariant<'a>>>::new();
    for (&object_id, replies) in histories {
        for &(source, history) in replies {
            for measurement in &history.rows {
                if measurement.object_id != object_id
                    || measurement.observed_at > source.received_at
                {
                    continue;
                }
                let key = DetectionKey {
                    object_id,
                    candid: &measurement.candid,
                };
                let variants = by_key.entry(key).or_default();
                if let Some(known) = variants
                    .iter_mut()
                    .find(|row| row.measurement == measurement)
                {
                    known.sources.insert(source);
                } else {
                    variants.push(DetectionVariant {
                        measurement,
                        sources: BTreeSet::from([source]),
                    });
                }
            }
        }
    }
    let mut objects_by_candid = BTreeMap::<_, BTreeSet<_>>::new();
    for key in by_key.keys() {
        objects_by_candid
            .entry(key.candid)
            .or_default()
            .insert(key.object_id);
    }
    by_key
        .into_iter()
        .map(|(key, variants)| DetectionRecord {
            key,
            variants,
            conflicting_object_ids: objects_by_candid[key.candid]
                .iter()
                .copied()
                .filter(|&object| object != key.object_id)
                .collect(),
        })
        .collect()
}

fn possibly_matches(mention: &Mention, row: &Detection) -> bool {
    let offset = row.observed_at - mention.rounded_utc;
    let half_second = TimeDelta::milliseconds(500);
    if !(-half_second..half_second).contains(&offset)
        || row.band.is_some_and(|band| band != mention.band)
    {
        return false;
    }
    // Case A's report uses magnitudes rounded to tenths. The fixture
    // measurements retain the provider photometry and uncertainty.
    row.sigma_mag.is_none_or(|sigma| {
        let lower = row.mag.min(mention.mag);
        let upper = row.mag.max(mention.mag);
        decimal_sum_nonnegative([lower, -upper, sigma, mention.sigma_mag, 0.05])
    })
}

/// Compare the shortest decimal spellings of normalized fixture values by
/// adding their signed digits in columns. This retains an inclusive decimal
/// boundary without extending either interval by a floating-point tolerance.
fn decimal_sum_nonnegative(terms: [f64; 5]) -> bool {
    if terms.iter().any(|term| !term.is_finite()) {
        return false;
    }
    let spellings = terms.map(|term| term.abs().to_string());
    let lengths = spellings.each_ref().map(|value| {
        let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
        (whole.len(), fraction.len())
    });
    let width = lengths
        .iter()
        .map(|length| length.0)
        .max()
        .unwrap_or_default();
    let scale = lengths
        .iter()
        .map(|length| length.1)
        .max()
        .unwrap_or_default();
    let mut columns = vec![0i16; width + scale + 1];
    for (i, digits) in spellings.iter().enumerate() {
        let sign = if terms[i].is_sign_negative() { -1 } else { 1 };
        for (column, digit) in digits.bytes().filter(u8::is_ascii_digit).rev().enumerate() {
            columns[scale - lengths[i].1 + column] += sign * i16::from(digit - b'0');
        }
    }
    for i in 0..columns.len() - 1 {
        columns[i + 1] += columns[i].div_euclid(10);
    }
    columns.last().is_some_and(|&carry| carry >= 0)
}

fn resolve_mention(
    mention: &Mention,
    detections: &[DetectionRecord<'_>],
    complete_sources: &BTreeSet<Source<'_>>,
) -> (MentionState, Vec<usize>) {
    let possible: Vec<_> = detections
        .iter()
        .enumerate()
        .filter(|(_, row)| {
            row.key.object_id == mention.object_id
                && row
                    .variants
                    .iter()
                    .any(|v| possibly_matches(mention, v.measurement))
        })
        .map(|(i, _)| i)
        .collect();
    let state = match possible.as_slice() {
        [] => MentionState::Unresolved,
        [only] => {
            let variants = &detections[*only].variants;
            if variants.len() != 1 || !detections[*only].conflicting_object_ids.is_empty() {
                MentionState::ConflictingDetection
            } else if variants[0].measurement.band.is_none() {
                MentionState::UnknownBand
            } else if variants[0].sources.is_disjoint(complete_sources) {
                MentionState::IncompleteCoverage
            } else {
                MentionState::Attached
            }
        }
        _ => MentionState::Ambiguous,
    };
    (state, possible)
}

fn timing(detection: &DetectionRecord<'_>, triggers: Option<&BTreeSet<UtcTime>>) -> Option<Timing> {
    let time = detection.variants.first()?.measurement.observed_at;
    let triggers = triggers?;
    if detection
        .variants
        .iter()
        .any(|v| v.measurement.observed_at != time)
    {
        return Some(Timing::Unresolved);
    }
    Some(if triggers.last().is_some_and(|last| time > *last) {
        Timing::AfterAllTriggers
    } else if triggers.first().is_some_and(|first| time < *first) {
        Timing::BeforeAllTriggers
    } else {
        Timing::Unresolved
    })
}

fn candidate<'a>(
    event: &'a str,
    detection: &DetectionRecord<'a>,
    triggers: &TriggerTimes<'a>,
) -> Candidate<'a> {
    let mut limits = vec![
        "optical-error-unknown",
        "synthetic-delivery",
        "uncalibrated",
    ];
    if detection
        .variants
        .iter()
        .any(|v| v.measurement.positive_difference.is_none())
    {
        limits.push("subtraction-sign-unknown");
    }
    let timing = timing(detection, triggers.get(event));
    if matches!(timing, None | Some(Timing::Unresolved)) {
        limits.push("trigger-timing-unresolved");
    }
    let mut opposing_evidence = Vec::new();
    if detection.variants.len() > 1 {
        opposing_evidence.push("conflicting-detection-values");
    }
    if !detection.conflicting_object_ids.is_empty() {
        opposing_evidence.push("conflicting-detection-object");
    }
    if detection
        .variants
        .iter()
        .any(|v| v.measurement.positive_difference == Some(false))
    {
        opposing_evidence.push("negative-difference");
    }
    Candidate {
        event,
        detection: detection.key,
        assessment: Assessment::Unresolved,
        physical_identity: PhysicalIdentity::Open,
        spatial: Vec::new(),
        unmeasured_paths: BTreeSet::new(),
        explicit_reports: Vec::new(),
        timing,
        opposing_evidence,
        limits,
    }
}

fn compare_cone<'a>(
    cone: &Cone<'a>,
    detections: &[DetectionRecord<'a>],
    triggers: &TriggerTimes<'a>,
    capture_since: &impl Fn(Source<'a>, UtcTime) -> Option<Source<'a>>,
    candidates: &mut BTreeMap<(&'a str, DetectionKey<'a>), Candidate<'a>>,
) {
    let ConeStatus::Search { replies, .. } = &cone.status else {
        return;
    };
    for reply in replies {
        for detection in detections
            .iter()
            .filter(|d| reply.objects.contains(d.key.object_id))
        {
            for variant in &detection.variants {
                let history_replies: Vec<_> = variant
                    .sources
                    .iter()
                    .copied()
                    .filter_map(|s| capture_since(s, reply.source.received_at))
                    .collect();
                if history_replies.is_empty() {
                    continue;
                }
                let item = candidates
                    .entry((cone.event, detection.key))
                    .or_insert_with(|| candidate(cone.event, detection, triggers));
                let row = variant.measurement;
                if let Some((distance, inside)) = compare_to_circle(cone.position, row) {
                    item.spatial.push(SpatialComparison {
                        position: cone.source,
                        localization: cone.position,
                        cone_reply: reply.source,
                        history_replies,
                        separation_arcsec: distance,
                        inside_reported_circle: inside,
                    });
                } else {
                    item.unmeasured_paths.extend(
                        history_replies
                            .into_iter()
                            .map(|history| (cone.source, reply.source, history)),
                    );
                    if !item.limits.contains(&"separation-unavailable") {
                        item.limits.push("separation-unavailable");
                    }
                }
            }
        }
    }
}

fn assess(candidate: &Candidate<'_>) -> Assessment {
    if !candidate.opposing_evidence.is_empty() {
        Assessment::Disputed
    } else if !candidate.explicit_reports.is_empty() {
        Assessment::Supported
    } else if candidate.spatial.iter().any(|c| c.inside_reported_circle) {
        match candidate.timing {
            Some(Timing::AfterAllTriggers) => Assessment::Proposed,
            _ => Assessment::Unresolved,
        }
    } else if !candidate.spatial.is_empty() && !candidate.limits.contains(&"separation-unavailable")
    {
        Assessment::RejectedUnderCircle
    } else {
        Assessment::Unresolved
    }
}

/// Evaluate Case A without I/O. Report and answer eligibility follow synthetic
/// receipt time; a request and its capture may share an eligible instant.
pub fn evaluate(snapshot: &Snapshot) -> Evaluation<'_> {
    let mut entries: Vec<_> = snapshot
        .entries
        .iter()
        .filter(|entry| entry.received_at <= snapshot.cutoff)
        .collect();
    entries.sort_unstable_by_key(|entry| Source::from(*entry));
    let mut cones = Vec::new();
    let mut triggers = TriggerTimes::new();
    let mut causes = BTreeMap::<_, BTreeSet<_>>::new();
    let mut claims = Vec::new();
    for &entry in &entries {
        if let (Request::Circular(number), Evidence::Circular(report)) =
            (&entry.request, &entry.evidence)
            && *number == report.number
        {
            let source = entry.into();
            if let Some(trigger) = report.trigger_at {
                triggers.entry(&report.event).or_default().insert(trigger);
            }
            if let Some(mention) = &report.mention {
                claims.push((report.event.as_str(), source, mention));
                causes
                    .entry(mention.object_id.as_str())
                    .or_default()
                    .insert(HistoryCause::Named { report: source });
            }
            for position in &report.positions {
                let work = cone_work(source, report, position, &entries, snapshot.cutoff);
                if let ConeStatus::Search { replies, .. } = &work.status {
                    for CapturedCone {
                        source: reply,
                        objects,
                    } in replies
                    {
                        for &object in objects {
                            causes
                                .entry(object)
                                .or_default()
                                .insert(HistoryCause::Cone {
                                    position: source,
                                    reply: *reply,
                                });
                        }
                    }
                }
                cones.push(work);
            }
        }
    }
    let captured = scoped_histories(&entries, &causes, snapshot.cutoff);
    let detections = detection_records(&captured);
    let histories = causes
        .into_iter()
        .map(|(object_id, causes)| HistoryRequest {
            object_id,
            causes,
            replies: captured
                .get(object_id)
                .into_iter()
                .flatten()
                .map(|&(source, history)| HistoryCoverage {
                    source,
                    complete_bin_utc: history.complete_bin_utc,
                })
                .collect(),
        })
        .collect();
    let mut candidates = BTreeMap::new();
    let receipts: BTreeMap<_, _> = entries
        .iter()
        .map(|&entry| ((&entry.request, entry.sha256.as_str()), entry))
        .collect();
    let capture_since = |source: Source<'_>, since| {
        Source::capture(
            receipts[&(source.request, source.sha256)],
            since,
            snapshot.cutoff,
        )
    };
    for cone in &cones {
        compare_cone(
            cone,
            &detections,
            &triggers,
            &capture_since,
            &mut candidates,
        );
    }
    let mentions = claims
        .into_iter()
        .map(|(event, source, claim)| {
            let complete_sources = captured
                .get(claim.object_id.as_str())
                .into_iter()
                .flatten()
                .filter_map(|&(source, history)| {
                    (history.complete_bin_utc == Some(claim.rounded_utc)
                        && source.received_at - claim.rounded_utc >= TimeDelta::milliseconds(500))
                    .then_some(source)
                })
                .collect();
            let (state, possible) = resolve_mention(claim, &detections, &complete_sources);
            let matches: Vec<_> = possible
                .into_iter()
                .map(|i| {
                    let detection = &detections[i];
                    if state == MentionState::Attached {
                        candidates
                            .entry((event, detection.key))
                            .or_insert_with(|| candidate(event, detection, &triggers))
                            .explicit_reports
                            .push(source);
                    }
                    detection.key
                })
                .collect();
            MentionResult {
                event,
                claim,
                source,
                matches,
                state,
            }
        })
        .collect();
    let mut candidates: Vec<_> = candidates
        .into_values()
        .map(|mut item| {
            item.assessment = assess(&item);
            item
        })
        .collect();
    candidates.sort_unstable_by_key(|item| (item.assessment, item.event, item.detection));
    Evaluation {
        rule: "point-1",
        cutoff: snapshot.cutoff,
        cones,
        histories,
        mentions,
        detections,
        candidates,
    }
}
