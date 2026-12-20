//! The browser selects decimal numbers or the fixed archive action. Only a
//! matching checkpoint may be resumed. No command supplies a URL or headers.
use super::{Provider, Workspace, http::identifier, scripted};
use replay_evidence::adapters::circulars::GcnHttps;
use replay_evidence::app::{
    Result, StoreError,
    gcn::{Action, BATCH, CircularRequest, Snapshot},
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    mode: String,
    retain: bool,
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Operation {
    Import(Vec<String>),
    Discover,
    Resume(String),
}

#[derive(Serialize)]
struct Progress {
    mode: &'static str,
    snapshot: Option<Snapshot>,
}

impl Workspace {
    fn gcn_mode(&self) -> &'static str {
        match self.provider {
            Provider::Live => "live",
            Provider::TestGcn => "synthetic",
            _ => "offline",
        }
    }

    fn progress_bytes(&self, snapshot: Option<Snapshot>) -> Result<Vec<u8>> {
        if snapshot
            .as_ref()
            .is_some_and(|s| s.run.mode != self.provider.mode())
        {
            return Err(StoreError::Unavailable);
        }
        Ok(serde_json::to_vec(&Progress {
            mode: self.gcn_mode(),
            snapshot,
        })?)
    }

    pub fn gcn_progress(&self) -> Result<Vec<u8>> {
        let saved = self
            .store
            .lock()
            .map_err(|_| StoreError::Database)?
            .gcn_progress()?;
        self.progress_bytes(saved)
    }

    pub fn update_gcn(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err(StoreError::InvalidRecord);
        }
        let Command {
            mode,
            retain,
            operation,
        } = serde_json::from_slice(bytes)?;
        if !retain || mode != self.gcn_mode() {
            return Err(StoreError::InvalidRecord);
        }
        let mut writer = self
            .writer
            .try_lock()
            .map_err(|_| StoreError::InvalidOperation)?;
        let action = match operation {
            Operation::Import(numbers)
                if (1..=BATCH).contains(&numbers.len())
                    && numbers
                        .iter()
                        .all(|n| CircularRequest::new(n, None).is_ok()) =>
            {
                Action::Import(numbers)
            }
            Operation::Discover => Action::Discover,
            Operation::Resume(run) if identifier(&run, 32) => {
                if writer.gcn_progress()?.is_none_or(|s| s.run.id != run) {
                    return Err(StoreError::InvalidOperation);
                }
                Action::Resume
            }
            _ => return Err(StoreError::InvalidRecord),
        };
        let result = match self.provider {
            Provider::Live => writer.import_gcn(action, &mut GcnHttps)?,
            Provider::TestGcn => {
                let mut script = scripted::Gcn {
                    first: writer.gcn_progress()?.is_none(),
                };
                writer.import_gcn(action, &mut script)?
            }
            _ => return Err(StoreError::InvalidOperation),
        };
        self.progress_bytes(Some(result))
    }
}
