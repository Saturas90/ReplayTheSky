//! The two adapters provide their own fixed authorities, typed URLs and
//! representation scopes. Never put response text or headers in diagnostics.
use crate::app::{
    MAX_DATA_BYTES,
    sync::{Failure, Validator},
};
use crate::core::UtcTime;
use chrono::TimeDelta;
use reqwest::{Client, RequestBuilder, Response, header::*, redirect, retry};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

pub(super) fn run<T>(
    timeout: Duration,
    work: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    let deadline = Instant::now() + timeout.min(Duration::from_secs(10));
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return Err(Failure::Transport);
    };
    let result = runtime.block_on(async { timeout_at(deadline, work).await });
    // A timed-out system resolver may still be returning addresses on a
    // blocking worker. Discard its result and never wait for it on shutdown.
    runtime.shutdown_background();
    match result {
        Ok(reply) if Instant::now() < deadline => reply,
        _ => Err(Failure::Timeout),
    }
}

// Permit only unicast IPv4 outside the IANA IPv4 Special-Purpose Address
// Registry. This also excludes IPv6 translation and embedded IPv4 forms.
pub(super) fn permitted(addr: &SocketAddr) -> bool {
    let SocketAddr::V4(addr) = addr else {
        return false;
    };
    addr.port() == 443
        && !matches!(
            addr.ip().octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 31, 196, _]
                | [192, 52, 193, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [192, 175, 48, _]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
        )
}

pub(super) fn network(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

pub(super) async fn pinned(host: &'static str) -> Result<Client, Failure> {
    let addr = tokio::net::lookup_host((host, 443))
        .await
        .map_err(|_| Failure::Transport)?
        .find(permitted)
        .ok_or(Failure::Transport)?;
    // A fresh client binds the same DNS answer to the connection while
    // retaining the exact HTTPS authority for TLS certificate checks.
    Client::builder()
        .https_only(true)
        .http1_only()
        .resolve(host, addr)
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .redirect(redirect::Policy::none())
        .retry(retry::never())
        .build()
        .map_err(network)
}

pub(super) fn get(
    request: RequestBuilder,
    media: &'static str,
    validator: Option<&Validator>,
) -> Result<reqwest::Request, Failure> {
    let mut get = request
        .header(ACCEPT, media)
        .header(ACCEPT_ENCODING, "identity");
    if let Some(validator) = validator {
        if !validator.valid() {
            return Err(Failure::Format);
        }
        get = match validator {
            Validator::ETag(tag) => get.header(IF_NONE_MATCH, tag),
            Validator::LastModified(at) => get.header(IF_MODIFIED_SINCE, at),
        }
    }
    get.build().map_err(network)
}

fn single(headers: &HeaderMap, key: HeaderName) -> Option<&str> {
    let all = headers.get_all(key);
    let mut values = all.iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

fn retry_after(value: &str, now: UtcTime) -> Option<UtcTime> {
    if !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()) {
        // An unrepresentable delay must never shorten the provider's wait
        // to the default backoff or make the journal impossible to write.
        let end: UtcTime = "9999-12-31T23:59:59Z".parse().ok()?;
        return Some(
            value
                .parse::<i64>()
                .ok()
                .and_then(TimeDelta::try_seconds)
                .and_then(|d| now.checked_add_signed(d))
                .unwrap_or(end)
                .min(end),
        );
    }
    httpdate::parse_http_date(value).ok().map(UtcTime::from)
}

fn supported(text: &str, media: &str) -> bool {
    let mut parts = text.split(';').map(str::trim);
    if !parts.next().is_some_and(|s| s.eq_ignore_ascii_case(media)) {
        return false;
    }
    match (parts.next(), parts.next()) {
        (None, None) => true,
        (Some(parameter), None) => parameter.split_once('=').is_some_and(|(key, value)| {
            key.trim().eq_ignore_ascii_case("charset")
                && ["utf-8", "\"utf-8\""]
                    .iter()
                    .any(|expected| value.trim().eq_ignore_ascii_case(expected))
        }),
        _ => false,
    }
}

pub(super) enum Received {
    Data {
        bytes: Vec<u8>,
        validator: Option<Validator>,
    },
    NotModified,
    Failed {
        reason: Failure,
        retry_after: Option<UtcTime>,
    },
}

pub(super) async fn receive(
    mut response: Response,
    media: &'static str,
    conditional: Option<&Validator>,
    now: UtcTime,
) -> Result<Received, Failure> {
    let headers = response.headers();
    let identity = |name: HeaderName, expected: &str| {
        !headers.contains_key(&name)
            || single(headers, name).is_some_and(|s| s.eq_ignore_ascii_case(expected))
    };

    let valid_encoding = identity(CONTENT_ENCODING, "identity")
        && identity(TRANSFER_ENCODING, "chunked")
        && !headers.contains_key(CONTENT_RANGE);
    let valid_type = single(headers, CONTENT_TYPE).is_some_and(|s| supported(s, media));
    let reason = match response.status().as_u16() {
        200 => None,
        202 => Some(Failure::Pending),
        304 => {
            let (field, expected) = match conditional {
                Some(Validator::ETag(tag)) => (ETAG, tag),
                Some(Validator::LastModified(at)) => (LAST_MODIFIED, at),
                None => return Err(Failure::Format),
            };
            if !valid_encoding
                || (headers.contains_key(CONTENT_TYPE) && !valid_type)
                || (headers.contains_key(&field) && single(headers, field) != Some(expected))
            {
                return Err(Failure::Format);
            }
            return Ok(Received::NotModified);
        }
        206 => Some(Failure::Format),
        300..=399 => Some(Failure::Redirect),
        401 | 403 | 407 | 451 => Some(Failure::Denied),
        408 => Some(Failure::Timeout),
        413 => Some(Failure::Oversize),
        429 => Some(Failure::RateLimited),
        code @ 500..=599 => Some(Failure::Server(code)),
        _ => Some(Failure::Provider),
    };
    if let Some(reason) = reason {
        return Ok(Received::Failed {
            reason,
            retry_after: headers
                .get_all(RETRY_AFTER)
                .iter()
                .filter_map(|s| retry_after(s.to_str().ok()?, now))
                .max(),
        });
    }

    if !valid_encoding || !valid_type {
        return Err(Failure::Format);
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_DATA_BYTES as u64)
    {
        return Err(Failure::Oversize);
    }

    let validator = single(headers, ETAG)
        .map(|s| Validator::ETag(s.to_owned()))
        .filter(Validator::valid)
        .or_else(|| {
            single(headers, LAST_MODIFIED)
                .map(|s| Validator::LastModified(s.to_owned()))
                .filter(Validator::valid)
        });
    let mut bytes = vec![];
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if chunk.len() > MAX_DATA_BYTES - bytes.len() {
            return Err(Failure::Oversize);
        }
        bytes.extend_from_slice(&chunk)
    }

    Ok(Received::Data { bytes, validator })
}
