//! Closed set of six original, labelled 128 × 128 PNG controls. No provider pixels.
use crate::core::correlation::DetectionKey;
use crate::core::media::{Kind, ZtfRaster};
use crate::core::time::{Format, Rounding, Scale, Tai, Time};
use crate::core::{Detection, TimeBasis};
use sha2::{Digest, Sha256};

pub(super) const OBJECT: &str = "ZTF26aaonmha";
pub(super) const FIRST: &str = "3367316265315015017";
pub(super) const SECOND: &str = "3371321755315015006";

pub fn releases() -> Vec<ZtfRaster<'static>> {
    fn trio(
        candid: &'static str,
        utc: &str,
        [template, science, difference]: [&'static [u8]; 3],
    ) -> [ZtfRaster<'static>; 3] {
        let received_at = utc.parse().expect("fixed synthetic image receipt");
        [
            (Kind::Template, template),
            (Kind::Science, science),
            (Kind::Difference, difference),
        ]
        .map(|(kind, bytes)| ZtfRaster {
            detection: DetectionKey {
                object_id: OBJECT,
                candid,
            },
            received_at,
            kind,
            bytes,
        })
    }
    [
        trio(
            FIRST,
            "2026-03-22T08:05:00Z",
            [
                include_bytes!("../../../../../fixtures/a/media/22-template.png"),
                include_bytes!("../../../../../fixtures/a/media/22-science.png"),
                include_bytes!("../../../../../fixtures/a/media/22-difference.png"),
            ],
        ),
        trio(
            SECOND,
            "2026-03-26T08:05:00Z",
            [
                include_bytes!("../../../../../fixtures/a/media/26-template.png"),
                include_bytes!("../../../../../fixtures/a/media/26-science.png"),
                include_bytes!("../../../../../fixtures/a/media/26-difference.png"),
            ],
        ),
    ]
    .concat()
}

pub(super) fn matches_exposure(d: &Detection) -> bool {
    if d.object_id != OBJECT || d.band != Some("g") {
        return false;
    }
    if !matches!(
        (d.candid.as_str(), d.jd.as_str()),
        (FIRST, "2461121.8162615998") | (SECOND, "2461125.8217592998")
    ) {
        return false;
    }
    let scale = match d.time_basis {
        TimeBasis::AssumedUtcForFixture => Scale::Utc,
    };
    let Some(at) = Tai::from_utc(d.observed_at) else {
        return false;
    };
    Time::parse(&d.jd, Format::Jd(scale), Rounding::Exact)
        .is_some_and(|jd| jd.earliest == at && jd.latest == at)
}

/// The manifest is independent of the delivery list, its order and its files.
/// Only byte-for-byte copies of the six reviewed PNGs may reach the browser.
pub fn verified(bytes: &[u8], kind: Kind, d: &Detection) -> bool {
    let expected = match (d.candid.as_str(), kind) {
        (FIRST, Kind::Template) => {
            "c0997c0899582d70c4717fba097c88f68a28da0d62b6142cf3eaac8988462889"
        }
        (FIRST, Kind::Science) => {
            "efe6366f450463cc3d800b4963bb9557109c0a14f5abe94604f98c7c54c488bd"
        }
        (FIRST, Kind::Difference) => {
            "2f54a7ce54e0828fb244c161baff07b04aed27c914a81edb02aa0da7300675b1"
        }
        (SECOND, Kind::Template) => {
            "92470d1747c9ebed67693a0cfc881007a0ac53e2b29b3c2a5546ca10b1c42075"
        }
        (SECOND, Kind::Science) => {
            "d99d31b7a9aaf09d138c8a11de8aefd69471f4b0d131cb9d24a70351579a75e3"
        }
        (SECOND, Kind::Difference) => {
            "a9c53c2102006fd09423a5a467b5a4fd568eff9f80e7bae13e47750858c12510"
        }
        _ => return false,
    };
    matches_exposure(d) && format!("{:x}", Sha256::digest(bytes)) == expected
}
