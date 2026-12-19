# ISSUE-0001 · Offline position query architecture

This design applies [ADR-003](../../architecture.md#adr-003--one-process-with-a-pure-core) to the normalized position probe in [ISSUE-0001](../ISSUE-0001.md). One reported localization is enough to evaluate a search. The probe emits a decision from a local file.

## Decode at the boundary, decide in the core

The dependency path is `src/app/probe.ts` → file adapter → pure core validation and normalization. The app passes the validated localization to the pure search decision and serializes the result. The app owns the input path, output and exit status. The adapter owns UTF-8 and JSON decoding and the Zod envelope. The core owns coordinate ranges, angular conversion and search policy. It can evaluate the same localization when a later adapter supplies it from timed evidence.

Read the requested file and parse it with lossless-json before Zod, rejecting duplicate members as required by ADR-003. Validate the [A1 fields](../../acceptance.md#case-a) with field paths for rejection. Keep decimal tokens through the range and eligibility checks so that numeric conversion, including unit conversion, preserves each boundary decision. A parsing, type, range or unit failure ends validation before search policy runs. Treat the origin as an opaque string and carry it through unchanged. Preserve frame, shape and explicit stationarity for the decision. Confidence is localization metadata and has no role in selecting work.

Factor the reusable UTF-8 and duplicate-checked lossless decoding out of [`readData`](../../../src/adapters/files.ts#L18). Its file names and its eager numeric projection keyed on demo IDs are specific to the demo. Keep that caller's decoding behavior while the probe validates the normalized fields on their own terms.

Reusing the demo localization schema would conflate validity and search support. Change only `frame` in A1 to `"unknown"`. The [demo frame literal](../../../src/adapters/demo.ts#L23) rejects it as invalid. The probe must evaluate it and explain the deferral. Read frame and shape as labels at the boundary and test supported values in the core. This also keeps the supported geometry policy out of fixture and future evidence adapters.

## Normalize and evaluate the search

Validated directions use degrees and normalized radii use arcseconds. Accept the documented RA endpoint 360° as 0° and reject values beyond the allowed range. An RA of `360.00000000000001`° is invalid even if rounding yields 360°. Validate finite RA and Dec, including the permitted Dec endpoints. Convert arcminutes to arcseconds before evaluating the cap. A 3′ radius reaches the decision as 180″. A radius of `20.000000000000001`″ exceeds the cap and is deferred even if rounding yields 20″. Reject unknown unit tokens, nonfinite results and malformed quantities with field reasons. Validate a supplied circle radius as positive. A reported unknown radius stays unknown.

The [search rule](../../event-correlation.md#search-and-attachment) determines the two outcomes available after validation. The app maps them and the rejection path to the command behavior in [Acceptance](../../acceptance.md#commands).

| Outcome | Meaning | Probe behavior |
| --- | --- | --- |
| Invalid | The document cannot supply valid normalized fields. Invalid input takes precedence over any deferral condition. | Exit nonzero with a field reason. Emit no search request. |
| Deferred | The localization is outside the supported search policy, such as a moving target, an unknown frame or radius, an unsupported region or a radius above 20″. | Emit a JSON deferral with the reason and exit 0. |
| Cone | The input describes a stationary J2000 circle with a finite positive radius up to and including 20″. | Emit the ADR-003 `Cone` at the reported centre and exit 0. Its four fields are origin, RA and Dec in degrees, and radius in arcseconds. |

The only input to cone generation is the validated position. The result is a search request description for later delivery. The [register](../../../PROJECT_PLAN.md#task-register) assigns timed evidence to ISSUE-0002 and candidate attachment to ISSUE-0003.

## Shared spherical geometry

Reuse [`Direction`](../../../src/core/view.ts#L1) as the two-coordinate shape and [`separation`](../../../src/core/angles.ts#L6) as the single angular-distance calculation. The richer `Position` serves the snapshot view. The existing separation computes the perpendicular components in a local basis and uses their norm and the dot product in `atan2`. This is the unit-vector method in the correlation contract and returns arcseconds across the RA seam. Treat exact pole directions as independent of input RA in the geometry. Preserve the normalized reported centre in the cone.

The current [snapshot](../../../src/core/snapshot.ts#L86) already consumes this separation. Future circle comparisons can use the same result with the inclusive full-precision rule `distance <= radius`. A planar calculation loses the spherical behavior near the seam and at high declination. Display rounding and the numerical tolerance of independent test oracles have no role in containment. Computing a cone request requires its radius and centre alone.

## Verification

Use the normalized fixture from A1 as the probe input. Exercise the origin and coordinate variation through the real CLI. Check rejection with field reasons and explained deferral, including the unknown-frame counterexample, the stationary flag and 3′ conversion. Verify the inclusive cap at 20″ and verify that the output depends only on the supplied position.

Extend [the existing geometry controls](../../../tests/core/geometry.test.ts#L7) for A, B3 and C05 and the generated cases in [PROP1](../../acceptance.md#integrity-and-operations) as needed. Cover the poles, antipodes, near coincidences, symmetry, range and inclusive radius boundaries. Keep the independent angular expectations and record failing seeds. The present same-pole comparison passes its oracle tolerance even though the current calculation returns a small nonzero value for differing RA. Exercise the pole invariant directly.

Run the four checks in the issue on the implementation and record the commands, results and limits. Retain the [ADR-002 toolchain](../../architecture.md#adr-002--local-toolchain-and-tests) and verify the actual probe in clean offline tests.
