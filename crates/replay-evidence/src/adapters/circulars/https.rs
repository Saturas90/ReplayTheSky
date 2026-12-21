//! A single GCN request. The importer owns the queue and all retry decisions.
use super::archive::{GCN_HOST, request_url};
use crate::adapters::https::{self, Received};
use crate::app::gcn::{Failure, Fetch, Mode, Reply, Request, Transport};
use crate::core::UtcTime;
use reqwest::{Client, Response};
use std::time::SystemTime;

pub struct GcnHttps;

impl GcnHttps {
    /// Replay an in-memory HTTP response through the same envelope checks.
    /// No resolver or client is involved in this offline entry point.
    pub fn recorded_response(job: &Fetch<'_>, response: Response, now: UtcTime) -> Reply {
        https::run(job.timeout, receive(response, job, now)).unwrap_or_else(failed)
    }
}

fn failed(reason: Failure) -> Reply {
    Reply::Failed {
        reason,
        retry_after: None,
    }
}

impl Transport for GcnHttps {
    fn mode(&self) -> Mode {
        Mode::Live
    }

    fn now(&self) -> UtcTime {
        UtcTime::from(SystemTime::now())
    }

    fn fetch(&mut self, job: Fetch<'_>) -> Reply {
        https::run(job.timeout, async {
            let client = https::pinned(GCN_HOST).await?;
            let response = client
                .execute(get(&client, &job)?)
                .await
                .map_err(https::network)?;
            receive(response, &job, self.now()).await
        })
        .unwrap_or_else(failed)
    }
}

fn media(request: &Request) -> &'static str {
    match request {
        Request::Archive(_) => "text/html",
        Request::Circular(_) => "application/json",
    }
}

fn get(client: &Client, job: &Fetch<'_>) -> Result<reqwest::Request, Failure> {
    https::get(
        client.get(request_url(job.request)),
        media(job.request),
        job.validator,
    )
}

async fn receive(response: Response, job: &Fetch<'_>, now: UtcTime) -> Result<Reply, Failure> {
    Ok(
        match https::receive(response, media(job.request), job.validator, now).await? {
            Received::Data { bytes, validator } => Reply::Data { bytes, validator },
            Received::NotModified => Reply::NotModified,
            Received::Failed {
                reason,
                retry_after,
            } => Reply::Failed {
                reason,
                retry_after,
            },
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{
        MAX_DATA_BYTES,
        gcn::{ArchivePage, CircularRequest, Validator},
    };
    use http::{Response as Wire, header::*};
    use std::time::Duration;

    fn fetch(request: &Request) -> Fetch<'_> {
        Fetch {
            request,
            validator: None,
            timeout: Duration::from_secs(10),
        }
    }

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn reply(
        job: &Fetch<'_>,
        builder: http::response::Builder,
        bytes: Vec<u8>,
    ) -> TestResult<Result<Reply, Failure>> {
        let response = builder.body(bytes)?.into();
        let now = "2026-03-22T04:35:00Z".parse()?;
        Ok(https::run(job.timeout, receive(response, job, now)))
    }

    #[test]
    fn exact_scopes_and_media_survive_the_http_boundary() -> TestResult {
        let client = Client::builder().no_proxy().build()?;
        for (request, path, expected, other) in [
            (
                Request::Archive(ArchivePage::Second),
                "?page=2&limit=5&view=index",
                "text/html",
                "application/json",
            ),
            (
                Request::Circular(
                    CircularRequest::new("003", Some("1"))
                        .map_err(|why| format!("invalid fixture request: {why:?}"))?,
                ),
                "/003/1.json",
                "application/json",
                "text/html",
            ),
        ] {
            let job = fetch(&request);
            let get = get(&client, &job)
                .map_err(|why| format!("failed to build GCN request: {why:?}"))?;
            assert_eq!(get.method(), "GET");
            assert_eq!(
                get.url().as_str(),
                format!("https://gcn.nasa.gov/circulars{path}")
            );
            assert_eq!(get.headers()[ACCEPT], expected);
            assert_eq!(get.headers()[ACCEPT_ENCODING], "identity");
            assert_eq!(get.headers().len(), 2);
            let data =
                || Wire::builder().header(CONTENT_TYPE, format!("{expected}; charset=UTF-8"));
            let tag = r#""a""#;
            assert!(
                matches!(reply(&job, data().header(ETAG, tag), b"bytes".to_vec())?,
                Ok(Reply::Data {bytes, validator:Some(Validator::ETag(id))}) if bytes == b"bytes" && id == tag)
            );
            for invalid in [
                Wire::builder().header(CONTENT_TYPE, other),
                data().header(CONTENT_TYPE, other),
                data().header(CONTENT_ENCODING, "gzip"),
                data().header(CONTENT_RANGE, "bytes 0-5/10"),
            ] {
                assert!(matches!(
                    reply(&job, invalid, vec![])?,
                    Err(Failure::Format)
                ));
            }
            assert!(matches!(
                reply(&job, data(), vec![0; MAX_DATA_BYTES + 1])?,
                Err(Failure::Oversize)
            ));
        }
        Ok(())
    }

    #[test]
    fn conditional_archive_requests_reject_revalidation_of_a_different_representation() -> TestResult
    {
        let client = Client::builder().no_proxy().build()?;
        let mut job = fetch(&Request::Archive(ArchivePage::First));
        let unchanged = || Wire::builder().status(304);
        assert!(matches!(
            reply(&job, unchanged(), vec![])?,
            Err(Failure::Format)
        ));
        let date = "Sun, 22 Mar 2026 04:35:00 GMT";
        let validator = Validator::LastModified(date.into());
        job.validator = Some(&validator);
        assert_eq!(
            get(&client, &job)
                .map_err(|why| format!("failed to build GCN request: {why:?}"))?
                .headers()[IF_MODIFIED_SINCE],
            date
        );
        assert!(matches!(
            reply(&job, unchanged(), vec![])?,
            Ok(Reply::NotModified)
        ));
        for other in [
            unchanged().header(LAST_MODIFIED, "invalid"),
            unchanged().header(CONTENT_TYPE, "application/json"),
        ] {
            assert!(matches!(reply(&job, other, vec![])?, Err(Failure::Format)));
        }
        let invalid = Validator::ETag("*".into());
        job.validator = Some(&invalid);
        assert!(matches!(get(&client, &job), Err(Failure::Format)));
        Ok(())
    }

    #[test]
    fn failures_cross_the_boundary_only_as_codes_and_provider_delays() -> TestResult {
        let job = fetch(&Request::Archive(ArchivePage::First));
        let expected_delay: UtcTime = "2026-03-22T04:37:00Z".parse()?;
        for (status, expected) in [
            (202, Failure::Pending),
            (307, Failure::Redirect),
            (403, Failure::Denied),
            (429, Failure::RateLimited),
            (503, Failure::Server(503)),
        ] {
            let wire = Wire::builder()
                .status(status)
                .header(LOCATION, "https://127.0.0.1/")
                .header(RETRY_AFTER, "120");
            assert!(
                matches!(reply(&job, wire, b"private".to_vec())?, Ok(Reply::Failed {reason,retry_after})
                if reason == expected && retry_after == Some(expected_delay))
            );
        }
        Ok(())
    }
}
