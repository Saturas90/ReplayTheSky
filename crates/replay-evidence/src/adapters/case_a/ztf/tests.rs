use super::*;
use crate::adapters::{case_a, snapshot};
use crate::core::correlation::evaluate;
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

// Change just one claim for each control, then put its original value back.
fn with_field<T>(
    document: &mut Value,
    path: &str,
    replacement: Value,
    inspect: impl FnOnce(&Value) -> TestResult<T>,
) -> TestResult<T> {
    let field = document
        .pointer_mut(path)
        .ok_or_else(|| format!("missing fixture field {path}"))?;
    let original = std::mem::replace(field, replacement);
    let result = inspect(document);
    *document
        .pointer_mut(path)
        .ok_or_else(|| format!("cannot restore {path}"))? = original;
    result
}

#[test]
fn sample_markers_without_a_package_match_the_image_free_demo() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing repository root")?
        .join("fixtures/ui");
    let package = Package::load(&root).ok_or("missing or invalid UI fixture package")?;
    let embedded = serde_json::to_value(sample_markers(None))?;
    assert_eq!(embedded.as_array().map(Vec::len), Some(8));
    assert_eq!(
        embedded[0],
        json!({"id":"DEMO-01","type":"X-ray","raDeg":173.0,"decDeg":-15.0,"synthetic":true})
    );
    assert_eq!(
        serde_json::to_value(sample_markers(Some(&package)))?,
        embedded
    );
    Ok(())
}

fn package_with_samples(file: Option<&[u8]>) -> TestResult<Package> {
    let manifest = br#"{
        "formatVersion":1,"mode":"demo","entries":[],
        "event":{"name":"EP260321a","knownFrom":"2026-03-21T13:02:00Z"}
    }"#;
    Package::decode(manifest, |_, _| file.map(Vec::from))
        .ok_or_else(|| "could not decode sample package".into())
}

#[test]
fn sample_layer_is_bounded_and_exposes_only_map_fields() -> TestResult {
    let mut markers = (0..1000)
        .map(|i| {
            json!({
                "id":format!(" M-{i} "),"type":"Gamma-ray","synthetic":true,
                "raDeg":0,"decDeg":-90,"source":"private"
            })
        })
        .collect::<Vec<_>>();
    markers[999]["id"] = json!("x".repeat(128));
    markers[999]["raDeg"] = json!(359.99);
    markers[999]["decDeg"] = json!(90);
    let load = |rows: &[Value]| -> TestResult<Package> {
        let file = serde_json::to_vec(&json!({"synthetic":true,"markers":rows}))?;
        package_with_samples(Some(&file))
    };
    let package = load(&markers)?;
    let samples = sample_markers(Some(&package));
    assert_eq!(samples.len(), 1000);
    assert_eq!(
        serde_json::to_value(&samples[0])?,
        json!({"id":"M-0","type":"Gamma-ray","synthetic":true,"raDeg":0.0,"decDeg":-90.0})
    );
    markers.push(json!({"id":"M-1000","type":"Optical","synthetic":true,"raDeg":2,"decDeg":0}));
    assert!(sample_markers(Some(&load(&markers)?)).is_empty());
    Ok(())
}

#[test]
fn missing_or_invalid_sample_data_disables_only_the_optional_layer() -> TestResult {
    let marker = r#"{"id":"M","type":"X-ray","synthetic":true,"raDeg":15,"decDeg":3}"#;
    let positional = format!("[true,[{marker}]]");
    let duplicate = format!(r#"{{"synthetic":true,"synthetic":true,"markers":[{marker}]}}"#);
    for file in [
        None,
        Some(b"{" as &[u8]),
        Some(positional.as_bytes()),
        Some(duplicate.as_bytes()),
    ] {
        assert!(sample_markers(Some(&package_with_samples(file)?)).is_empty());
    }
    let mut valid = json!({"synthetic":true,"markers":[
        {"id":"M","type":"Optical","synthetic":true,"raDeg":12,"decDeg":-2},
        {"id":"N","type":"X-ray","synthetic":true,"raDeg":15,"decDeg":3}
    ]});
    for (path, bad) in [
        ("/synthetic", json!(false)),
        ("/markers/1/synthetic", json!(false)),
        ("/markers/1/synthetic", json!("true")),
        ("/markers/1/id", json!(" ")),
        ("/markers/1/id", json!(" M ")),
        ("/markers/1/id", json!("EP260321a")),
        ("/markers/1/id", json!("x".repeat(129))),
        ("/markers/1/id", json!("N\u{0}X")),
        ("/markers/1/type", json!("Radio")),
        ("/markers/1/raDeg", json!(-0.1)),
        ("/markers/1/raDeg", json!(360)),
        ("/markers/1/decDeg", json!(-90.1)),
        ("/markers/1/decDeg", json!(90.1)),
        ("/markers/1", json!(["N", "X-ray", 15, 3, true])),
    ] {
        let package = with_field(&mut valid, path, bad, |file| {
            package_with_samples(Some(&serde_json::to_vec(file)?))
        })?;
        assert!(sample_markers(Some(&package)).is_empty(), "{path}");
    }
    Ok(())
}

#[test]
#[ignore = "requires private .local/demo inputs, read only"]
fn local_binding_rejects_relabelled_bytes_and_respects_each_receipt() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .ok_or("missing repository root")?
        .join(".local/demo");
    let raw = String::from_utf8(
        read(&root.join("replay.json"), 256 * 1024)
            .ok_or("missing or invalid local replay manifest")?,
    )?;
    let mut original: Value = serde_json::from_str(&raw)?;
    let load_raw = |manifest: &[u8], swap: bool| {
        Package::decode(manifest, |name, limit| {
            let file = if swap && name == "cutouts/3367316265315015017_Science.png" {
                "cutouts/3371321755315015006_Science.png"
            } else {
                name
            };
            read(&root.join(file), limit)
        })
        .ok_or("could not load test manifest")
    };
    let load = |manifest: &Value, swap| -> Result<Package, Box<dyn std::error::Error>> {
        Ok(load_raw(&serde_json::to_vec(manifest)?, swap)?)
    };
    let schedule = case_a::two_epochs();
    let preview = |package: &Package, cutoff: &str| -> Result<_, Box<dyn std::error::Error>> {
        let prefix = snapshot(&schedule, cutoff.parse()?)?;
        let evaluation = evaluate(&prefix);
        let d = evaluation.detections[0].variants[0].measurement;
        Ok(
            Kind::ALL.map(|kind| match package.select(&evaluation, d, kind) {
                Slot::Missing => "unavailable".to_owned(),
                Slot::Ambiguous => "ambiguous".to_owned(),
                Slot::Invalid => "invalid".to_owned(),
                Slot::Image(image) => image.received_at.format("%H:%M:%S").to_string(),
            }),
        )
    };
    let first = "2026-03-22T08:00:00Z";
    let later = "2026-03-22T08:01:00Z";
    let last = "2026-03-22T08:02:00Z";
    // Keep these tokens out of Value, which rounds both mismatches away.
    for (coordinate, replacement, expected) in [
        ("149.9287041", "149.92870410000000001", "invalid"),
        ("0.4184451", "0.418445100000000001", "invalid"),
        ("149.9287041", "14992870410e-8", "08:00:00"),
        ("0.4184451", "0.41844510", "08:00:00"),
    ] {
        let changed = raw.replacen(coordinate, replacement, 1);
        assert!(changed != raw, "missing coordinate {coordinate}");
        assert_eq!(
            preview(&load_raw(changed.as_bytes(), false)?, first)?,
            [expected; 3],
            "{replacement}"
        );
    }
    let failed = ["08:00:00", "invalid", "08:00:00"];
    assert_eq!(preview(&load(&original, true)?, first)?, failed);
    let digest = original["entries"][4]["cutouts"][1]["sha256"].clone();
    let swapped = with_field(
        &mut original,
        "/entries/2/cutouts/1/sha256",
        digest,
        |manifest| load(manifest, true),
    )?;
    assert_eq!(preview(&swapped, first)?, failed);
    // Keep the correct bytes and change only one claim to the other exposure's value.
    for field in ["sha256", "sourceUrl"] {
        let other = original["entries"][4]["cutouts"][1][field].clone();
        let package = with_field(
            &mut original,
            &format!("/entries/2/cutouts/1/{field}"),
            other,
            |manifest| load(manifest, false),
        )?;
        assert_eq!(preview(&package, first)?, failed, "{field}");
    }
    for (field, bad) in [
        (
            "sourceUrl",
            "https://api.ztf.fink-portal.org/api/v1/cutouts?objectId=ZTF26aaonmha",
        ),
        ("path", "../cutouts/3367316265315015017_Science.png"),
    ] {
        let package = with_field(
            &mut original,
            &format!("/entries/2/cutouts/1/{field}"),
            json!(bad),
            |manifest| load(manifest, false),
        )?;
        assert_eq!(preview(&package, first)?, failed);
    }
    for (path, bad) in [
        ("/source/candid", json!(3367316265315015017_u64)),
        ("/source/candid", json!("3367316265315015018")),
        ("/source/objectId", json!("other")),
        ("/observedAt", json!("2026-03-22T07:35:26Z")),
        ("/band", json!("r")),
    ] {
        let package = with_field(
            &mut original,
            &format!("/entries/2{path}"),
            bad,
            |manifest| load(manifest, false),
        )?;
        assert!(
            preview(&package, first)?
                .iter()
                .all(|s| s == "unavailable" || s == "invalid")
        );
    }
    let mut delayed = original;
    let row = &mut delayed["entries"][2];
    row["availableAt"] = json!(later);
    row["cutouts"][1]["availableAt"] = json!(last);
    let mut duplicate = row["cutouts"][2].clone();
    duplicate["availableAt"] = json!(last);
    row["cutouts"]
        .as_array_mut()
        .ok_or("missing cutout array")?
        .push(duplicate);
    let package = load(&delayed, false)?;
    assert_eq!(preview(&package, first)?, ["unavailable"; 3]);
    assert_eq!(
        preview(&package, later)?,
        ["08:01:00", "unavailable", "08:01:00"]
    );
    assert_eq!(
        preview(&package, last)?,
        ["08:01:00", "08:02:00", "ambiguous"]
    );
    Ok(())
}
