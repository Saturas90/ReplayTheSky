use super::{Workspace, http::identifier, scripted::Script};
use replay_evidence::adapters::{fink::FinkHttps, sqlite::Fink};
use replay_evidence::app::{
    Result, StoreError,
    sync::{Mode, Snapshot, Transport},
};
use replay_evidence::core::UtcTime;
use serde::Deserialize;
use std::sync::Mutex;

pub enum Provider {
    Live,
    Offline,
    Test(Mutex<Script>),
    TestGcn,
}

impl Provider {
    pub fn synthetic_receipts(&self) -> bool {
        matches!(self, Self::Test(_) | Self::TestGcn)
    }

    pub fn mode(&self) -> Mode {
        match self {
            Self::Live => Mode::Live,
            _ => Mode::Synthetic,
        }
    }

    pub fn received(&self) -> Result<UtcTime> {
        match self {
            Self::Test(script) => Ok(script.lock().map_err(|_| StoreError::Database)?.now()),
            _ => Ok(FinkHttps.now()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    revision: String,
    report: String,
    mode: String,
    retain: bool,
    operation: Operation,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Operation {
    Refresh,
    Retry(String),
}

impl Operation {
    fn execute(self, journal: &mut Fink, source: &mut impl Transport) -> Result<Snapshot> {
        match self {
            Self::Refresh => journal.refresh(source),
            Self::Retry(handle) => journal.retry(&handle, source),
        }
    }
}

impl Workspace {
    pub fn update(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        if bytes.iter().find(|c| !c.is_ascii_whitespace()) != Some(&b'{') {
            return Err(StoreError::InvalidRecord);
        }
        let Command {
            revision,
            report,
            mode,
            retain,
            operation,
        } = serde_json::from_slice(bytes)?;
        let provider = self.provider.mode();
        if !identifier(&revision, 32)
            || !identifier(&report, 64)
            || !matches!(
                (mode.as_str(), provider),
                ("live", Mode::Live) | ("synthetic", Mode::Synthetic)
            )
            || !retain
            || matches!(&operation, Operation::Retry(key) if !identifier(key, 32))
        {
            return Err(StoreError::InvalidRecord);
        }
        let mut journal = self
            .store
            .lock()
            .map_err(|_| StoreError::Database)?
            .fink(&revision, &report, provider)?;
        // Both the store guard and its SQL read have ended before networking.
        let result = match &self.provider {
            Provider::Live => operation.execute(&mut journal, &mut FinkHttps)?,
            Provider::Offline | Provider::TestGcn => return Err(StoreError::InvalidOperation),
            Provider::Test(script) => {
                let mut script = script
                    .try_lock()
                    .map_err(|_| StoreError::InvalidOperation)?;
                script.advance();
                operation.execute(&mut journal, &mut *script)?
            }
        };
        // A provider cooldown on a retry may be newer than the saved view.
        // Return this operational notice only to the client that tried it.
        Ok(serde_json::to_vec(&serde_json::json!({
            "handle":result.handle,"retryAt":result.retry_at
        }))?)
    }

    pub fn saved(&self, revision: &str, report: &str, handle: &str) -> Result<Vec<u8>> {
        let saved = self
            .store
            .lock()
            .map_err(|_| StoreError::Database)?
            .saved_fink(
                revision,
                report,
                self.provider.mode(),
                (handle != "latest").then_some(handle),
            )?;
        Ok(serde_json::to_vec(&saved)?)
    }
}
