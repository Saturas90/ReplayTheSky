//! Offline process control for tests/workspace.mjs. No URL, body, clock
//! or synthetic mode is configurable from a browser request.
use replay_evidence::app::sync::{Failure, Reply, Request, Transport};
use replay_evidence::core::{
    UtcTime,
    lookup::{Lookup, PageState, Synthetic},
};
use std::io;

pub struct Script {
    clock: [UtcTime; 9],
    action: usize,
    step: usize,
}

impl Script {
    pub fn new() -> io::Result<Self> {
        let at = |s: &str| format!("2026-03-22T{s}Z").parse().map_err(io::Error::other);
        Ok(Self {
            clock: [
                at("04:33:00")?,
                at("04:35:00")?,
                at("08:00:00")?,
                at("08:01:00")?,
                at("08:01:05")?,
                at("08:02:00")?,
                at("08:02:05")?,
                at("08:03:00")?,
                at("08:03:05")?,
            ],
            action: 0,
            step: 0,
        })
    }

    pub fn advance(&mut self) {
        self.action = (self.action + 1).min(self.clock.len() - 1);
    }
}

impl Transport for Script {
    fn now(&self) -> UtcTime {
        self.clock[self.action]
    }

    fn fetch(&mut self, request: Request<'_>) -> Reply {
        let failure = |reason| Reply::Failed {
            reason,
            retry_after: None,
        };
        let page = |bytes: Vec<u8>, state, synthetic| Reply::Page {
            bytes,
            state,
            synthetic,
            validator: None,
        };
        self.step += 1;
        let cone = br#"[{"i:objectId":"ZTFtest","i:candid":111}]"#;
        let located = br#"[{"i:objectId":"ZTFtest","i:candid":123,"i:jd":2461121.82,
            "i:fid":1,"i:ra":149.9287,"i:dec":0.41845,"i:magpsf":19.8}]"#;
        match (self.action, self.step, request.query, request.page) {
            // A spatial row between two named histories. The final history
            // contests the same detection key only after an explicit retry.
            (1, 1, Lookup::Cone(circle), 1) if circle.radius_arcsec() == "9" => {
                page(cone.to_vec(), PageState::Last, None)
            }
            (1, 2, Lookup::History(object), 1) if object.as_str() == "ZTFfirst" => {
                let bytes = br#"[{"i:objectId":"ZTFfirst","i:candid":122,"i:jd":2461121.82,
                    "i:fid":1,"i:ra":149.92,"i:dec":0.41,"i:magpsf":17}]"#;
                page(bytes.to_vec(), PageState::Last, None)
            }
            (1, 3, Lookup::History(object), 1) if object.as_str() == "ZTFtest" => {
                page(located.to_vec(), PageState::Last, None)
            }
            (1, 4, Lookup::History(object), 1) if object.as_str() == "ZTFvariant" => {
                failure(Failure::Timeout)
            }
            (2, 5, Lookup::History(object), 1) if object.as_str() == "ZTFvariant" => {
                let bytes = br#"[{"i:objectId":"ZTFvariant","i:candid":123,"i:jd":2461121.82,
                    "i:fid":1,"i:ra":149.92,"i:dec":0.41,"i:magpsf":18}]"#;
                page(bytes.to_vec(), PageState::Last, None)
            }
            (1, 1, Lookup::Cone(_), 1) => page(b"[]".to_vec(), PageState::Last, None),
            (2, 2, Lookup::Cone(_), 1) => page(cone.to_vec(), PageState::Last, None),
            (2, 3, Lookup::History(object), 1) if object.as_str() == "ZTFtest" => {
                page(located.to_vec(), PageState::Last, None)
            }
            (3, 5, Lookup::History(_), 2) => failure(Failure::Timeout),
            (3, 4, Lookup::History(object), 1) | (4, 6, Lookup::History(object), 2)
                if object.as_str() == "ZTFnamed" =>
            {
                let (id, state) = if request.page == 1 {
                    ("3367316265315015017", PageState::More)
                } else {
                    ("3367316265315015018", PageState::Last)
                };
                let bytes = format!(
                    r#"[{{"i:objectId":"ZTFnamed","i:candid":{id},
                    "i:jd":2461121.81626,"i:fid":1,"i:ra":149.9287,"i:dec":0.41845,
                    "i:magpsf":19.7,"i:sigmapsf":0.1}}]"#
                );
                let Ok(at) = "2026-03-22T07:35:25Z".parse() else {
                    return failure(Failure::Format);
                };
                let synthetic = Synthetic {
                    start_utc_by_candid: [(id.to_owned(), at)].into(),
                    complete_bin_utc: Some(at),
                };
                page(bytes.into_bytes(), state, Some(synthetic))
            }
            // A different report contradicts the second page of ZTFnamed.
            (5, 7, Lookup::History(object), 1) if object.as_str() == "ZTFother" => {
                let bytes = br#"[{"i:objectId":"ZTFother","i:candid":3367316265315015018,
                    "i:jd":2461121.81626,"i:fid":1,"i:ra":149.92,"i:dec":0.41,"i:magpsf":17}]"#;
                page(bytes.to_vec(), PageState::More, None)
            }
            (5, 8, Lookup::History(_), 2) | (6, 9, Lookup::History(_), 2) => {
                failure(Failure::Timeout)
            }
            (7, 10, Lookup::History(_), 1) => Reply::Failed {
                reason: Failure::RateLimited,
                retry_after: Some(self.now() + chrono::TimeDelta::minutes(2)),
            },
            _ => failure(Failure::Provider),
        }
    }
}
