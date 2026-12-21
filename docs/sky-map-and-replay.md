# From the whole sky to one observation

## First visit

The current Rust demo opens at 08:01 UTC with the first candidate. The [walkthrough](ui-demo.md#explore) describes the available controls. The following is a planned design target.

Open the case, select **Next change** to see a refined position, then advance to the first optical detection. Choose **Why this candidate?** and follow **FXT position** to its source. Aim for a first explanation in about a minute. Check the interaction count and readable labels in a timed walkthrough. This is a design target, with no usability study yet.

A opens a case directly. Place the event, mode, UTC cutoff and source freshness above a compact timeline. Show the selected report, position, evidence and image slots without a map dependency. B adds a large sky view and a side panel. Use a dark plotting field, restrained colour, labelled symbols, readable UTC ticks and a legend. Only actual records and explicitly labelled test records receive marks. The offline grid needs no remote tiles or decorative stars.

## One view at a time

The table combines the [working demo controls](#using-the-frozen-demo) with later design goals.

The [snapshot contract](architecture.md) controls every panel. The server first constructs a [knowledge prefix](event-correlation.md#what-was-knowable), then derives cases, suggestions and available choices, then applies display filters. A filter cannot change a scientific assessment. The browser manages focus, viewport, playback and navigation. It projects only returned positions.

| Area | Action and result |
| --- | --- |
| Events | Search by name or alias and filter by UTC interval, instrument and status. Select a row to centre the same case on the map, preserving time. Show counts and reasons for unmappable cases. Compare the latest permitted revision to a local last-visit bookmark to list new cases, refinements and withdrawals. Advance the bookmark on explicit acknowledgement. Disable later visit information when rewound. |
| Sky Map | Drag or use arrows, zoom with buttons or gestures, activate a symbol or choose from its overlap list. Open the corresponding report, coordinates, instrument, time, error model and candidates. “Whole sky” restores the overview. List selection also works with the map disabled. |
| Event Details | Change instrument or select an older eligible position. Highlight its origin and open the exact report via the position label. Separate observed values, the team's interpretation and ReplayTheSky calculations. Links to current archives carry an “External, may include later edits” warning. |
| Observations | Select a point or corresponding table row. Highlight that exposure, source and uncertainty, then show Science, Template and Difference with per-slot provenance or reasons. A template may span multiple dates. On mobile switch image tabs without changing the observation. |
| Replay | Pick knowledge or observation chronology, displayed clock, UTC cutoff and mode. Step to the preceding or following change. Play only on request, optionally skip empty spans with the elapsed interval announced. Pause, step or seek without drawing intermediate positions or fluxes. |

Use UTC exposure time on the light curve with smaller magnitudes higher, labelled mag units, vertical uncertainty bars and distinct labelled symbols for each band. Distinguish limits by arrows and accessible text. Unknown errors stay unknown. Keep subtraction sign and magnitude type visible. Do not join sparse points or infer a spectrum. In observation chronology the time cursor limits plotted exposures **within** a fixed knowledge snapshot. The knowledge cutoff stays visible and independent. No clock switch may silently unlock future data.

**Navigation.** A stable view can look like `/events/e7?dataset=d1&mode=synthetic&clock=received&at=2026-03-22T08%3A01%3A00Z&axis=knowledge&view=field`. These are sample opaque handles. Encode filters, optional observation cursor, selected evidence and explicit viewport when relevant. An overview link omits the event segment. Reload pinned data and rules. If absent, offer a dataset picker. Treat an event unknown at that time exactly like a missing one, clear sensitive parameters and offer the list. Push deliberate selections, replace transient pan or playback frames and restore selection, time and focus on Back.

On a new cutoff, cancel pending reads, invalidate the old rendering generation and clear transient details, image elements, object URLs, suggestions and derived scales before painting. Ignore late responses. Refit using eligible data, including after clearing a now-invalid selection, so an earlier view cannot inherit a zoom centred on a future target. Disable browser storage of sensitive responses, use scoped server caches and recheck image access on every request. No hidden future payload, preload, future tick label or future count. A step-forward action asks the server to move to a new cutoff. Show the destination only after the user advances. Historical replay tests measure the resulting application view, not a user's memory of visited pages.

**Access.** At narrow widths switch between list and map with a collapsible case panel and persistent time controls. Provide visible focus, Tab order, Enter/Space activation, Escape to close and focus return to the initiating row or symbol. Give the list equivalent access to every plotted case. Supply text alternatives for geometry and all images, at least 44 CSS px touch targets, symbols beyond colour, 4.5:1 normal text contrast and reduced motion. A missing map, background or image never disables navigation.

## Using the frozen demo

Choose **Whole sky** to return to the overview. Select a case symbol or use the event list. The chart has separate **WXT** and **FXT** controls, so each instrument can be shown independently. Select a position and choose **Zoom to field** for the local view. In the field, **Compare positions** exposes eligible position layers. Toggle the individual WXT and FXT layers and choose **Fit visible layers** to fit those currently shown.

Choose **Knowledge** to move the knowledge cutoff. Choose **Observations** to move through exposures within the fixed knowledge snapshot. The fixed cutoff remains visible and the observation cursor does not unlock later evidence. **Skip to next change** advances to the next change, and **Skip gaps during play** enables skipping during playback with the elapsed interval announced. Use browser Back to restore a previous deliberate view, including its selection, time and focus.

These controls operate on frozen demo data. Search event names and eligible aliases, or filter by opening time in UTC, instrument and status. The list and map share the filters and show mapped and unmapped counts. Rewinding limits results to evidence available at the cursor. Deliberate filters and selections can be restored with the link or browser Back. Saved favourites are separate from workspace visits. The Case A demo also offers strict public, strict received and archive reconstruction policies through **Replay mode**. Their evidence limits and link behavior are described in the [demo guide](ui-demo.md#replay-mode). The workspace also offers these clock policies for pinned reports, as described in the [workspace guide](ui-demo.md#local-circular-workspace).

## Projection contract

**MAP-01.** Start with native SVG. Inspectable focusable elements, local paths and simple deterministic coordinates fit a small dataset without another runtime licence. Canvas reduces node count but needs separate picking and accessible controls. [Aladin Lite](https://github.com/cds-astro/aladin-lite) offers survey and HiPS tooling, with LGPL-3.0-or-later stated by the project (checked 2026-12-18). Review its packaged dependencies, tile terms and offline behaviour if calibrated backgrounds become necessary. Profile first, then consider Canvas for crowded fields. Keep the same sky coordinate tests for any replacement.

These are Earth-facing **directions**. Proximity on this chart does not imply similar distances. Local horizon and visibility require an observer location and time. Show the reported equatorial J2000 label, epoch, frame precision and observation time separately. For the pilot treat matching J2000 labels as comparable at the illustrated precision, recording this assumption. Withhold unresolvable frames, incompatible epochs or missing coordinates from the map and report why. An unknown error allows a labelled point without a circle. Never substitute the origin.

### Overview

Use an equirectangular full sky. Its straight labelled graticule and direct inverse make navigation and testing simple. East (increasing RA) is left, north up. The nominal 720 × 360 view uses `x = 720 − 2 RA` and `y = 180 − 2 Dec` for degrees, with 0° at the seam. Invert linearly and wrap RA modulo 360°. Wrap horizontal pan, constrain latitude, and duplicate edge glyphs only for interaction across the seam. Label RA every 30° and Dec every 15° at default scale. Display both the degree and hour convention in the legend. The chart stretches longitude near the poles. At a pole identify all longitudes as one direction. No inference uses screen distance.

Show the current preferred position per case, with instrument toggles and separately labelled rivals when the core has no preference. A larger hit target is a symbol, never the statistical radius. Cluster overlapping targets by screen footprint including wrap copies, expose underlying IDs in a picker and deduplicate copies. Zoom may separate symbols while the case count stays fixed.

### Local field

Select a position to open a north-up gnomonic field centred on it. Choose the smallest comfortable field covering its eligible region and candidates, initially about 60″ wide for the refined example. Change units among degrees, arcminutes and arcseconds. Separate explicit “Compare positions” from automatic refitting. Keep the chosen centre fixed during comparison and label a changed estimate as a refinement. Retain the earlier WXT layer independently.

For centre direction `c` define unit east `e` along increasing RA and north `n = c × e`. With direction `p` and `p · c > 0`, project to `(−p · e, −p · n) / (p · c)` in screen coordinates, then multiply by pixels per tangent unit and translate to the viewport centre. Invert by normalizing `c − x e − y n` after undoing the pixel transform. At a pole choose the RA zero meridian as the orientation reference and label it. Clip the back hemisphere and return to the overview for wide fields.

Sample each spherical small circle using its own centre and tangent basis, project its boundary and subdivide until chord error is below 0.5 CSS px. For a centred radius r in radians, plotted radius is `scale × tan(r)`. Construct a central angular scale bar the same way, separately from the clickable marker. At a scale of 5 px per arcsecond near the centre, 10″ spans about 50 px in radius, with the candidate about 13.41 px away. A twofold zoom doubles both lengths for the same angular labels. No overlay on photographs without verified WCS, epoch and orientation.

## Guided replay

The synthetic A2 pilot is available with `npm run demo:rust:pilot` and starts at 04:34 UTC. The normal Rust demo starts at 08:01 UTC. The overview, field and layer controls are available for the frozen demo. See [the available walkthrough](ui-demo.md#explore).

Use **Synthetic delivery · 22 March 2026 UTC** throughout. Start with 44068 already delivered. At A read the reported radii as text. From the overview milestone select the case in either direction. From the field milestone use the layers below.

| Cutoff | Choose | Expect |
| --- | --- | --- |
| 04:34 | Select EP260321a and toggle WXT | Initial FXT 20″, separate WXT 180″ in the same report. No refinement or optical label. |
| 04:35 | Step to the refinement and inspect the search | The centre moves about 9.83″ and the radius becomes about 10″. The positional query is visible. No optical hit. |
| 07:59 | Inspect pending work | The exposure at 07:35:25 is still absent. The chart cannot reveal its time, position or object name. |
| 08:01 | Select the candidate and open its reasons | One detection 2.68″ from the refined centre. No later report or March 26 data. Images need separate arrivals. |
| 23:10 | Open the new evidence | 44084 describes the existing detection. One candidate remains, with physical identity open. |
| Back to 07:59 | Rewind with the optical image selected | Fall back to the known X-ray position. Remove the optical point, explanations, image, tooltip, search term, counters and axis extent. Match a cold start at 07:59. |

[Browser and geometric checks](acceptance.md#browser-and-map) specify independent controls. A future rotatable sphere could reduce seam confusion while still showing only directions. Add a distance view only to answer a question such as host separation with sourced distance type, units, uncertainty and model. For redshift distances record cosmology and assumptions. Keep sources without distances fully usable in 2D.
