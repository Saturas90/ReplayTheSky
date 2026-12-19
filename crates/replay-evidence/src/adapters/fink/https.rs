//! A single GET for one typed lookup. Only the journal schedules retries.
use crate::app::{
    MAX_DATA_BYTES,
    sync::{Failure, Reply, Request, Transport, Validator},
};
use crate::core::{
    UtcTime,
    lookup::{Lookup, PageState},
};
use chrono::TimeDelta;
use reqwest::{Client, Response, header::*, redirect, retry};
use std::net::SocketAddr;
use std::time::{Duration, SystemTime};
use tokio::time::{Instant, timeout_at};

const HOST: &str = "api.ztf.fink-portal.org";
const COLUMNS: &str = "i:objectId,i:candid,i:jd,i:fid,i:magpsf,i:sigmapsf,i:ra,i:dec,i:isdiffpos,i:pid,i:drb,i:rb,i:drbversion,i:rbversion";

pub struct FinkHttps;

impl Transport for FinkHttps {
    fn now(&self) -> UtcTime {
        UtcTime::from(SystemTime::now())
    }

    fn fetch(&mut self, request: Request<'_>) -> Reply {
        if request.page != 1 {
            // Neither REST endpoint has a verified pagination contract.
            return failed(Failure::Format);
        }
        run(request.timeout, download(request))
    }
}

fn failed(reason: Failure) -> Reply {
    Reply::Failed {
        reason,
        retry_after: None,
    }
}

fn run(timeout: Duration, work: impl Future<Output = Result<Reply, Failure>>) -> Reply {
    let deadline = Instant::now() + timeout.min(Duration::from_secs(10));
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return failed(Failure::Transport);
    };
    let result = runtime.block_on(async { timeout_at(deadline, work).await });
    // A timed-out system resolver may still be returning addresses on a
    // blocking worker. Discard its result and never wait for it on shutdown.
    runtime.shutdown_background();
    match result {
        Ok(reply) if Instant::now() < deadline => reply.unwrap_or_else(failed),
        _ => failed(Failure::Timeout),
    }
}

// Permit only unicast IPv4 outside the IANA IPv4 Special-Purpose Address
// Registry. This also excludes IPv6 translation and embedded IPv4 forms.
fn permitted(addr: &SocketAddr) -> bool {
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

fn network(error: reqwest::Error) -> Failure {
    if error.is_timeout() {
        Failure::Timeout
    } else {
        Failure::Transport
    }
}

async fn download(request: Request<'_>) -> Result<Reply, Failure> {
    let addr = tokio::net::lookup_host((HOST, 443))
        .await
        .map_err(|_| Failure::Transport)?
        .find(permitted)
        .ok_or(Failure::Transport)?;
    // A fresh client binds the same DNS answer to the connection while
    // retaining the exact HTTPS authority for TLS certificate checks.
    let client = Client::builder()
        .https_only(true)
        .http1_only()
        .resolve(HOST, addr)
        .no_proxy()
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .redirect(redirect::Policy::none())
        .retry(retry::never())
        .build()
        .map_err(network)?;
    let get = get(&client, request.query, request.validator)?;
    let response = client.execute(get).await.map_err(network)?;
    response_body(response, request.validator, FinkHttps.now()).await
}

fn get(
    client: &Client,
    query: &Lookup,
    validator: Option<&Validator>,
) -> Result<reqwest::Request, Failure> {
    let base = format!("https://{HOST}/api/v1");
    let mut get = match query {
        Lookup::Cone(circle) => {
            let [ra, dec] = circle.centre_deg();
            client.get(format!("{base}/conesearch")).query(&[
                ("ra", ra),
                ("dec", dec),
                ("radius", circle.radius_arcsec()),
            ])
        }
        Lookup::History(object) => client
            .get(format!("{base}/objects"))
            .query(&[("objectId", object.as_str()), ("columns", COLUMNS)]),
    }
    .query(&[("output-format", "json")])
    .header(ACCEPT, "application/json")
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

fn json(text: &str) -> bool {
    let mut parts = text.split(';').map(str::trim);
    if !parts
        .next()
        .is_some_and(|s| s.eq_ignore_ascii_case("application/json"))
    {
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

// Inspect only Link relation types. Never construct or request the target.
// Commas and semicolons inside a URI or a quoted attribute are data.
fn has_next(headers: &HeaderMap) -> bool {
    headers.get_all(LINK).iter().any(|field| {
        let Ok(value) = field.to_str() else {
            return true;
        };
        let mut delimiter = None;
        let mut escaped = false;
        let mut parts = value.split(|c| {
            if escaped {
                escaped = false;
            } else if let Some(end) = delimiter {
                if c == end {
                    delimiter = None;
                } else if end == '"' && c == '\\' {
                    escaped = true;
                }
            } else {
                match c {
                    '<' => delimiter = Some('>'),
                    '"' => delimiter = Some('"'),
                    ';' | ',' => return true,
                    _ => {}
                }
            }
            false
        });
        parts.any(|part| {
            part.split_once('=').is_some_and(|(key, relations)| {
                key.trim().eq_ignore_ascii_case("rel")
                    && relations
                        .trim()
                        .trim_matches('"')
                        .split_ascii_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("next"))
            })
        })
    })
}

async fn response_body(
    mut response: Response,
    conditional: Option<&Validator>,
    now: UtcTime,
) -> Result<Reply, Failure> {
    let headers = response.headers();
    let reason = match response.status().as_u16() {
        200 => None,
        202 => Some(Failure::Pending),
        304 => {
            let (field, expected) = match conditional {
                Some(Validator::ETag(tag)) => (ETAG, tag),
                Some(Validator::LastModified(at)) => (LAST_MODIFIED, at),
                None => return Err(Failure::Format),
            };
            if has_next(headers)
                || (headers.contains_key(&field) && single(headers, field) != Some(expected))
            {
                return Err(Failure::Format);
            }
            return Ok(Reply::NotModified);
        }
        206 => Some(Failure::Format),
        300..=399 => Some(Failure::Redirect),
        401 | 403 => Some(Failure::Denied),
        408 => Some(Failure::Timeout),
        413 => Some(Failure::Oversize),
        429 => Some(Failure::RateLimited),
        code @ 500..=599 => Some(Failure::Server(code)),
        _ => Some(Failure::Provider),
    };
    if let Some(reason) = reason {
        return Ok(Reply::Failed {
            reason,
            retry_after: if reason.transient() {
                single(headers, RETRY_AFTER).and_then(|s| retry_after(s, now))
            } else {
                None
            },
        });
    }
    let identity = |name: HeaderName, expected: &str| {
        !headers.contains_key(&name)
            || single(headers, name).is_some_and(|s| s.eq_ignore_ascii_case(expected))
    };
    if !identity(CONTENT_ENCODING, "identity")
        || !identity(TRANSFER_ENCODING, "chunked")
        || headers.contains_key(CONTENT_RANGE)
        || !single(headers, CONTENT_TYPE).is_some_and(json)
    {
        return Err(Failure::Format);
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_DATA_BYTES as u64)
    {
        return Err(Failure::Oversize);
    }
    let state = if has_next(headers) {
        PageState::Truncated
    } else {
        PageState::Last
    };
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
    // Last describes this single request only. There is no completeness
    // proof, JD conversion or historical availability from the REST reply.
    Ok(Reply::Page {
        bytes,
        state,
        synthetic: None,
        validator,
    })
}

#[cfg(test)]
mod tests;
