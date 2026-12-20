//! A single GET for one typed lookup. Only the journal schedules retries.
use crate::adapters::https::{self, Received};
use crate::app::sync::{Failure, Reply, Request, Transport, Validator};
use crate::core::{
    UtcTime,
    lookup::{Lookup, PageState},
};
use reqwest::{Client, Response, header::*};
use std::time::{Duration, SystemTime};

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
    https::run(timeout, work).unwrap_or_else(failed)
}

async fn download(request: Request<'_>) -> Result<Reply, Failure> {
    let client = https::pinned(HOST).await?;
    let get = get(&client, request.query, request.validator)?;
    let response = client.execute(get).await.map_err(https::network)?;
    response_body(response, request.validator, FinkHttps.now()).await
}

fn get(
    client: &Client,
    query: &Lookup,
    validator: Option<&Validator>,
) -> Result<reqwest::Request, Failure> {
    let base = format!("https://{HOST}/api/v1");
    let request = match query {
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
    .query(&[("output-format", "json")]);
    https::get(request, "application/json", validator)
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
    response: Response,
    conditional: Option<&Validator>,
    now: UtcTime,
) -> Result<Reply, Failure> {
    let next = has_next(response.headers());
    match https::receive(response, "application/json", conditional, now).await? {
        Received::Failed {
            reason,
            retry_after,
        } => Ok(Reply::Failed {
            reason,
            retry_after: retry_after.filter(|_| reason.transient()),
        }),
        Received::NotModified if next => Err(Failure::Format),
        Received::NotModified => Ok(Reply::NotModified),
        Received::Data { bytes, validator } => Ok(Reply::Page {
            bytes,
            validator,
            synthetic: None,
            state: if next {
                PageState::Truncated
            } else {
                PageState::Last
            },
        }),
    }
}

#[cfg(test)]
mod tests;
