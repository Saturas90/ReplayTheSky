//! Offline map controls delivered together, never included in the live demo.
use crate::prefixes;
use replay_evidence::adapters::case_a;
use replay_evidence::core::{Delivery, Request};
use serde_json::{Value, json};
use std::error::Error;

pub fn controls() -> Result<String, Box<dyn Error>> {
    let mut schedule = case_a::pilot();
    let at = schedule[3].received_at;
    let point = |instrument: &str, ra: f64, dec: f64| {
        json!({
            "instrument": instrument, "frame": "J2000", "shape": "circle", "stationary": true,
            "raDeg": ra, "decDeg": dec, "radiusArcsec": 10, "confidence": 0.9, "approximate": false
        })
    };
    let mut incompatible = point("VT", 45., 45.);
    incompatible["frame"] = json!("B1950");
    let mut unknown = point("B", 244.002, 35.);
    unknown["radiusArcsec"] = Value::Null;
    let cases: [(&str, Vec<Value>); 7] = [
        ("Centre", vec![point("FXT", 180., 0.)]),
        ("North", vec![point("VT", 303.73743, 81.77884)]),
        ("Wrap A", vec![point("FXT", 359.999, -32.)]),
        ("Wrap B", vec![point("FXT", 0.001, -32.)]),
        ("Unlocated", vec![]),
        ("Old frame", vec![incompatible]),
        (
            "Rivals",
            vec![point("A", 244., 35.), point("A", 244.001, 35.), unknown],
        ),
    ];
    let mut ids = Vec::new();
    let mut bodies = Vec::new();
    for (i, (name, positions)) in cases.into_iter().enumerate() {
        let id = (80001 + i).to_string();
        let body = serde_json::to_vec(&json!({
            "event": name, "circularId": id, "positions": positions, "paragraph": "Synthetic control",
            "publishedAt": "2026-03-22T07:56:00Z", "paraphrase": "Synthetic map test"
        }))?;
        ids.push(id);
        bodies.push(body);
    }
    for (id, bytes) in ids.into_iter().zip(&bodies) {
        schedule.push(Delivery {
            request: Request::Circular(id),
            received_at: at,
            bytes,
        });
    }
    prefixes::at(&schedule, None, at.timestamp_millis())
}

pub fn field_controls() -> Result<String, Box<dyn Error>> {
    let receipt = "2026-03-22T08:00:00Z".parse()?;
    let fixtures = [
        ("81001", "Case B control", "VT", 303.73743, 81.77884),
        ("81002", "Case B control", "FXT", 303.7429, 81.7794),
        ("81003", "Pole control", "VT", 137., 90.),
    ]
    .into_iter().map(|(id, event, instrument, ra, dec)| {
        let body = serde_json::to_vec(&json!({
            "event": event, "circularId": id, "paragraph": "Synthetic field control",
            "publishedAt": "2026-03-22T07:56:00Z", "paraphrase": "Synthetic map test",
            "positions": [{
                "instrument": instrument, "frame": "J2000", "shape": "circle", "stationary": true,
                "raDeg": ra, "decDeg": dec, "radiusArcsec": 10, "confidence": 0.9, "approximate": false
            }]
        }))?;
        Ok((id, body))
    }).collect::<serde_json::Result<Vec<_>>>()?;
    let schedule: Vec<_> = fixtures
        .iter()
        .map(|(id, bytes)| Delivery {
            request: Request::Circular((*id).into()),
            received_at: receipt,
            bytes,
        })
        .collect();
    prefixes::at(&schedule, None, schedule[0].received_at.timestamp_millis())
}
