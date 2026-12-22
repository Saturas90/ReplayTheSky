# ISSUE-0027 · Offline availability and lead

## Scope and anchors

The [register](../../../PROJECT_PLAN.md#task-register) selects one offline protocol. [ISSUE-0023](../ISSUE-0023/verification.md) passed, including strict clocks and the public replay. Follow [evaluation after B](../../acceptance.md#evaluation-after-b), [eligibility](../../event-correlation.md#what-was-knowable) and [simultaneous changes](../../event-correlation.md#deterministic-evaluation).

Use the existing pinned TAI conversion in `src/core/time.rs`. Compare the [Case A](../../acceptance.md#case-a) missing optical availability with `src/adapters/case_a/archive.rs`. [Case B](../../acceptance.md#case-b) has identical text in 46458 v1 and v2. Giving v2 the original release or the first receipt of v1 would admit an unseen edition. Another false lead would use the synthetic 08:00 receipt and the later ZTF mention without establishing the first public claim about the same association.

Exclude ingestion, persistence, network access, prospective evaluation and claims about actual discovery.

## Verification

The [protocol](protocol.md) is implemented in [core/lead.rs](../../../crates/replay-evidence/src/core/lead.rs) with [frozen controls](../../../crates/replay-evidence/tests/lead.rs). The caller supplies normalized, independently adjudicated inputs. No historical sample was scored.

The initial test failed to compile because the lead module was missing. After implementation, `cargo test --locked --offline --test lead --test time --test gcn_import` passed 4 + 4 + 25 tests. `cargo fmt --check` and `cargo clippy --locked --offline --all-targets -- -D warnings` passed with Rust 1.100.1 MSVC. Cargo commands target the replay-evidence crate. Root `npm run lint` passed with Node 26.15.1.

## Vertagt

None.

## Review corrections

R1 and R2 reproduced with the extended controls. The protocol now censors undated competing claims even if first captured later, and verified public captures can tighten a release bound. R3 checks independent minima for overlapping intervals. Round 2 confirmed all three resolved. R4 reproduced a later uncertain claim excluding a known first mention. Moving the cutoff check to the combined first interval preserves the known result. After each correction, all four lead controls, Rustfmt, Clippy and npm lint passed.

## Acceptance

The full offline `npm run verify` passed on the unchanged seven-file `verify-input/` snapshot with npm 11.21.3 and the toolchain above. It passed 195 Cargo tests including three private controls run separately and the doctest, 65 Vitest tests, 31 Playwright tests and the browser and workspace suites. TIME1 covered 132 schedules. All six IRSA previews passed at both viewport sizes. No required check was skipped. No hosted verification or live provider access was used for this issue.

The register and this record are the only changes after verification. The results establish the offline comparison on supplied inputs. ISSUE-0028 covers receipt provenance and ISSUE-0037 covers prospective statistics.

## Stand

ISSUE-0027 technically accepted on 5be4067 plus the verified working changes. Round 3 closed on `lead-r3/` with R4 resolved and no open findings. See `lead-r2/fix.diff`, `lead-r3/findings.md` and `verify.log` in the gate directory. Pre-commit comparison with `verify-input/` confirmed unchanged verification inputs apart from register and acceptance notes. Final snapshot in `commit-r3/`. Next, start ISSUE-0028 with the frozen edition controls.
