# Working on ReplayTheSky

Read repository instructions, current changes and [PROJECT_PLAN.md](PROJECT_PLAN.md) first. Check unfinished work and verify the evidence for completed tasks. Respect unrelated work and use the register as the status authority. This initial planning run is documentation only. Later implementation requests may change code.

For a named issue check its prerequisites. For “continue”, select the highest-priority actionable issue using dependencies, critical path and then ID as a tie breaker. Announce the selection. Read its linked contracts and compare them with the current code. Identify a counterexample before implementation.

Work on exactly the selected issue unless explicitly given a larger scope. Prefer a meaningful test or minimal reproduction first. Run the relevant checks and question whether the result could still be wrong, especially time, provenance, identifiers, units, unsupported links and side effects. Correct defects and add counterexamples without changing expectations merely to match the implementation. Explain justified contract changes.

Mark work complete only after acceptance. An implementing agent’s assertion alone is not test evidence. Record actual commands, results, failures, skipped checks and limits. Update the register, affected contracts and next action. On interruption record the last verified state and next check. Resolve reversible technical problems independently. Document real blockers and the smallest next step. Respect authorization for cost, publication, irreversible changes and new access. Write new project content in English, preserve original source language and exclude private conversations, credentials, personal data and internal paths.

## Rust ownership and failure handling

Do not use `.unwrap()` or `.unwrap_err()` in Rust, including tests, examples and doctests, for either `Result` or `Option`. Propagate errors with `?` and precise errors, or use meaningful assertions and patterns. Do not blindly replace them with `expect`, indexing or defaults; genuine domain fallbacks are allowed.

Prefer borrowing or moving to cloning, including test data. Copy only when independent ownership is necessary; do not hide equivalent copies behind other names. Substantiate remaining copies and their ownership needs in review.
