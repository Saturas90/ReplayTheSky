//! Attributed factual selections. The delivery schedule is entirely synthetic.
pub mod archive;
pub mod irsa;
pub mod media;
pub mod ztf;

use crate::core::{Delivery, Request};

const FIRST_RECEIPT: &str = "2026-03-22T08:00:00Z";
const SECOND_RECEIPT: &str = "2026-03-26T08:00:00Z";
const PILOT_ALERT: &str = "2026-03-21T13:05:00Z";

fn delivery(at: &str, request: Request, bytes: &'static [u8]) -> Delivery<'static> {
    Delivery {
        received_at: at.parse().expect("fixed Case A UTC instant"),
        request,
        bytes,
    }
}

fn first_epoch(alert: &str) -> Vec<Delivery<'static>> {
    vec![
        delivery(
            alert,
            Request::Circular("44068".into()),
            include_bytes!("../../../../fixtures/a/evidence/44068.json"),
        ),
        delivery(
            "2026-03-22T04:35:00Z",
            Request::Circular("44075".into()),
            include_bytes!("../../../../fixtures/a/evidence/44075.json"),
        ),
        delivery(
            FIRST_RECEIPT,
            Request::Cone("GCN/44075/FXT".into()),
            include_bytes!("../../../../fixtures/a/evidence/cone.json"),
        ),
        delivery(
            FIRST_RECEIPT,
            Request::History("ZTF26aaonmha".into()),
            include_bytes!("../../../../fixtures/a/evidence/march22.json"),
        ),
        delivery(
            "2026-03-22T23:10:00Z",
            Request::Circular("44084".into()),
            include_bytes!("../../../../fixtures/a/evidence/44084.json"),
        ),
    ]
}

pub fn pilot() -> Vec<Delivery<'static>> {
    first_epoch(PILOT_ALERT)
}

fn both_epochs(alert: &str) -> Vec<Delivery<'static>> {
    let mut schedule = first_epoch(alert);
    schedule.push(delivery(
        SECOND_RECEIPT,
        Request::History("ZTF26aaonmha".into()),
        include_bytes!("../../../../fixtures/a/evidence/march26.json"),
    ));
    schedule
}

pub fn two_epochs() -> Vec<Delivery<'static>> {
    both_epochs(PILOT_ALERT)
}

/// The UI demo delivers the first circular three minutes before the pilot control.
pub fn ui_demo() -> Vec<Delivery<'static>> {
    both_epochs("2026-03-21T13:02:00Z")
}
