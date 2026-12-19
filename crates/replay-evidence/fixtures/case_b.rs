//! Independent, English paraphrases of the factual selection in
//! docs/acceptance.md (Case B) and docs/data-sources.md (GCN).
//! The titles and sentences below are ours. No original text or offsets.
//! Group values and individual citation numbers are not in the selection.
use super::{Notice, Source};

pub const PUBLICATION: Notice = Notice {
    number: "46458",
    public_by: "2026-12-16T12:09:04.400Z",
    source: "https://gcn.nasa.gov/circulars/46458",
    evidence: "Independently supplied publication metadata, without text",
};

const VT_TITLE: &str = "SVOM/VT measurement of GRB 261216B";
const VT_POINT: &str = "GRB 261216B: SVOM/VT RA 303.73743 deg, Dec +81.77884 deg (J2000).";

pub const V1: Source = Source {
    number: "46458",
    version: Some("1"),
    public_by: "2026-12-16T12:09:04.400Z",
    original: Some("https://gcn.nasa.gov/circulars/46458/1"),
    version_evidence: Some("https://gcn.nasa.gov/circulars/46458/1.json"),
    passage: "SVOM/VT localization",
    subject: VT_TITLE,
    body: VT_POINT,
    contextual_references: false,
};

pub const V2: Source = Source {
    number: "46458",
    version: Some("2"),
    public_by: "2026-12-16T13:08:16.224Z",
    original: Some("https://gcn.nasa.gov/circulars/46458"),
    version_evidence: Some("https://gcn.nasa.gov/circulars/46458.json"),
    passage: "SVOM/VT localization",
    subject: VT_TITLE,
    body: VT_POINT,
    contextual_references: false,
};

pub const TRIGGER: Source = Source {
    number: "46456",
    version: None,
    public_by: "2026-12-16T11:28:49.550Z",
    original: Some("https://gcn.nasa.gov/circulars/46456"),
    version_evidence: None,
    passage: "SVOM trigger and follow-up",
    subject: "SVOM observations of GRB 261216B",
    body: "GRB 261216B: SVOM/ECLAIRs triggered. GRB 261216B: SVOM/MXT followed up.",
    contextual_references: false,
};
pub const OPTICAL: Source = Source {
    number: "46457",
    public_by: "2026-12-16T11:46:29.434Z",
    original: Some("https://gcn.nasa.gov/circulars/46457"),
    passage: "COLIBRÍ candidate",
    subject: "Optical follow-up of GRB 261216B",
    body: "GRB 261216B: COLIBRÍ reported an optical candidate.",
    ..TRIGGER
};
pub const PAIR: Source = Source {
    number: "46462",
    public_by: "2026-12-16T13:58:48.358Z",
    original: Some("https://gcn.nasa.gov/circulars/46462"),
    passage: "Paired subject and its contextual references",
    subject: "EP261216a and GRB 261216B are paired",
    body: "The report cites earlier work in connection with this pairing.",
    contextual_references: true,
    ..TRIGGER
};
pub const COMPARISON: Source = Source {
    original: None,
    passage: "Synthetic comparison substituted for the pairing",
    subject: "EP261216a compared with GRB 261216B",
    ..PAIR
};
pub const REFINEMENT: Source = Source {
    number: "46479",
    public_by: "2026-12-18T10:25:28.435Z",
    original: Some("https://gcn.nasa.gov/circulars/46479"),
    passage: "Refined FXT position",
    subject: "FXT refinement for EP261216a",
    body: "EP261216a: EP/FXT RA 303.7429 deg, Dec +81.7794 deg (J2000), radius 10 arcsec at 90% confidence.",
    ..TRIGGER
};

pub const RECEIPTS: &[(&str, Source)] = &[
    ("2026-12-16T13:20:00Z", V2),
    ("2026-12-16T13:25:00Z", V1),
    ("2026-12-16T13:30:00Z", V2),
];

// Entirely invented. The revised FXT centre moves after a publication
// delay while the independent VT point stays put.
const POINT: Source = Source {
    number: "81",
    version: Some("1"),
    public_by: "2026-12-16T12:00:00Z",
    original: None,
    version_evidence: None,
    passage: "Synthetic stationary point",
    subject: "Optical observation",
    body: "EP260101a: SVOM/VT RA 10 deg, Dec 0 deg (J2000).",
    contextual_references: false,
};
const REGION: Source = Source {
    number: "82",
    passage: "Synthetic circular localization",
    subject: "X-ray observation",
    body: "EP260101a: EP/FXT RA 10.001 deg, Dec 0 deg (J2000), radius 10 arcsec.",
    ..POINT
};
pub const AMENDMENT: &[(&str, Source)] = &[
    ("2026-12-16T12:05:00Z", POINT),
    ("2026-12-16T12:06:00Z", REGION),
    (
        "2026-12-16T14:00:00Z",
        Source {
            version: Some("2"),
            public_by: "2026-12-16T12:30:00Z",
            body: "EP260101a: EP/FXT RA 11 deg, Dec 0 deg (J2000), radius 10 arcsec.",
            ..REGION
        },
    ),
    (
        "2026-12-16T15:00:00Z",
        Source {
            version: Some("3"),
            public_by: "2026-12-16T14:30:00Z",
            ..REGION
        },
    ),
];
