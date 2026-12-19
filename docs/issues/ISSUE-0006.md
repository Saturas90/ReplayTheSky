# ISSUE-0006 · Document the working demo

## Goal and user value

Help a new reader reproduce the actual browser demo and inspect its evidence.

## Prerequisites and context

ISSUE-0005 and [delivery A](../../PROJECT_PLAN.md#delivery).

## Scope

Update the existing README without discarding its content or duplicating sections.

## Expected changes

Verify source and screenshot rights separately, attribute each image and source, and use only material approved for redistribution. Where rights are unclear document local access or explicitly labelled test data.

Add English quick start, actual screenshot, a concrete case and links to architecture, tests, provenance and limitations. Distinguish available and planned work. Document a real ticket with actual AI inputs, counterexamples, checks and open questions without private data.

## Automated acceptance

Follow the quick start in a clean checkout and run `npm run verify`. Confirm the screenshot and case match the running app and every linked document exists.

## Critical review

An invented test result or a screenshot of planned features would mislead readers. Verify each claim against recorded evidence.

## Completion and handoff

Record commands and screenshot attribution. If rollback is needed, revert only this README change while preserving later edits. Follow the register for the next eligible issue.
