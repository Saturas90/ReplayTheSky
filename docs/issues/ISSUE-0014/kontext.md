# ISSUE-0014 · Qualify one image trio

## Anchors

- PROJECT_PLAN.md:69 and the risk table. [0005](../ISSUE-0005/kontext.md#stand) demonstrated the interface. An earlier PNG and the latest one can differ without either being bound to the selected exposure.
- [Image binding](../../data-sources.md#image-binding) lines 67–79. Seek one permitted independent packet for ZTF26aaonmha, detection 3367316265315015017. Confirm coverage, endpoint and terms before a probe. No nightly downloads. Require both identifiers, three distinct named arrays and native-pixel comparisons, or a verified direct packet.
- [Operational limits](../../architecture.md#adr-006--operations-and-recovery) and [A4 and C14](../../acceptance.md#case-a). Never substitute the newest image. Record a precise blocker if verification cannot proceed. Local previews and synthetic tests alone cannot qualify B.

## Verification

Recheck official source documentation and availability of qualifying local evidence. Keep private captures out of Git.

## Evidence

On 2026-12-19 UTC the local preview package contained six PNG files and no independent packet. The ALeRCE schema request at /ztf/v1/openapi.json returned 404. Following the interactive documentation led to the [database schema](https://api.alerce.online/ztf/v1/swagger.json) and [Avro schema](https://avro.alerce.online/swagger.json) (HTTP 200). The latter documents GET /get_avro with oid, candid and survey_id=ztf. The [stamps client](https://alerce.readthedocs.io/en/stable/tutorials/stamps_api.html) supports a chosen detection. Omitting that key is unsafe.

The [object detections](https://api.alerce.online/ztf/v1/objects/ZTF26aaonmha/detections) metadata request at 22:25:38 UTC returned HTTP 200, 23,087 bytes and 39 rows. A row had the exact string 3367316265315015017, fid 1 and has_stamp true. The object ID here is request scope only. At 22:25:59 UTC the [Fink subset](https://api.ztf.fink-portal.org/api/v1/objects?objectId=ZTF26aaonmha&columns=i:candid,i:programid,i:fid,i:jd&output-format=json) returned HTTP 200, 2,032 bytes and 24 rows. The matching integer parsed losslessly with fid 1 and programid 1, the [public survey](https://irsa.ipac.caltech.edu/data/ZTF/docs/ztf_pipelines_deliverables.pdf#page=72). Neither total establishes coverage. Requests used curl.exe with pinned public IPv4, TLS, no proxy or redirects, identity encoding, ten seconds and a 5 MiB cap. Only selected metadata and status were logged locally in coverage.log, program.log, db-docs.log and avro-docs.log.

Requests used bounded HTTPS with pinned public IPv4, no redirects and a 5 MiB cap. IDs were compared losslessly.

At that earlier stage, the [ZTF releases](https://www.ztf.caltech.edu/ztf-public-releases.html), [ALeRCE service and client](https://alerce.readthedocs.io/en/latest/apis.html) and service schemas establish access methods. I could not verify terms covering local retention of this broker packet and derived previews. [IRSA terms](https://irsa.ipac.caltech.edu/data_use_terms.html) describe IRSA holdings. No matching IRSA product or licence for this packet was established. Redistribution and screenshot rights remain separate. No packet, image, default latest or nightly archive was fetched. No native arrays or digests have been qualified.

A repeated full-column March 22 metadata request timed out with curl exit 28 and zero bytes. Narrower requests succeeded.

On 2026-12-20 the [IRSA metadata API](https://irsa.ipac.caltech.edu/docs/program_interface/ztf_api.html) returned one exposure row each for March 22 and 26, both field 417, CCD 14, quadrant 2, filter zg and image type o. Their filefracday values were 20260322316250 and 20260326321759. These rows alone did not bind detections to packets.

Adding `--head` returned HTTP 404 for both quadrant archives.

- `/ibe/data/ztf/products/sci/2026/0322/316250/ztf_20260322316250_000417_zg_c14_o_q2_alerts.tar.gz`
- `/ibe/data/ztf/products/sci/2026/0326/321759/ztf_20260326321759_000417_zg_c14_o_q2_alerts.tar.gz`

HEAD requests for the corresponding `sciimg.fits` paths returned HTTP 200 with Content-Length 37872000 and curl exit 63 under the cap. A March 22 `diffimlog.txt` HEAD returned HTTP 200. The [release guide section 8.a](https://irsa.ipac.caltech.edu/data/ZTF/docs/releases/dr24/ztf_release_notes_dr24.pdf#page=9) supplied naming conventions only. No image data or product bodies were fetched. At that earlier stage these results did not establish coverage, native binding or permission for local retention and derived previews of the ALeRCE packet.

## Direct IRSA qualification

The public [March 22 processing log](https://irsa.ipac.caltech.edu/ibe/data/ztf/products/sci/2026/0322/316250/ztf_20260322316250_000417_zg_c14_o_q2_log.txt) identified the `alerts_ztf.tar.gz` suffix and member. Its SHA-256 was `7dc74b61acedfb5591d219d0f4f251b3faeb6482843bf041f028e14c088ba5dc` and its size was 1,242,169 bytes. The earlier `alerts.tar.gz` HEAD requests above returned 404. The two successful direct archive responses and their exact URLs, UTC retrieval times, sizes and digests are recorded in [irsa.json](irsa.json). No nightly archive was fetched.

The bounded retrieval used fixed HTTPS IRSA URLs and a 5 MiB limit before and after decompression. Binary response bytes were separated from HTTP status before checking either. Only the exact archive basenames belong in `.local/qualification-0014`. The [qualification guide](qualification.md) describes the offline check.

On 2026-12-20 fastavro 1.14.0 independently decoded both packets for ZTF26aaonmha, detections 3367316265315015017 and 3371321755315015006. All six native pixel SHA-256 values and invalid masks matched. No samples were invalid and 23,814 grey and alpha pairs were checked. This qualifies direct IRSA packets, not Fink PNGs or historical availability. ISSUE-0015 remains separate.

The project chose local analysis and private previews of these two public programme 1 observations without image distribution. [IRSA terms sections 1.1–1.4](https://irsa.ipac.caltech.edu/data_use_terms.html) describe CC0 for most public holdings, not a blanket licence. Credit IRSA and ZTF using the [IRSA ZTF overview](https://irsa.ipac.caltech.edu/onlinehelp/ztf/ztf/overview.html), [IRSA service citation](https://doi.org/10.26131/IRSA539) and [ZTF releases](https://www.ztf.caltech.edu/ztf-public-releases.html). These terms do not transfer rights from Fink or ALeRCE.

## Deferred

None.

## Stand

Accepted on the direct IRSA route for both detections. No runtime change or historical availability claim. Local previews only. ISSUE-0015 is ready. Round 1 on packet-r1/ closed without blockers. All three medium findings resolved (packet-r1/findings.md). Gate input packet-input/ on 9ec852d, closing notes in packet-commit/.

After fixing the Avro import, borrowed decoding and Clippy findings, cargo test --locked --offline --example qualify_ztf passed 3 tests including swapped epochs, changed IDs, native order, invalid pixels, digest and length limits. cargo run --locked --offline --example qualify_ztf matched the independent decode and pixel checks above.

Clean Windows checkout, Node 26.15.1, npm 11.21.3, Rust 1.100.1 MSVC. npm ci, cargo fetch --locked, Chromium installation and offline npm run verify passed (166 Cargo including doctest, 65 Vitest, 23 Playwright, browser and workspace checks). The private demo was absent there. Separately passed cargo test --locked --offline --lib --test browser -- --ignored ztf (2), npm run build, the skipped Playwright late-response case and node scripts/rust-ui.mjs browser-tests with both private viewports. These demo checks do not prove packet identity.
