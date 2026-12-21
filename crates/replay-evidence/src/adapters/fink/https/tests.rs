use super::*;
use crate::core::lookup::{Circle, ObjectId};
use crate::{adapters::https::permitted, app::MAX_DATA_BYTES};
use http::Response as Wire;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn receive(
    builder: http::response::Builder,
    bytes: Vec<u8>,
    conditional: bool,
) -> TestResult<Reply> {
    let now = "2026-03-22T04:35:00Z".parse::<UtcTime>()?;
    let validator = Validator::ETag(r#""abc""#.into());
    Ok(run(
        Duration::from_secs(10),
        response_body(
            builder.body(bytes)?.into(),
            conditional.then_some(&validator),
            now,
        ),
    ))
}

#[test]
fn rejects_special_destinations_and_never_uses_an_alternate_port() -> TestResult {
    for addr in [
        "0.9.9.9:443",
        "10.3.2.1:443",
        "127.1.1.1:443",
        "100.127.255.255:443",
        "169.254.169.254:443",
        "172.31.0.1:443",
        "192.0.0.9:443",
        "192.0.2.1:443",
        "192.31.196.1:443",
        "192.52.193.1:443",
        "192.88.99.2:443",
        "192.168.1.1:443",
        "192.175.48.1:443",
        "198.18.1.1:443",
        "198.19.1.1:443",
        "198.51.100.1:443",
        "203.0.113.1:443",
        "224.0.0.1:443",
        "255.255.255.255:443",
        "[::1]:443",
        "[::ffff:127.0.0.1]:443",
        "[64:ff9b::a00:1]:443",
        "8.8.8.8:80",
    ] {
        assert!(!permitted(&addr.parse()?), "{addr}");
    }
    assert!(permitted(&"8.8.8.8:443".parse()?));
    Ok(())
}

#[test]
fn exact_query_and_scoped_validator_on_the_fixed_https_authority() -> TestResult {
    let client = Client::builder().no_proxy().build()?;
    let cone = Lookup::Cone(Circle {
        centre_deg: ["14.00000000000000001".into(), "-2".into()],
        radius_arcsec: "10".into(),
    });
    let req = get(&client, &cone, Some(&Validator::ETag(r#"W/"abc""#.into())))
        .map_err(|why| format!("failed to build Fink request: {why:?}"))?;
    assert_eq!(
        req.url().as_str(),
        "https://api.ztf.fink-portal.org/api/v1/conesearch?ra=14.00000000000000001&dec=-2&radius=10&output-format=json"
    );
    assert_eq!(req.method(), "GET");
    assert_eq!(req.headers()[IF_NONE_MATCH], r#"W/"abc""#);
    assert_eq!(req.headers()[ACCEPT_ENCODING], "identity");
    let history = Lookup::History(ObjectId("ZTFtest".into()));
    let date = "Sun, 22 Mar 2026 04:35:00 GMT";
    let req = get(
        &client,
        &history,
        Some(&Validator::LastModified(date.into())),
    )
    .map_err(|why| format!("failed to build Fink request: {why:?}"))?;
    assert_eq!(req.headers()[IF_MODIFIED_SINCE], date);
    assert_eq!(req.url().path(), "/api/v1/objects");
    let pairs: std::collections::BTreeMap<_, _> = req.url().query_pairs().collect();
    assert_eq!(pairs["objectId"], "ZTFtest");
    assert_eq!(pairs["output-format"], "json");
    assert!(pairs["columns"].split(',').any(|s| s == "i:objectId"));
    assert!(get(&client, &history, Some(&Validator::ETag("*".into()))).is_err());
    assert!(matches!(
        FinkHttps.fetch(Request {
            query: &history,
            page: 2,
            timeout: Duration::ZERO,
            validator: None
        }),
        Reply::Failed {
            reason: Failure::Format,
            ..
        }
    ));
    Ok(())
}

#[test]
fn statuses_and_retry_delays_are_preserved_without_replaying_provider_content() -> TestResult {
    for (status, reason) in [
        (202, Failure::Pending),
        (206, Failure::Format),
        (301, Failure::Redirect),
        (307, Failure::Redirect),
        (304, Failure::Format),
        (401, Failure::Denied),
        (403, Failure::Denied),
        (408, Failure::Timeout),
        (429, Failure::RateLimited),
        (503, Failure::Server(503)),
        (404, Failure::Provider),
    ] {
        let reply = receive(
            Wire::builder()
                .status(status)
                .header(LOCATION, "https://127.0.0.1/")
                .header(RETRY_AFTER, "120"),
            b"private".to_vec(),
            false,
        )?;
        let Reply::Failed {
            reason: actual,
            retry_after,
        } = reply
        else {
            panic!("Unexpected reply for {status}")
        };
        assert_eq!(actual, reason, "{status}");
        if reason.transient() {
            assert_eq!(
                retry_after,
                Some("2026-03-22T04:37:00Z".parse::<UtcTime>()?)
            );
        }
    }
    let reply = receive(
        Wire::builder()
            .status(429)
            .header(RETRY_AFTER, "Sun, 22 Mar 2026 04:38:00 GMT"),
        vec![],
        false,
    )?;
    let expected = "2026-03-22T04:38:00Z".parse::<UtcTime>()?;
    assert!(matches!(reply, Reply::Failed {retry_after:Some(at),..} if at == expected));
    assert!(matches!(
        receive(Wire::builder().status(304), vec![], true)?,
        Reply::NotModified
    ));
    assert!(matches!(
        receive(
            Wire::builder().status(304).header(ETAG, r#""other""#),
            vec![],
            true
        )?,
        Reply::Failed {
            reason: Failure::Format,
            ..
        }
    ));
    Ok(())
}

#[test]
fn next_link_marks_even_an_empty_page_as_incomplete_without_following_it() -> TestResult {
    let unrelated = Wire::builder()
        .header(CONTENT_TYPE, "application/json")
        .header(LINK, r#"<a;rel=next;v>; rel="prev"; title="a;rel=next;v""#);
    assert!(matches!(
        receive(unrelated, b"[]".to_vec(), false)?,
        Reply::Page {
            state: PageState::Last,
            ..
        }
    ));
    for next in [
        r#"<https://127.0.0.1/private>; rel=next"#,
        r#"<a>; rel="prev", <b>; title="more"; REL = "alternate Next""#,
    ] {
        let response = Wire::builder()
            .header(CONTENT_TYPE, "application/json")
            .header(LINK, r#"<a>; rel="self""#)
            .header(LINK, next);
        assert!(matches!(receive(response, b"[]".to_vec(), false)?,
            Reply::Page {state:PageState::Truncated,bytes,..} if bytes==b"[]"));
        // Even the original validator cannot prove that the old complete
        // representation covers a newly advertised continuation.
        let revalidated = Wire::builder()
            .status(304)
            .header(ETAG, r#""abc""#)
            .header(LINK, r#"<a>; rel="self""#)
            .header(LINK, next);
        assert!(matches!(
            receive(revalidated, vec![], true)?,
            Reply::Failed {
                reason: Failure::Format,
                ..
            }
        ));
    }
    Ok(())
}

#[test]
fn accepts_only_bounded_identity_json_and_keeps_raw_tokens() -> TestResult {
    let builder = || Wire::builder().header(CONTENT_TYPE, "application/json; charset=utf-8");
    for invalid in [
        builder().header(CONTENT_ENCODING, "gzip"),
        builder()
            .header(CONTENT_ENCODING, "identity")
            .header(CONTENT_ENCODING, "br"),
        builder().header(TRANSFER_ENCODING, "gzip, chunked"),
        builder().header(CONTENT_RANGE, "bytes 0-5/10"),
        Wire::builder().header(CONTENT_TYPE, "text/html"),
        Wire::builder().header(CONTENT_TYPE, "application/json; charset=utf-16"),
    ] {
        assert!(matches!(
            receive(invalid, b"[]".to_vec(), false)?,
            Reply::Failed {
                reason: Failure::Format,
                ..
            }
        ));
    }
    assert!(matches!(
        receive(builder(), vec![0; MAX_DATA_BYTES + 1], false)?,
        Reply::Failed {
            reason: Failure::Oversize,
            ..
        }
    ));
    let mut data = br#"[{"i:candid":3367316265315015017}]"#.to_vec();
    data.resize(MAX_DATA_BYTES, b' ');
    let reply = receive(builder().header(ETAG, r#""abc""#), data, false)?;
    let Reply::Page {
        bytes,
        synthetic: None,
        validator: Some(Validator::ETag(tag)),
        state: PageState::Last,
    } = reply
    else {
        panic!("Expected an unmodified page")
    };
    assert_eq!(bytes.len(), MAX_DATA_BYTES);
    assert!(bytes.starts_with(br#"[{"i:candid":3367316265315015017}]"#));
    assert_eq!(tag, r#""abc""#);
    Ok(())
}

/// No Content-Length. Stall after the first chunk or cross the byte limit.
struct Stream {
    stall: bool,
    sent: usize,
}

impl http_body::Body for Stream {
    type Data = &'static [u8];
    type Error = std::convert::Infallible;
    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        if self.sent > MAX_DATA_BYTES {
            return std::task::Poll::Ready(None);
        }
        if self.sent > 0 && self.stall {
            return std::task::Poll::Pending;
        }
        self.sent += 8192;
        std::task::Poll::Ready(Some(Ok(http_body::Frame::data(&[b' '; 8192]))))
    }
}

#[test]
fn chunked_bodies_still_obey_the_byte_limit_and_the_original_deadline() -> http::Result<()> {
    for (stall, expected) in [(true, Failure::Timeout), (false, Failure::Oversize)] {
        let stream = reqwest::Body::wrap(Stream { stall, sent: 0 });
        let response = Wire::builder()
            .header(CONTENT_TYPE, "application/json")
            .header(TRANSFER_ENCODING, "chunked")
            .body(stream)?
            .into();
        let timeout = if stall {
            Duration::from_millis(10)
        } else {
            Duration::from_secs(10)
        };
        let reply = run(timeout, response_body(response, None, FinkHttps.now()));
        assert!(matches!(reply, Reply::Failed {reason,..} if reason == expected));
    }
    Ok(())
}
