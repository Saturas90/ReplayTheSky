//! Serve the existing browser bundle over the Rust replay.
//! Run npm run build at the repository root before starting this example.
#![forbid(unsafe_code)]

#[path = "browser/view.rs"]
mod view;

use httparse::{Request, Status};
use replay_evidence::adapters::case_a;
use replay_evidence::core::Delivery;
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(3);
const MAX_FILE: u64 = 5 * 1024 * 1024;
const ASSETS: [(&str, &str, &str); 4] = [
    ("/", "src/web/index.html", "text/html; charset=utf-8"),
    ("/main.js", "dist/main.js", "text/javascript; charset=utf-8"),
    ("/main.css", "dist/main.css", "text/css; charset=utf-8"),
    (
        "/inter-latin-wght-normal.woff2",
        "dist/inter-latin-wght-normal.woff2",
        "font/woff2",
    ),
];

struct Demo<'a> {
    host: &'static str,
    origin: String,
    assets: Vec<Vec<u8>>,
    schedule: Vec<Delivery<'static>>,
    media: view::Media<'a>,
}

fn load_asset(path: &str) -> io::Result<Vec<u8>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let file = root.join(path);
    if file.canonicalize()? != file || !file.is_file() {
        return Err(io::Error::other("Expected a regular local asset"));
    }
    let mut bytes = Vec::new();
    File::open(file)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_FILE {
        return Err(io::Error::other("Invalid local asset size"));
    }
    Ok(bytes)
}

fn respond(stream: &mut TcpStream, status: &str, mime: &str, data: &[u8]) -> io::Result<()> {
    stream.set_write_timeout(Some(TIMEOUT))?;
    let allow = if status.starts_with("405") {
        "Allow: GET\r\n"
    } else {
        ""
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\n\
        Connection: close\r\n\
        Cache-Control: no-store\r\n\
        X-Content-Type-Options: nosniff\r\n\
        Referrer-Policy: no-referrer\r\n\
        Cross-Origin-Resource-Policy: same-origin\r\n\
        Content-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'; form-action 'none'\r\n\
        {allow}Content-Type: {mime}\r\n\
        Content-Length: {}\r\n\r\n",
        data.len()
    )?;
    stream.write_all(data)
}

fn reject(stream: &mut TcpStream, status: &str) -> io::Result<()> {
    respond(stream, status, "text/plain", &[])
}

fn route(stream: &mut TcpStream, request: &Request<'_, '_>, demo: &Demo<'_>) -> io::Result<()> {
    let values = |name: &str| {
        request
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value)
            .collect::<Vec<_>>()
    };
    let origins = values("origin");
    if values("host") != [demo.host.as_bytes()]
        || (!origins.is_empty() && origins != [demo.origin.as_bytes()])
        || !matches!(
            values("sec-fetch-site").as_slice(),
            [] | [b"same-origin"] | [b"none"]
        )
    {
        return reject(stream, "403 Forbidden");
    }
    if request.method != Some("GET") {
        return reject(stream, "405 Method Not Allowed");
    }
    if request.version != Some(1)
        || !values("transfer-encoding").is_empty()
        || !matches!(values("content-length").as_slice(), [] | [b"0"])
    {
        return reject(stream, "400 Bad Request");
    }
    let target = request.path.unwrap_or_default();
    let (path, query) = target
        .split_once('?')
        .map_or((target, None), |(path, q)| (path, Some(q)));
    if path == "/api/view" {
        return match view::payload(&demo.schedule, demo.media, query) {
            Ok(data) => respond(stream, "200 OK", "application/json", &data),
            Err(view::Error::BadQuery) => reject(stream, "400 Bad Request"),
            Err(view::Error::InvalidFixture) => reject(stream, "500 Internal Server Error"),
        };
    }
    for ((url, _, mime), bytes) in ASSETS.iter().zip(&demo.assets) {
        if target == *url {
            return respond(stream, "200 OK", mime, bytes);
        }
    }
    reject(stream, "404 Not Found")
}

// Each connection carries only one bodyless request. Bound idle and trickle
// reads across the entire header, including speculative browser connections.
fn serve(mut stream: TcpStream, demo: &Demo<'_>) -> io::Result<()> {
    let deadline = Instant::now() + TIMEOUT;
    let mut bytes = [0; 8192];
    let mut used = 0;
    while used < bytes.len() {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Ok(());
        };
        stream.set_read_timeout(Some(remaining))?;
        let n = stream.read(&mut bytes[used..])?;
        if n == 0 {
            return Ok(());
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut request = Request::new(&mut headers);
        match request.parse(&bytes[..used]) {
            Ok(Status::Partial) => continue,
            Ok(Status::Complete(size)) if size == used => {
                return route(&mut stream, &request, demo);
            }
            _ => return reject(&mut stream, "400 Bad Request"),
        }
    }
    reject(&mut stream, "431 Request Header Fields Too Large")
}

fn main() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1).peekable();
    let host = if args.next_if_eq("--test-port").is_some() {
        "127.0.0.1:4184"
    } else {
        "127.0.0.1:4183"
    };
    let images;
    let package;
    let packets;
    let (schedule, media, label) = match (args.next(), args.next(), args.next()) {
        (None, None, None) => (case_a::pilot(), view::Media::Pilot, "synthetic Rust pilot"),
        (Some(flag), None, None) if flag == "--two-epochs" => {
            images = case_a::media::releases();
            (
                case_a::two_epochs(),
                view::Media::Synthetic(&images),
                "two epochs with synthetic test images",
            )
        }
        (Some(flag), None, None) if flag == "--irsa" => {
            packets = case_a::irsa::Package::load()
                .map_err(|_| io::Error::other("Invalid IRSA replay configuration"))?;
            (
                case_a::two_epochs(),
                view::Media::Irsa(&packets),
                "ZTF via IRSA · frozen local packets · simulated delivery",
            )
        }
        (Some(flag), Some(dir), None) if flag == "--ztf" && Path::new(&dir).is_absolute() => {
            package = case_a::ztf::Package::load(Path::new(&dir));
            let label = if package.is_some() {
                "local ZTF via Fink previews · simulated delivery"
            } else {
                "ZTF via Fink package unavailable · no images · simulated delivery"
            };
            (case_a::ui_demo(), view::Media::Ztf(package.as_ref()), label)
        }
        _ => {
            return Err(io::Error::other(
                "Usage: browser [--test-port] [--two-epochs | --irsa | --ztf <absolute package directory>]",
            ));
        }
    };
    let demo = Demo {
        host,
        origin: format!("http://{host}"),
        assets: ASSETS
            .iter()
            .map(|(_, file, _)| load_asset(file))
            .collect::<io::Result<_>>()
            .map_err(|_| {
                io::Error::other("Check local assets and run npm run build at the repository root")
            })?,
        schedule,
        media,
    };
    let listener = TcpListener::bind(demo.host)?;
    println!("ReplayTheSky · {label} · {}/", demo.origin);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Ok((stream, _)) = listener.accept() {
                    // A client may cancel a read on every seek. No request data in logs.
                    let _ = serve(stream, &demo);
                }
            });
        }
    });
    Err(io::Error::other("Browser listener stopped"))
}
