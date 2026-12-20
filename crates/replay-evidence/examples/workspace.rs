//! Only explicit, authorized actions can contact GCN or Fink.
#![forbid(unsafe_code)]

#[path = "workspace/gcn.rs"]
mod gcn;
#[path = "workspace/http.rs"]
mod http;
#[path = "workspace/lookups.rs"]
mod lookups;
#[path = "workspace/scripted.rs"]
mod scripted;

use http::{ASSETS, Action, SavedLookup, Session, receive, reject, respond};
use lookups::Provider;
use replay_evidence::adapters::{
    circulars::Circulars,
    sqlite::{Assessed, LookupPin, SqliteStore},
};
use replay_evidence::app::sync::Mode;
use replay_evidence::app::{MAX_DATA_BYTES, Pipeline, Repository, Result, Status, StoreError};
use serde_json::json;
use std::fs::File;
use std::io::{self, Read};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const JSON: &str = "application/json";

struct Workspace {
    provider: Provider,
    session: Session,
    assets: Vec<Vec<u8>>,
    // Keep saved revisions and local progress readable during a slow download.
    // Both file and remote imports must acquire the same writer.
    writer: Mutex<SqliteStore<Circulars>>,
    store: Mutex<SqliteStore<Circulars>>,
}

#[derive(serde::Serialize)]
struct Snapshot {
    #[serde(rename = "finkMode")]
    fink_mode: Mode,
    #[serde(flatten)]
    view: Assessed,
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
    fn events(&self, revision: Option<String>, lookup: Option<SavedLookup>) -> Result<Vec<u8>> {
        let store = self.store.lock().map_err(|_| StoreError::Database)?;
        let revision = match revision {
            Some(handle) => handle,
            None => match store.latest()? {
                Some(handle) => handle,
                None if lookup.is_none() => {
                    return Ok(br#"{"revision":null,"cases":null}"#.to_vec());
                }
                None => return Err(StoreError::UnknownRevision),
            },
        };
        // Use the received-time boundary of this publication, even after a
        // restart or a clock adjustment. Only read the pinned membership.
        let cutoff = store.published_run(&revision)?["cutoff"]
            .as_str()
            .and_then(|at| at.parse().ok())
            .ok_or(StoreError::InvalidRecord)?;
        // A selected lookup may have arrived after its source publication.
        // The later of these two boundaries admits only the pinned members
        // and the selected lookup. Never substitute another refresh.
        let cutoff = lookup.as_ref().map_or(cutoff, |p| p.received.max(cutoff));
        let pin = lookup.as_ref().map(|p| LookupPin {
            revision: &p.revision,
            report_sha256: &p.report,
            mode: self.provider.mode(),
            handle: &p.handle,
        });
        let view = store.assessed_cases(&revision, cutoff, pin)?;
        if view.lookup.as_ref().map(|run| run.received_at) != lookup.map(|p| p.received) {
            return Err(StoreError::UnknownRevision);
        }
        Ok(serde_json::to_vec(&Snapshot {
            fink_mode: self.provider.mode(),
            view,
        })?)
    }

    fn import(&self, body: &[u8]) -> Result<(&'static str, Vec<u8>)> {
        let received = self.provider.received()?;
        let result = self
            .writer
            .try_lock()
            .map_err(|_| StoreError::InvalidOperation)?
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
            Some(Action::Events(revision, pin)) => match self.events(revision, pin) {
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
                Err(StoreError::InvalidOperation) => reject(&mut stream, "409 Conflict"),
                Err(_) => reject(&mut stream, "503 Service Unavailable"),
            },
            Some(Action::GcnProgress) => match self.gcn_progress() {
                Ok(data) => respond(
                    &mut stream,
                    "200 OK",
                    JSON,
                    Some(&self.session.token),
                    &data,
                ),
                Err(_) => reject(&mut stream, "503 Service Unavailable"),
            },
            Some(action) => {
                let result = match action {
                    Action::Gcn(bytes) => match self.update_gcn(&bytes) {
                        Err(StoreError::EvaluationTooLarge) => {
                            let capacity = json!({
                                "error": "EvaluationTooLarge",
                                "trackingLimit": Circulars::MAX_RECEIPTS,
                            });
                            return respond(
                                &mut stream,
                                "422 Unprocessable Content",
                                JSON,
                                None,
                                capacity.to_string().as_bytes(),
                            );
                        }
                        result => result,
                    },
                    Action::Fink(bytes) => self.update(&bytes),
                    Action::Saved {
                        revision,
                        report,
                        handle,
                    } => self.saved(&revision, &report, &handle),
                    _ => return reject(&mut stream, "400 Bad Request"),
                };
                match result {
                    Ok(data) => respond(&mut stream, "200 OK", JSON, None, &data),
                    Err(StoreError::InvalidRecord) => reject(&mut stream, "400 Bad Request"),
                    Err(StoreError::UnknownRevision | StoreError::Unavailable) => {
                        reject(&mut stream, "404 Not Found")
                    }
                    Err(StoreError::InvalidOperation) => reject(&mut stream, "409 Conflict"),
                    Err(_) => reject(&mut stream, "503 Service Unavailable"),
                }
            }
        }
    }
}

fn settings(root: &Path) -> io::Result<(PathBuf, u16, Provider)> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => Ok((root.join(".local/workspace"), 4173, Provider::Live)),
        [flag, dir, port]
            if (flag == "--test-store" || flag == "--test-fink" || flag == "--test-gcn")
                && Path::new(dir).is_absolute() =>
        {
            let port = port
                .to_str()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| io::Error::other("Invalid test port"))?;
            let provider = if flag != "--test-store" {
                let path = Path::new(dir).canonicalize()?;
                if path.parent() != Some(std::env::temp_dir().canonicalize()?.as_path())
                    || !path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with("replay-workspace-"))
                {
                    return Err(io::Error::other("Expected a disposable workspace"));
                }
                if flag == "--test-gcn" {
                    Provider::TestGcn
                } else {
                    Provider::Test(Mutex::new(scripted::Script::new()?))
                }
            } else {
                Provider::Offline
            };
            Ok((dir.into(), port, provider))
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
    let (dir, port, provider) = settings(&root)?;
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let host = listener.local_addr()?.to_string();
    let origin = format!("http://{host}");
    let assets = ASSETS
        .iter()
        .map(|(_, file, _)| load(&root, file))
        .collect::<io::Result<_>>()
        .map_err(|_| io::Error::other("Check local assets and run npm run build"))?;
    let mut store = SqliteStore::open(&dir, Circulars).map_err(io::Error::other)?;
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
        provider,
        session: Session {
            host,
            origin,
            token: String::from_utf8_lossy(&secret).into_owned(),
        },
        assets,
        writer: Mutex::new(store),
        store: Mutex::new(SqliteStore::open(dir, Circulars).map_err(io::Error::other)?),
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
