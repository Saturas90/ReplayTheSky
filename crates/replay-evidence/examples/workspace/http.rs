//! One bounded request per connection. Never interpret a target as a filename.
use super::events::Query;
use httparse::{Request, Status};
use replay_evidence::app::MAX_DATA_BYTES;
use replay_evidence::core::UtcTime;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

pub struct Session {
    pub host: String,
    pub origin: String,
    pub token: String,
}

pub struct SavedLookup {
    pub revision: String,
    pub report: String,
    pub handle: String,
    pub received: UtcTime,
}

pub enum Action {
    Events(Box<Query>),
    Acknowledge(Vec<u8>),
    Asset(usize),
    Import(Vec<u8>),
    Fink(Vec<u8>),
    Gcn(Vec<u8>),
    GcnProgress,
    Saved {
        revision: String,
        report: String,
        handle: String,
    },
}

pub fn identifier(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub const ASSETS: [(&str, &str, &str); 4] = [
    ("/", "src/web/workspace.html", "text/html; charset=utf-8"),
    (
        "/workspace.js",
        "dist/workspace.js",
        "text/javascript; charset=utf-8",
    ),
    (
        "/workspace.css",
        "dist/workspace.css",
        "text/css; charset=utf-8",
    ),
    (
        "/inter-latin-wght-normal.woff2",
        "dist/inter-latin-wght-normal.woff2",
        "font/woff2",
    ),
];

const TIMEOUT: Duration = Duration::from_secs(5);
const BAD_REQUEST: &str = "400 Bad Request";
const FORBIDDEN: &str = "403 Forbidden";
const WRONG_METHOD: &str = "405 Method Not Allowed";
const MISSING: &str = "404 Not Found";

pub fn respond(
    stream: &mut TcpStream,
    status: &str,
    mime: &str,
    token: Option<&str>,
    bytes: &[u8],
) -> io::Result<()> {
    stream.set_write_timeout(Some(TIMEOUT))?;
    let token = token.map_or_else(String::new, |value| format!("X-Import-Token: {value}\r\n"));
    write!(
        stream,
        "HTTP/1.1 {status}\r\n\
        Connection: close\r\n\
        Cache-Control: no-store\r\n\
        X-Content-Type-Options: nosniff\r\n\
        Referrer-Policy: no-referrer\r\n\
        X-DNS-Prefetch-Control: off\r\n\
        Cross-Origin-Resource-Policy: same-origin\r\n\
        Content-Security-Policy: default-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'\r\n\
        {token}Content-Type: {mime}\r\n\
        Content-Length: {}\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(bytes)
}

pub fn reject(stream: &mut TcpStream, status: &str) -> io::Result<()> {
    respond(stream, status, "text/plain", None, &[])
}

fn route(request: &Request<'_, '_>, session: &Session) -> Result<Action, &'static str> {
    let values = |name: &str| {
        request
            .headers
            .iter()
            .filter(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value)
            .collect::<Vec<_>>()
    };
    let origins = values("origin");
    let site = values("sec-fetch-site");
    if values("host") != [session.host.as_bytes()]
        || (!origins.is_empty() && origins != [session.origin.as_bytes()])
        || !matches!(site.as_slice(), [] | [b"same-origin"] | [b"none"])
    {
        return Err(FORBIDDEN);
    }
    if request.version != Some(1) || !values("transfer-encoding").is_empty() {
        return Err(BAD_REQUEST);
    }
    let target = request.path.ok_or(BAD_REQUEST)?;
    let lengths = values("content-length");
    if matches!(
        target,
        "/api/import" | "/api/fink" | "/api/gcn" | "/api/events/acknowledge"
    ) {
        if request.method != Some("POST") {
            return Err(WRONG_METHOD);
        }
        if origins.is_empty()
            || !matches!(site.as_slice(), [] | [b"same-origin"])
            || values("x-import-token") != [session.token.as_bytes()]
        {
            return Err(FORBIDDEN);
        }
        if values("content-type") != [b"application/json"] || !values("content-encoding").is_empty()
        {
            return Err("415 Unsupported Media Type");
        }
        let [length] = lengths.as_slice() else {
            return Err(BAD_REQUEST);
        };
        if !length.iter().all(u8::is_ascii_digit) {
            return Err(BAD_REQUEST);
        }
        let size = std::str::from_utf8(length)
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .ok_or(BAD_REQUEST)?;
        let limit = match target {
            "/api/events/acknowledge" => 128,
            "/api/fink" => 1024,
            "/api/gcn" => 2048,
            _ => MAX_DATA_BYTES,
        };
        if size > limit {
            return Err("413 Content Too Large");
        }
        let body = vec![0; size];
        return Ok(match target {
            "/api/events/acknowledge" => Action::Acknowledge(body),
            "/api/fink" => Action::Fink(body),
            "/api/gcn" => Action::Gcn(body),
            _ => Action::Import(body),
        });
    }

    if target.starts_with("/api/import")
        || target.starts_with("/api/fink?")
        || target.starts_with("/api/gcn?")
    {
        return Err(MISSING);
    }
    if request.method != Some("GET") {
        return Err(WRONG_METHOD);
    }
    if !matches!(lengths.as_slice(), [] | [b"0"]) {
        return Err(BAD_REQUEST);
    }
    if target == "/api/gcn/progress" {
        return Ok(Action::GcnProgress);
    }
    if let Some(tail) = target.strip_prefix("/api/fink/") {
        let mut parts = tail.split('/');
        if let (Some(revision), Some(report), Some(handle), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
            && identifier(revision, 32)
            && identifier(report, 64)
            && (handle == "latest" || identifier(handle, 32))
        {
            return Ok(Action::Saved {
                revision: revision.into(),
                report: report.into(),
                handle: handle.into(),
            });
        }
        return Err(MISSING);
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let events = |revision, lookup| {
        Query::parse(revision, lookup, query)
            .map(|q| Action::Events(Box::new(q)))
            .ok_or(BAD_REQUEST)
    };
    if path == "/api/events" {
        return events(None, None);
    }
    if let Some(tail) = path.strip_prefix("/api/events/") {
        let Some((revision, lookup)) = tail.split_once("/lookup/") else {
            if identifier(tail, 32) {
                return events(Some(tail.into()), None);
            }
            return Err(MISSING);
        };
        let fields = lookup.split('/').collect::<Vec<_>>();
        let [origin, report, handle, at] = fields.as_slice() else {
            return Err(MISSING);
        };
        if !(revision == "latest" || identifier(revision, 32))
            || !identifier(origin, 32)
            || !identifier(report, 64)
            || !identifier(handle, 32)
            || at.len() > 30
            || !at.ends_with('Z')
        {
            return Err(MISSING);
        }
        let received: UtcTime = at.parse().map_err(|_| MISSING)?;
        if replay_evidence::core::time::Tai::from_utc(received).is_none()
            || received.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true) != *at
        {
            return Err(MISSING);
        }
        let pin = SavedLookup {
            revision: (*origin).into(),
            report: (*report).into(),
            handle: (*handle).into(),
            received,
        };
        return events((revision != "latest").then(|| revision.into()), Some(pin));
    }
    ASSETS
        .iter()
        .position(|(url, _, _)| target == *url)
        .map(Action::Asset)
        .ok_or(MISSING)
}

fn read(stream: &mut TcpStream, deadline: Instant, bytes: &mut [u8]) -> io::Result<usize> {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    stream.set_read_timeout(Some(left))?;
    stream.read(bytes)
}

pub fn receive(stream: &mut TcpStream, session: &Session) -> io::Result<Option<Action>> {
    let deadline = Instant::now() + TIMEOUT;
    let mut buffer = [0; 8192];
    let mut used = 0;
    while used < buffer.len() {
        let n = read(stream, deadline, &mut buffer[used..])?;
        if n == 0 {
            return Ok(None);
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut request = Request::new(&mut headers);
        let size = match request.parse(&buffer[..used]) {
            Ok(Status::Partial) => continue,
            Ok(Status::Complete(size)) => size,
            Err(_) => return reject(stream, BAD_REQUEST).map(|_| None),
        };
        let mut action = match route(&request, session) {
            Ok(action) => action,
            Err(status) => return reject(stream, status).map(|_| None),
        };
        let mut count = used - size;
        if let Action::Import(body)
        | Action::Fink(body)
        | Action::Gcn(body)
        | Action::Acknowledge(body) = &mut action
        {
            if count > body.len() {
                return reject(stream, BAD_REQUEST).map(|_| None);
            }
            body[..count].copy_from_slice(&buffer[size..used]);
            while count < body.len() {
                let read = read(stream, deadline, &mut body[count..])?;
                if read == 0 {
                    return reject(stream, BAD_REQUEST).map(|_| None);
                }
                count += read;
            }
        } else if count > 0 {
            return reject(stream, BAD_REQUEST).map(|_| None);
        }
        return Ok(Some(action));
    }
    reject(stream, "431 Request Header Fields Too Large").map(|_| None)
}
