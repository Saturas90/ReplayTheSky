# ISSUE-0023 - Clean release verification

## Anchors

- [Requirements R1 to R7](../../../PROJECT_PLAN.md#commitments), [delivery B](../../../PROJECT_PLAN.md#delivery), [acceptance](../../acceptance.md) and [operating limits](../../architecture.md#adr-006--operations-and-recovery).
- Prerequisites passed hosted verification. [Recovery](https://github.com/Saturas90/ReplayTheSky/actions/runs/50790270940), [clean CI](https://github.com/Saturas90/ReplayTheSky/actions/runs/50643054606), [map guide](https://github.com/Saturas90/ReplayTheSky/actions/runs/50795258463). See the [recovery drill](../../recovery.md#recorded-synthetic-drill), [provisioning](../ISSUE-0021/kontext.md#local-evidence) and [browser trace](../ISSUE-0022/kontext.md#walkthrough-evidence).

## Checks

A build can silently use parent dependencies or local image packages that are missing from the repository. A clean checkout must work without them, show unavailable images and pass the public tests. Separately verify evidence for the private image paths on the same sources. An initial fast view of a tiny demo cannot establish the working performance targets. Compare with the ADR-006 import. Verify installation, CLI, replay, browser and workspace coverage, recovery, provenance and limits. Record gaps without inferring early availability or a lead.

## Unit 1 - Generated output

The [commands](../../acceptance.md#commands) require stable ignores for generated files. On a standalone LF checkout of afbd768, both documented Cargo examples passed but npm run verify failed in Prettier on 221 generated Cargo JSON files. The crate already excludes /target/ from version control. The default npm entry uses a different, ignored build directory and had hidden the failure.

A local Node check using Prettier getFileInfo and ESLint isPathIgnored first exposed both omissions. After the two path rules, the generated metadata and documentation paths were ignored. Four controls in examples, tests, src/target and targeted remained in scope. ESLint reported each unused variable supplied via lintText. npm run lint passed with the Cargo output still in place. No generated files were edited or included in Git.

## Vertagt

None.

## Stand

Unit 1 accepted on afbd768 plus output-commit/. Round 1 on output-r1/ closed without blockers. R1-01 resolved in output-r1/findings.md and fix.diff. Offline npm run verify passed with unchanged output-input/, 191 Cargo tests, 65 Vitest tests, 31 Playwright tests and the replay and workspace suites including the private image paths. Next, check hosted Verify and repeat the standalone release checks on the committed correction.
