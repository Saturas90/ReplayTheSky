# Offline workspace recovery

Stop all workspace writers and eviction for the whole operation. Use private local directories and protect the backup and restored data as carefully as the original. The two databases do not share a transaction. The tool does not automatically replace or switch a workspace.

Use the same software sources and locked dependencies for backup and restore. The manifest records a source fingerprint, package version, profile, revision, database schemas and hashes. Restore checks the reconstructed manifest against it. The fingerprint covers the Rust sources and locked dependencies listed in the build script. It is not a signature and does not authenticate a backup against deliberate alteration. Use the matching workspace profile and software version.

The databases must use the clean SQLite rollback journal format. Journal, WAL or shared-memory sidecars cause recovery to fail. If normal workspace recovery is needed, complete it before stopping writers and retrying. Do not remove sidecars to force a backup. Backup also refuses a missing `fink.sqlite3` when `fink.lock` remains. If both were lost before backup, earlier lookups cannot be detected from the workspace alone.

From PowerShell in `crates/replay-evidence`, with dependencies already available offline, use paths suited to your private local storage. Both target directories must be new and their parent directories must already exist. Keep them outside the source workspace and other backup generations.

```powershell
cargo run --locked --offline --quiet --bin recovery -- backup "<workspace>" "<new-generation>"
cargo run --locked --offline --quiet --bin recovery -- restore "<new-generation>" "<new-destination>"
```

Cargo respects `CARGO_TARGET_DIR`. Run the same command with `--help` for the concise usage. A successful backup publishes `snapshot/` under the generation. A successful restore publishes `workspace/` under the destination. Do not use partial output after failure. Choose a new target for a retry and preserve the original data.

For an isolated check, use a separate clean checkout with the same sources and locked dependencies. Its private local parent must exist and its `.local` directory must not exist. Never point this procedure at the original or a running workspace. After provisioning Node and Cargo dependencies in the isolated checkout, check that `.local` is still absent. From its `crates/replay-evidence` directory, restore into that new `.local` directory, using the existing private generation path.

```powershell
if (Test-Path -LiteralPath "../../.local") { throw "Restore target already exists" }
cargo run --locked --offline --quiet --bin recovery -- restore "<private-generation>" "../../.local"
if ($LASTEXITCODE -ne 0) { throw "Restore failed" }
if (-not (Test-Path -LiteralPath "../../.local/workspace/evidence.sqlite3" -PathType Leaf)) { throw "Restored database missing" }
Set-Location ../.. -ErrorAction Stop
npm run start
```

This opens `.local/workspace` in the isolated checkout and runs `resume()` at startup. The standard workspace uses the live profile. Do not select provider actions during the check. `--test-store` uses synthetic Fink lookups and cannot verify real saved lookups. Check synthetic scenarios using the tests. Stop the isolated server when finished.

The tool checks database integrity and foreign keys, retained evidence and saved lookup bytes, and verifies the manifest on restore. Before switching, open the restored workspace with matching software and compare a known pinned revision and cutoff, source passages, evidence and saved lookups with the original. Repeat an import and check that scientific results remain unchanged. Preserve the old store until these checks pass. The recovery command itself does not resume imports or fetch missing data.

The snapshot contains retained workspace evidence and saved lookup data, not separately held Case A image packages. Keep those packages private and back them up separately within their retention limits. Compare image digests where the original bytes are available. Original versions, receipt times, unique image bytes and decisions missing from all backups may be irrecoverable. A new fetch or import cannot recreate the original receipt time. See [operations and recovery](architecture.md#adr-006--operations-and-recovery) for the wider drill and its limits.

The operation uses private local offline directories. On Unix it synchronizes the created parent directory as well as output files and directories. Process interruption checks do not establish power-loss durability, and this procedure makes no such guarantee.

## Recorded synthetic drill

The integrated [ADR-006](architecture.md#adr-006--operations-and-recovery) drill used one revision with 1,000 local synthetic reports of 20 KiB each and ten saved synthetic lookups of 1,000 rows of 2 KiB each. The sums of file sizes were 258,048 bytes for the empty workspace, 23,506,944 bytes after reports, and 51,455,770 bytes with lookups. The original workspace included 40,970,010 bytes of blobs. The restored workspace occupied 51,455,770 bytes before the repeat import. The backup generation occupied 51,528,969 bytes.

All case reports were compared after restore. Ten saved lookup handles opened with 1,000 accepted rows each, and repeating the first report left report results unchanged. Separately, both existing IRSA archives passed renewed Rust qualification. All six preview SHA-256 digests were unchanged. Those previews were not restored from this backup. This synthetic local drill is not a runtime or real-world benchmark and did not measure 300 images.
