# ISSUE-0007 · Select a timed event on the overview map

## Goal and user value

Select the same eligible event from a sky map or list and change the cutoff.

## Prerequisites and context

ISSUE-0005. Follow [overview](../sky-map-and-replay.md#overview), [MAP1 and UI1](../acceptance.md#browser-and-map).

## Scope

Add a standalone synchronized SVG overview with list selection. Local field, background imagery and playback are later work.

## Expected changes

Place projection, inverse, SVG, list and interaction in `src/web`. Expose the event list, stable links and snapshot selections through `src/app`. Use the same eligible snapshot for all three views.

Implement the documented projection and inverse, labelled axes, pan and zoom, seam handling, overlap picker, keyboard operation and missing-coordinate reasons. Keep list, map and case selection synchronized at the same UTC cutoff.

## Automated acceptance

At 720 × 360 the controls are (180°, 0°) → (360, 180), refined FXT → (420.1426, 179.1646), and case B VT → (112.52514, 16.44232), within 0.001 px. Inverse unrounded controls within 0.00001°. At 04:34 select the initial 20 arcsec FXT, then advance to 04:35 and see the different refined centre and 10 arcsec radius. Rewind and verify the refined position disappears. Apply [A2](../acceptance.md#case-a) and [TIME1](../acceptance.md#integrity-and-operations).

Run `npm run verify`. Assert MAP1 fixed pixel and inverse controls, seam neighbours, overlap choices and missing coordinates. Select a point then another list row at fixed UTC using a second synthetic case. Change cutoff and verify eligible selection and display at desktop and mobile sizes.

## Critical review

Screen distance can misrepresent angular distance and an overlap can hide a case. Test seam copies and two near-coincident cases.

## Completion and handoff

Record controls and results. If rollback is needed, revert only this issue’s changes after checking later dependencies. ISSUE-0008 becomes actionable.
