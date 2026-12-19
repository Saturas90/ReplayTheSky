//! Persistent, offline GCN workspace. See scripts/workspace.mjs for the launcher.
#![forbid(unsafe_code)]

#[path = "workspace/http.rs"]
mod http;

use http::{ASSETS, Action, Session, receive, reject, respond};
use replay_evidence::adapters::{
    circulars::{Circulars, Reconciled},
    sqlite::SqliteStore,
};
use replay_evidence::app::{MAX_DATA_BYTES, Repository, Result, Status, StoreError};
use replay_evidence::core::UtcTime;
use serde_json::json;
use std::fs::File;
use std::io::{self, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const JSON: &str = "application/json";

struct Workspace {
    session: Session,
    assets: Vec<Vec<u8>>,
    store: Mutex<SqliteStore<Circulars>>,
}

#[derive(serde::Serialize)]
struct Snapshot {
    revision: String,
    #[serde(flatten)]
    view: Reconciled,
}

fn load(root: &Path, path: &str) -> io::Result<Vec<u8>> {
    let path = root.join(path);
    if path.canonicalize()? != path || !path.is_file() {
        return Err(io::Error::other("Invalid local asset"));
    }
    let mut bytes = vec![];
    File::open(path)?
        .take(MAX_DATA_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.is_empty() || bytes.len() > MAX_DATA_BYTES {
        return Err(io::Error::other("Invalid local asset size"));
    }
    Ok(bytes)
}

impl Workspace {
    fn events(&self, revision: Option<String>) -> Result<Vec<u8>> {
        let store = self.store.lock().map_err(|_| StoreError::Database)?;
        let revision = match revision {
            Some(handle) => handle,
            None => match store.latest()? {
                Some(handle) => handle,
                None => return Ok(br#"{"revision":null,"cases":null}"#.to_vec()),
            },
        };
        // Use the received-time boundary of this publication, even after a
        // restart or a clock adjustment. Only read the pinned membership.
        let cutoff = store.published_run(&revision)?["cutoff"]
            .as_str()
            .and_then(|at| at.parse().ok())
            .ok_or(StoreError::InvalidRecord)?;
        let view = store.reconciled_cases(&revision, cutoff)?;
        Ok(serde_json::to_vec(&Snapshot { revision, view })?)
    }

    fn import(&self, body: &[u8]) -> Result<(&'static str, Vec<u8>)> {
        let received = UtcTime::from(SystemTime::now());
        let result = self
            .store
            .lock()
            .map_err(|_| StoreError::Database)?
            .import_circular(received, body, None)?;
        match result.status {
            Status::Published => Ok((
                "201 Created",
                serde_json::to_vec(&json!({
                    "revision":result.revision, "number":result.number
                }))?,
            )),
            Status::Rejected(error) => Ok((
                "422 Unprocessable Content",
                serde_json::to_vec(&json!({"error":error}))?,
            )),
            _ => Err(StoreError::Unavailable),
        }
    }

    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        match receive(&mut stream, &self.session)? {
            None => Ok(()),
            Some(Action::Asset(i)) => {
                respond(&mut stream, "200 OK", ASSETS[i].2, None, &self.assets[i])
            }
            Some(Action::Events(revision)) => match self.events(revision) {
                Ok(data) => respond(
                    &mut stream,
                    "200 OK",
                    JSON,
                    Some(&self.session.token),
                    &data,
                ),
                // This was an authorized read of a real publication. The user
                // can still reimport the original file when no view can open.
                Err(StoreError::Unavailable | StoreError::EvaluationTooLarge) => respond(
                    &mut stream,
                    "404 Not Found",
                    "text/plain",
                    Some(&self.session.token),
                    &[],
                ),
                Err(StoreError::UnknownRevision) => reject(&mut stream, "404 Not Found"),
                Err(_) => reject(&mut stream, "503 Service Unavailable"),
            },
            Some(Action::Import(bytes)) => match self.import(&bytes) {
                Ok((status, data)) => respond(&mut stream, status, JSON, None, &data),
                Err(_) => reject(&mut stream, "503 Service Unavailable"),
            },
        }
    }
}

fn settings(root: &Path) -> io::Result<(PathBuf, u16)> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok((root.join(".local/workspace"), 4173)),
        [flag, dir, port] if flag == "--test-store" && Path::new(dir).is_absolute() => {
            let port = port
                .to_str()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| io::Error::other("Invalid test port"))?;
            Ok((dir.into(), port))
        }
        _ => Err(io::Error::other("Unexpected workspace arguments")),
    }
}

fn main() -> io::Result<()> {
    let mut secret = [0; 64];
    io::stdin().read_exact(&mut secret)?;
    if !secret.iter().all(u8::is_ascii_hexdigit) {
        return Err(io::Error::other("Invalid launch context"));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let (dir, port) = settings(&root)?;
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let host = listener.local_addr()?.to_string();
    let origin = format!("http://{host}");
    let assets = ASSETS
        .iter()
        .map(|(_, file, _)| load(&root, file))
        .collect::<io::Result<_>>()
        .map_err(|_| io::Error::other("Check local assets and run npm run build"))?;
    let mut store = SqliteStore::open(dir, Circulars).map_err(io::Error::other)?;
    // A damaged blob may exceed the membership budget before its digest can
    // be checked. Each read still enforces both checks on its own revision.
    match store.resume() {
        Ok(_) => {}
        Err(StoreError::Unavailable | StoreError::EvaluationTooLarge) => {
            eprintln!(
                "Missing, damaged or oversized evidence. Only intact revisions can be opened."
            );
        }
        Err(error) => return Err(io::Error::other(error)),
    }
    let workspace = Workspace {
        session: Session {
            host,
            origin,
            token: String::from_utf8_lossy(&secret).into_owned(),
        },
        assets,
        store: Mutex::new(store),
    };
    println!(
        "ReplayTheSky · Local workspace · {}/",
        workspace.session.origin
    );
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Ok((stream, _)) = listener.accept() {
                    // A client may cancel a request. Never log the body or headers.
                    let _ = workspace.serve(stream);
                }
            });
        }
    });
    Err(io::Error::other("Workspace listener stopped"))
}
