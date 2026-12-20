//! Project the demo and controls onto src/core/view.ts. The replay clock is fixed independently
//! of the records. Only an explicit step may consult the schedule for a new cutoff.
use base64::{Engine, engine::general_purpose::STANDARD};
use replay_evidence::adapters::{
    case_a::{irsa, media::verified, ztf},
    snapshot,
};
use replay_evidence::core::correlation::{
    Assessment, Cone, ConeStatus, Evaluation, MentionState, Source, Timing, evaluate,
};
use replay_evidence::core::media::{Kind, Slot, ZtfRaster, first_releases, select};
use replay_evidence::core::sky::{Overview, SmallCircle, directions};
use replay_evidence::core::{Delivery, Detection, Evidence, Request, TimeBasis, UtcTime};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::BTreeSet;

#[derive(Clone, Copy)]
pub enum Media<'a> {
    Pilot,
    Synthetic(&'a [ZtfRaster<'a>]),
    Ztf(Option<&'a ztf::Package>),
    Irsa(&'a irsa::Package),
}

impl Media<'_> {
    fn is_demo(self) -> bool {
        matches!(self, Self::Ztf(_))
    }

    fn changes(self, cutoff: UtcTime) -> BTreeSet<i64> {
        match self {
            Self::Pilot | Self::Ztf(None) => BTreeSet::new(),
            Self::Synthetic(images) => first_releases(images, cutoff)
                .map(|r| r.received_at.timestamp_millis())
                .collect(),
            Self::Ztf(Some(package)) => package
                .changes(cutoff)
                .map(|at| at.timestamp_millis())
                .collect(),
            Self::Irsa(package) => package
                .changes(cutoff)
                .map(|at| at.timestamp_millis())
                .collect(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Error {
    BadQuery,
    InvalidFixture,
}

fn time(utc: &str) -> i64 {
    utc.parse::<UtcTime>()
        .expect("fixed demo UTC")
        .timestamp_millis()
}

fn millis(raw: &str) -> Result<i64, Error> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::BadQuery);
    }
    raw.parse::<i64>()
        .ok()
        .filter(|&n| n <= 9_007_199_254_740_991)
        .ok_or(Error::BadQuery)
}

enum Exposure {
    Latest,
    Seek(i64),
}

struct Cursor<'a> {
    at: i64,
    observed: Option<Exposure>,
    step: Option<&'a str>,
}

fn seek(
    at: i64,
    step: Option<&str>,
    start: i64,
    end: i64,
    changes: impl Iterator<Item = i64>,
) -> i64 {
    match step {
        Some("prev") => changes
            .filter(|&t| start <= t && t < at)
            .max()
            .unwrap_or(start),
        Some("next") => changes.filter(|&t| at < t && t <= end).min().unwrap_or(end),
        _ => at,
    }
}

fn cursor<'q>(
    query: Option<&'q str>,
    schedule: &[Delivery<'_>],
    media: Media<'_>,
    start: i64,
    end: i64,
) -> Result<Cursor<'q>, Error> {
    let mut at = None;
    let mut observed = None;
    let mut step = None;
    for pair in query.into_iter().flat_map(|q| q.split('&')) {
        match pair.split_once('=') {
            Some(("at", raw)) if at.is_none() => at = Some(millis(raw)?),
            Some(("observed", raw)) if observed.is_none() => {
                observed = Some(match raw {
                    "latest" => Exposure::Latest,
                    _ => Exposure::Seek(millis(raw)?),
                });
            }
            Some(("step", value @ ("prev" | "next"))) if step.is_none() => step = Some(value),
            _ => return Err(Error::BadQuery),
        }
    }
    if observed.is_some()
        && (at.is_none() || (matches!(observed, Some(Exposure::Latest)) && step.is_some()))
    {
        return Err(Error::BadQuery);
    }
    let initial = if media.is_demo() {
        "2026-03-22T08:01:00Z"
    } else {
        "2026-03-22T04:34:00Z"
    };
    let at = at.unwrap_or_else(|| time(initial)).clamp(start, end);
    let mut cursor = Cursor { at, observed, step };
    // An exposure step must never consult the future delivery schedule.
    if cursor.observed.is_some() || step.is_none() {
        return Ok(cursor);
    }
    let until = if step == Some("prev") { at } else { end };
    let cutoff = UtcTime::from_timestamp_millis(until).ok_or(Error::BadQuery)?;
    let changes = schedule
        .iter()
        .map(|d| d.received_at.timestamp_millis())
        .chain(media.changes(cutoff));
    cursor.at = seek(at, step, start, end, changes);
    Ok(cursor)
}

fn drawable_circle(cone: &Cone<'_>) -> bool {
    let p = cone.position;
    p.shape == "circle" && p.radius_arcsec.is_some()
}

fn instrument<'a>(cone: &'a Cone<'_>, media: Media<'_>) -> Cow<'a, str> {
    if media.is_demo() {
        Cow::Owned(format!("EP/{}", cone.position.instrument))
    } else {
        Cow::Borrowed(&cone.position.instrument)
    }
}

fn position(cone: &Cone<'_>, media: Media<'_>, ordinal: usize) -> Result<Value, Error> {
    let Request::Circular(number) = cone.source.request else {
        return Err(Error::InvalidFixture);
    };
    let p = cone.position;
    Ok(json!({
        "overview": Overview::from_position(p), "ordinal": ordinal,
        "fieldId": format!("{number}/{}/{ordinal}", cone.source.sha256),
        "instrument": instrument(cone, media), "frame": p.frame, "raDeg": p.ra_deg, "decDeg": p.dec_deg,
        "radiusArcsec": p.radius_arcsec, "confidence": p.confidence, "circularId": number,
        "url": format!("https://gcn.nasa.gov/circulars/{number}"),
        "availableAt": cone.source.received_at.timestamp_millis()
    }))
}

fn search_label(cone: &Cone<'_>) -> String {
    let instrument = &cone.position.instrument;
    match &cone.status {
        ConeStatus::Deferred(reason) => format!(" {instrument} search deferred ({reason})."),
        ConeStatus::Search { replies, .. } => {
            let state = if replies.is_empty() {
                "pending"
            } else {
                "answered"
            };
            format!(" {instrument} cone search {state}.")
        }
    }
}

fn irsa_cutout(
    package: &irsa::Package,
    evaluation: &Evaluation<'_>,
    d: &Detection,
    kind: Kind,
    explanation: &mut String,
) -> Value {
    let (source, slot) = package.select(evaluation, d, kind);
    let (note, image) = match slot {
        Slot::Missing => (
            "Unverified image. No IRSA packet delivered by this cutoff.",
            None,
        ),
        Slot::Ambiguous => ("Unverified image. The report match is ambiguous.", None),
        Slot::Invalid => (
            "Unverified image. The local IRSA archive is unavailable or failed its binding check.",
            None,
        ),
        Slot::Image(image) => (
            "Verified ZTF cutout from IRSA. Historical availability unknown.",
            Some(image),
        ),
    };
    if let Some(image) = &image {
        explanation.push_str(&format!(
            "Verified ZTF via IRSA · simulated delivery {}. Historical availability unknown.",
            image.received_at.format("%d %b %H:%M UTC")
        ));
    } else {
        explanation.push_str(note);
    }
    json!({
        "kind": kind.name(), "provider": "ZTF via IRSA", "sourceUrl": source, "note": note,
        "src": image.as_ref().map(|r| format!("data:image/png;base64,{}", STANDARD.encode(r.png))),
        "receivedAt": image.as_ref().map(|r| r.received_at.timestamp_millis()),
        "provenance": image
    })
}

fn cutouts(
    evaluation: &Evaluation<'_>,
    d: &Detection,
    media: Media<'_>,
    explanation: &mut String,
) -> [Value; 3] {
    Kind::ALL.map(|kind| {
        let name = kind.name();
        let label = if kind == Kind::Template {
            "Reference (Template)"
        } else {
            name
        };
        explanation.push_str(&format!(" {label} · "));
        let slot = match media {
            Media::Pilot => select(evaluation, d, kind, &[], verified),
            Media::Synthetic(images) => select(evaluation, d, kind, images, verified),
            Media::Ztf(Some(package)) => package.select(evaluation, d, kind),
            Media::Ztf(None) => Slot::Missing,
            Media::Irsa(package) => return irsa_cutout(package, evaluation, d, kind, explanation),
        };
        let source = ztf::cutout_url(&d.object_id, &d.candid, kind);
        let local = media.is_demo();
        let (note, image) = match (media, slot) {
            (Media::Pilot, Slot::Missing) => (
                match kind {
                    Kind::Template => "Unverified image. No confirmed reference for this detection.",
                    Kind::Science => "Unverified image. No independent match to the exposure.",
                    Kind::Difference => "Unverified image. No confirmed subtraction for this detection.",
                },
                None,
            ),
            (Media::Ztf(None), Slot::Missing) => (
                "No local ZTF via Fink preview. The demo package is missing or unreadable.",
                None,
            ),
            (Media::Ztf(_), Slot::Missing) => (
                "No local ZTF via Fink preview available at this cutoff.",
                None,
            ),
            (Media::Ztf(_), Slot::Ambiguous) => (
                "Unverified image. The ZTF via Fink match is ambiguous.",
                None,
            ),
            (Media::Ztf(_), Slot::Invalid) => (
                "Unverified image. The local ZTF via Fink preview is missing or failed its binding check.",
                None,
            ),
            (Media::Ztf(_), Slot::Image(raster)) => (
                "ZTF via Fink · Simulated delivery. Pixel-to-sky mapping is not independently verified.",
                Some(raster),
            ),
            (_, Slot::Missing) => ("No synthetic image received by this cutoff.", None),
            (_, Slot::Ambiguous) => ("No image selected. The report match is ambiguous.", None),
            (_, Slot::Invalid) => (
                "Unverified image. The test image failed its binding check.",
                None,
            ),
            (_, Slot::Image(raster)) => ("Synthetic test image.", Some(raster)),
        };
        if let Some(raster) = image {
            explanation.push_str(&format!(
                "{} received {}.",
                if local { "ZTF via Fink preview" } else { "Synthetic test image" },
                raster.received_at.format("%d %b %H:%M UTC")
            ));
        } else {
            explanation.push_str(note);
        }
        json!({
            "kind": name, "sourceUrl": source, "note": note,
            "src": image.map(|r| format!("data:image/png;base64,{}", STANDARD.encode(r.bytes))),
            "receivedAt": image.map(|r| r.received_at.timestamp_millis())
        })
    })
}

fn observations(
    evaluation: &Evaluation<'_>,
    selected: &Cone<'_>,
    media: Media<'_>,
    observed: Option<i64>,
) -> Result<(Vec<Value>, String), Error> {
    let mut observations = Vec::new();
    let mut explanation = String::new();
    for candidate in evaluation
        .candidates
        .iter()
        .filter(|c| c.event == selected.event)
    {
        // The browser view only represents proposed and supported candidates.
        if !matches!(
            candidate.assessment,
            Assessment::Proposed | Assessment::Supported
        ) {
            return Err(Error::InvalidFixture);
        }
        let comparison = candidate
            .spatial
            .iter()
            .find(|c| c.position == selected.source && c.localization == selected.position)
            .ok_or(Error::InvalidFixture)?;
        let received = comparison
            .history_replies
            .iter()
            .map(|s| s.received_at.timestamp_millis())
            .min()
            .ok_or(Error::InvalidFixture)?;
        let record = evaluation
            .detections
            .iter()
            .find(|r| r.key == candidate.detection)
            .ok_or(Error::InvalidFixture)?;
        let [variant] = record.variants.as_slice() else {
            return Err(Error::InvalidFixture);
        };
        let d = variant.measurement;
        if observed.is_some_and(|t| d.observed_at.timestamp_millis() > t) {
            continue;
        }
        let id = &d.object_id;
        if !(1..=64).contains(&id.len())
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err(Error::InvalidFixture);
        }
        let url = ztf::history_url(id);
        // The existing Evidence panel renders each cone's explanation in its report label.
        explanation.push_str(&format!(
            " Detection {} · ZTF PSF photometry via Fink. ",
            d.candid
        ));
        match d.time_basis {
            TimeBasis::AssumedUtcForFixture => {
                explanation.push_str("The replay assumes UTC for the exposure.")
            }
        }
        if candidate.timing == Some(Timing::AfterAllTriggers) {
            explanation.push_str(" The exposure follows all reported WXT trigger times.");
        }
        if candidate.limits.contains(&"subtraction-sign-unknown") {
            explanation.push_str(" The subtraction sign is unknown.");
        }
        let band = d.band.ok_or(Error::InvalidFixture)?;
        // Compare only a unique earlier measurement in the same band.
        let mut earlier = evaluation
            .detections
            .iter()
            .flat_map(|r| &r.variants)
            .map(|v| v.measurement)
            .filter(|m| m.object_id == *id && m.band == d.band && m.observed_at < d.observed_at);
        if let (Some(previous), None) = (earlier.next(), earlier.next()) {
            explanation.push_str(&format!(
                " The {band}-band magnitude changed by {:+.6} mag since {}.",
                d.mag - previous.mag,
                previous.observed_at.format("%d %b %H:%M:%S UTC")
            ));
        }
        let cutouts = cutouts(evaluation, d, media, &mut explanation);
        observations.push(json!({
            "objectId": id, "candid": d.candid, "url": url, "raDeg": d.ra_deg, "decDeg": d.dec_deg,
            "band": band, "mag": d.mag,
            "magError": d.sigma_mag.ok_or(Error::InvalidFixture)?,
            "observedAt": d.observed_at.timestamp_millis(), "availableAt": received,
            "separation": comparison.separation_arcsec, "inside": comparison.inside_reported_circle,
            "assessment": candidate.assessment, "cutouts": cutouts
        }));
    }
    if !observations.is_empty() {
        explanation.push_str(" Fink links open the external archive and may include later edits.");
    }
    Ok((observations, explanation))
}

pub fn payload(
    schedule: &[Delivery<'_>],
    media: Media<'_>,
    query: Option<&str>,
) -> Result<Vec<u8>, Error> {
    let start = time("2026-03-21T08:00:00Z");
    let (end, mission, source) = match media {
        Media::Ztf(_) => (
            time("2026-03-26T08:00:00Z"),
            "Einstein Probe · Simulated delivery",
            "rust-ztf",
        ),
        Media::Synthetic(_) => (
            time("2026-03-27T00:00:00Z"),
            "Einstein Probe · Synthetic delivery and synthetic test images",
            "rust-two-epochs",
        ),
        Media::Irsa(_) => (
            time("2026-03-27T00:00:00Z"),
            "Einstein Probe · Synthetic delivery",
            "rust-irsa",
        ),
        Media::Pilot => (
            time("2026-03-23T00:00:00Z"),
            "Einstein Probe · Synthetic delivery",
            "rust-pilot",
        ),
    };
    let window_end = if media.is_demo() {
        time("2026-03-22T14:00:00Z")
    } else {
        end
    };
    let markers = match media {
        Media::Ztf(package) => ztf::sample_markers(package),
        _ => &[],
    };
    let Cursor { at, observed, step } = cursor(query, schedule, media, start, end)?;
    let cutoff = UtcTime::from_timestamp_millis(at).ok_or(Error::BadQuery)?;
    let prefix = snapshot(schedule, cutoff).map_err(|_| Error::InvalidFixture)?;
    let evaluation = evaluate(&prefix);
    // Compute the scientific assessment once, then apply the display cursor.
    let observed = observed.map(|cursor| {
        let exposures = evaluation
            .detections
            .iter()
            .filter(|row| evaluation.candidates.iter().any(|c| c.detection == row.key))
            .flat_map(|row| &row.variants)
            .map(|v| v.measurement.observed_at.timestamp_millis());
        match cursor {
            Exposure::Latest => exposures.max().unwrap_or(at).clamp(start, at),
            Exposure::Seek(t) => seek(t.clamp(start, at), step, start, at, exposures),
        }
    });
    // The browser renders frame tokens literally. Check even undrawn positions.
    if evaluation.cones.iter().any(|c| {
        c.position.frame.contains(['<', '>', '&', '"', '\''])
            || c.position.frame.chars().any(char::is_control)
    }) {
        return Err(Error::InvalidFixture);
    }
    // Stable within a frozen report, even when two solutions share a sensor.
    let locate = |cone: &Cone<'_>| {
        let ordinal = evaluation
            .cones
            .iter()
            .filter(|c| c.source == cone.source)
            .position(|c| std::ptr::eq(c.position, cone.position))
            .ok_or(Error::InvalidFixture)?;
        position(cone, media, ordinal + 1)
    };
    let mut events = Vec::new();
    let mut milestones = Vec::new();
    // Only records in the received prefix can introduce a case, including a
    // case whose circular reports no drawable position yet.
    let mut names = BTreeSet::new();
    for entry in &prefix.entries {
        let Evidence::Circular(circular) = &entry.evidence else {
            continue;
        };
        let name = circular.event.as_str();
        if !names.insert(name) {
            continue;
        }
        let sky = directions(name, &evaluation.cones);
        let selected = sky.preferred.filter(|c| drawable_circle(c));
        let (mut detections, explanation) = selected
            .map(|centre| observations(&evaluation, centre, media, observed))
            .transpose()?
            .unwrap_or_default();
        // Opening is the first received report, independent of publication,
        // later refinements and the optional exposure display cursor.
        let mut opened_at = entry.received_at.timestamp_millis();
        let mut instruments = BTreeSet::new();
        if !detections.is_empty() {
            instruments.insert(Cow::Borrowed("ZTF"));
        }
        let mut reports = Vec::new();
        for receipt in &prefix.entries {
            let Evidence::Circular(report) = &receipt.evidence else {
                continue;
            };
            if report.event != name {
                continue;
            }
            let source = Source::from(receipt);
            let number = &report.number;
            let available = receipt.received_at.timestamp_millis();
            opened_at = opened_at.min(available);
            let step = match (media, number.as_str()) {
                (Media::Ztf(_), "44068") => "First alert".into(),
                (Media::Ztf(_), "44075") => "Position refined".into(),
                (Media::Ztf(_), "44084") => "Follow-up report".into(),
                _ => format!("GCN {number}"),
            };
            let mut label = format!("Paraphrase · {}", report.paraphrase);
            if media.is_demo() {
                label = format!("{step} · {label}");
            }
            let mut positions = Vec::new();
            let mut points = Vec::new();
            let mut cones = evaluation
                .cones
                .iter()
                .filter(|c| c.source == source)
                .peekable();
            if cones.peek().is_some() {
                label.push_str(" Replay ·");
                for cone in cones {
                    instruments.insert(instrument(cone, media));
                    if drawable_circle(cone) {
                        positions.push(locate(cone)?);
                    } else if cone.position.shape == "circle"
                        && cone.position.radius_arcsec.is_none()
                    {
                        points.push(locate(cone)?);
                    }
                    label.push_str(&search_label(cone));
                }
                if prefix.conflicting_wxt_triggers.contains(&report.event) {
                    label.push_str(" The reported WXT trigger times disagree.");
                }
            }
            if selected.is_some_and(|fxt| fxt.source == source) {
                label.push_str(&explanation);
            }
            let mut item = json!({
                "circularId": number, "url": format!("https://gcn.nasa.gov/circulars/{number}"),
                "label": label, "availableAt": available, "publishedAt": report.published_at.timestamp_millis(),
                "positions": positions, "points": points
            });
            if let Some(mention) = evaluation.mentions.iter().find(|m| m.source == source) {
                let candid = match (mention.state, mention.matches.as_slice()) {
                    (MentionState::Attached, [key]) => Some(key.candid),
                    _ => None,
                };
                item["mention"] = json!({"objectId": mention.claim.object_id, "candid": candid});
            }
            reports.push(item);
            if observed.is_none() {
                milestones.push(json!({"label": step, "at": available}));
            }
        }

        if media.is_demo() {
            // The UI selects the last exposure by default, independent of assessment rank.
            detections.sort_by_key(|d| d["observedAt"].as_i64());
        }
        let mission = if media.is_demo() && !detections.is_empty() {
            "Einstein Probe · ZTF via Fink · Simulated delivery"
        } else if matches!(media, Media::Irsa(_)) && !detections.is_empty() {
            "Einstein Probe · ZTF measurements via Fink · Synthetic delivery"
        } else {
            mission
        };
        for (index, observation) in detections.iter().enumerate() {
            if observed.is_some() {
                milestones.push(json!({"label": "Exposure", "at": observation["observedAt"]}));
                continue;
            }
            let label = match (media, index) {
                (Media::Ztf(_), 0) => "Optical candidate",
                (Media::Ztf(_), _) => "New observation",
                _ => "ZTF detection",
            };
            milestones.push(json!({"label": label, "at": observation["availableAt"]}));
        }
        let locations = sky
            .current
            .iter()
            .map(|cone| locate(cone))
            .collect::<Result<Vec<_>, _>>()?;
        let layers = sky
            .eligible
            .iter()
            .map(|cone| {
                let mut item = locate(cone)?;
                item["circle"] = json!(SmallCircle::from_position(cone.position));
                item["refines"] = json!(cone.position.refines);
                Ok(item)
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let reason = locations
            .is_empty()
            .then_some("No stationary J2000 point in the eligible reports");
        events.push(json!({
            "name": name, "mission": mission, "type": "X-ray transient",
            "openedAt": opened_at, "instruments": instruments,
            "position": selected.map(locate).transpose()?,
            "directions": locations, "fieldLayers": layers, "unmappedReason": reason,
            "reports": reports, "detections": detections
        }));
    }
    if observed.is_none()
        && events.iter().any(|event| {
            event["detections"]
                .as_array()
                .is_some_and(|rows| !rows.is_empty())
        })
    {
        for arrival in media.changes(cutoff) {
            let label = if media.is_demo() {
                if milestones.iter().any(|m| m["at"] == arrival) {
                    continue;
                }
                "ZTF preview update"
            } else if matches!(media, Media::Irsa(_)) {
                "IRSA packet check"
            } else {
                "Synthetic images"
            };
            milestones.push(json!({"label": label, "at": arrival}));
        }
    }
    milestones.sort_by_key(|m| m["at"].as_i64());
    // Opaque handles for this frozen input and rule set. Keep the optional
    // local preview installation distinct from the image-free fallback.
    let revision = match media {
        Media::Pilot => "p1",
        Media::Synthetic(_) => "s1",
        Media::Ztf(None) => "d1",
        Media::Ztf(Some(_)) => "z1",
        Media::Irsa(package) => package.revision(),
    };
    let mut view = json!({
        "at": at, "start": start, "windowEnd": window_end, "end": end, "fov": 90,
        "source": source, "revision": revision, "events": events, "markers": markers, "milestones": milestones
    });
    if let Some(t) = observed {
        view["observed"] = json!(t);
    }
    serde_json::to_vec(&view).map_err(|_| Error::InvalidFixture)
}
