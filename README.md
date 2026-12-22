# ReplayTheSky
Correlate astronomical alerts across observatories and replay what was known about each event at any point in time.

Explore a fixed offline case and see how its evidence changes as replay time moves. [Architecture](docs/architecture.md) · [Tests and limits](docs/ui-demo.md#tests) · [Sources](docs/data-sources.md) · [Planned work](PROJECT_PLAN.md)

`npm run demo` starts the Rust replay service with the shared TypeScript UI. Delivery times are simulated and the physical identity of the candidate remains unconfirmed.

![Rust replay showing EP260321a, its timeline and candidate evidence against an illustrative sky](docs/images/rust-demo.png)

The local Rust and Chromium screenshot uses a self-drawn illustrative sky and fictional markers. Inter is © The Inter Project Authors, licensed under OFL 1.1. No ZTF image pixels are included.

## Quick start

For bounded offline GCN recordings, see the [recording replay guide](docs/issues/ISSUE-0030/kontext.md#user-guide) and [archive comparison guide](docs/issues/ISSUE-0031/kontext.md#user-guide).

Use Node 26 with an npm release that supports `strict-allow-scripts` (tested with npm 11.17.0). The project [`.npmrc`](.npmrc) makes `npm ci` stop if a dependency’s install script has no recorded [decision](docs/acceptance.md#commands).

From the project root, use a Rust 2024 toolchain with Cargo.

```sh
npm ci
cargo fetch --locked --manifest-path crates/replay-evidence/Cargo.toml
npm run demo
```

Open [the Rust demo](http://127.0.0.1:4183/). `npm run demo:rust` is its alias. Stop with Ctrl+C. For browser tests install Chromium with `npm exec -- playwright install chromium --only-shell`. Full Rust verification also needs rustfmt and Clippy.

| Command | Purpose |
| --- | --- |
| `npm test` | Rust and shared TypeScript tests |
| `npm run check` | Lint, type checks and tests |
| `npm run e2e` | Shared browser tests on port 4184 |
| `npm run verify` | Full checks including Rust browser tests |

The optional `REPLAY_DIR` selects local demo data. A clean checkout has no private `.local/demo` package or ZTF images, so image slots explain their absence. The Rust service uses fixed Case A evidence. See [local setup and data](docs/ui-demo.md).

For a path from a sky symbol to a local source paraphrase, follow the [guided pilot](#guided-pilot). It uses a separate synthetic timeline starting at 04:34 UTC.

## Try the case

The Rust demo opens at 08:01 UTC on 22 March 2026 with EP260321a and ZTF26aaonmha, a 19.70 g measurement, 2.68″ separation and 10″ error radius.

1. Press Tab until the timeline slider is focused at 08:01, then press Left twice to reach 07:59, before the candidate.
2. Choose **Next change** for 08:00 and open Evidence for one point. Press Escape.
3. Choose **Next change** for the 23:10 GCN 44084 report, then again for 26 March 08:00. Open Evidence again for two points.
4. Press Escape, then choose Settings > Reset demo. Image tabs are labelled Reference, Science and Difference.

The selected reports are [GCN 44068](https://gcn.nasa.gov/circulars/44068), [44075](https://gcn.nasa.gov/circulars/44075) and [44084](https://gcn.nasa.gov/circulars/44084). ZTF observations are accessed through Fink ([Möller et al. 2021](https://doi.org/10.1093/mnras/staa3602)). Delivery times are synthetic and early archive availability remains unknown.

## Guided pilot

After installing the [quick start dependencies](#quick-start), stop any running demo with Ctrl+C and run `npm run demo:rust:pilot`. On the same computer, open a fresh [pilot page](http://127.0.0.1:4183/) without a previous URL hash. The pilot starts at 04:34 UTC on 22 March 2026 in **Synthetic delivery** and **Knowledge**.

In a narrow view or mobile emulation, use the **EP260321a** sheet to open or close the details as needed.

1. Choose **Whole sky**, then select the only symbol, labelled **EP260321a**. Its accessible name is **EP260321a · FXT**. The panel shows the initial X-ray position and no optical observation.
2. Choose **Next change** to reach 04:35, then select the **Position comparison** preview, whose accessible name is **Zoom to field**. Choose **Next change** again to reach 08:00 and see the optical candidate ZTF26aaonmha, the dot 2.68″ from the refined centre, inside the dashed 10″ circle.
3. Open **Evidence** and scroll to GCN 44075 for the local paraphrase of the refined FXT position. The optional GCN link opens an external source that may include later edits. The candidate is proposed by position and timing and its physical association remains open.
4. Close the dialog and choose **Previous change** to return to 04:35. The optical data disappear.

![Pilot field at 08:00 UTC showing the candidate dot inside the dashed FXT error circle on a coordinate grid](docs/images/pilot-field.png)

The local browser screenshot shows the ReplayTheSky UI, its drawn coordinate grid and measured positions. It contains no private image pixels. ZTF observations are accessed through Fink ([Möller et al. 2021](https://doi.org/10.1093/mnras/staa3602)). The source report is [GCN 44075](https://gcn.nasa.gov/circulars/44075). Inter is © The Inter Project Authors, licensed under OFL 1.1. Delivery times are synthetic, early archive availability is unknown, and sky proximity does not establish physical identity.

## A real AI-assisted example

To run just the position probe in a separate checkout with Node 26, use `npm ci --omit=dev` and `npm run probe -- fixtures/a/position.json`. This installs only `lossless-json` and `zod`. Use the full `npm ci` setup for the demo, UI build and tests. The UI build uses esbuild and Inter.

[ISSUE-0001](docs/issues/ISSUE-0001.md) used [the position fixture](fixtures/a/position.json) and its [implementation plan](docs/issues/ISSUE-0001/implementation-plan.md#implementation-record) as working inputs. `npm run probe -- fixtures/a/position.json` evaluates the GCN/44075/FXT position and returns a 10″ cone without an optical ID. A counterexample showed that converting `0.33333333333333333` and `0.33333333333333334` arcmin to binary floats first rounds both to 20 arcsec. The recorded implementation qualifies the first and defers the second. Run `npm test -- tests/core/position.test.ts` to exercise this boundary alongside Cargo. Early optical availability remains open.
