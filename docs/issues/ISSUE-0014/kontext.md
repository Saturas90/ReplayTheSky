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

For these object and schema requests Python selected a global, nonreserved, non-multicast IPv4 address from DNS and bound it with `--resolve`. The sanitized invocation below ran through Python subprocess with a 12-second timeout.

```text
curl.exe -q --silent --show-error --proto '=https' --max-redirs 0 --max-time 10 --noproxy '*' --max-filesize 5242880 --header 'Accept-Encoding: identity' --resolve "${hostName}:443:${addr}" --write-out '\n%{http_code} %{content_type}' "https://${hostName}${path}"
```

Python split stdout with `data, _, status = result.stdout.rpartition(b'\n')` and accepted only exit 0, HTTP 200 and at most 5242880 bytes. It parsed `rows = json.loads(data)` and compared `str(r.get('candid'))` or, for Fink, `str(r.get('i:candid'))` with `3367316265315015017` without converting through a floating-point number.

The [ZTF releases](https://www.ztf.caltech.edu/ztf-public-releases.html), [ALeRCE service and client](https://alerce.readthedocs.io/en/latest/apis.html) and service schemas establish access methods. I could not verify terms covering local retention of this broker packet and derived previews. [IRSA terms](https://irsa.ipac.caltech.edu/data_use_terms.html) describe IRSA holdings. No matching IRSA product or licence for this packet was established. Redistribution and screenshot rights remain separate. No packet, image, default latest or nightly archive was fetched. No native arrays or digests have been qualified.

On 2026-12-20 UTC the [IRSA metadata API](https://irsa.ipac.caltech.edu/docs/program_interface/ztf_api.html) was checked on `irsa.ipac.caltech.edu` with the curl invocation above. A full-column request for March 22 returned one row. Repeating it timed out with curl exit 28 and no bytes. The two narrower queries below succeeded. For `/ibe/search/ztf/products/sci`, the first narrow request used `POS=149.9287041,0.4184451`, `WHERE=obsjd%3E2461121.81625+AND+obsjd%3C2461121.81628` and `COLUMNS=field,ccdid,qid,filtercode,obsdate,obsjd,filefracday,imgtypecode`. At 14:56:28 UTC it returned HTTP 200, 1,150 bytes and SHA-256 `25465abc122ce942aac121f30c095e52f98b65bf5cf9dece69ee984bb8cb6b6f`. One row gave field 417, CCD 14, quadrant 2, filter zg, obsjd 2461121.816261600, filefracday 20260322316250 and imgtype o.

The second narrow request used the same path and columns with `POS=149.9286519,0.4184419` and `WHERE=obsjd%3E2461125.82175+AND+obsjd%3C2461125.82177`. At 14:57:25 UTC it returned HTTP 200, 1,180 bytes and SHA-256 `f222f23bb02cd2b5059abf004c13137506d9ebaaf9005eb2ff8eaca9928615e3`. One row gave field 417, CCD 14, quadrant 2, filter zg, obsjd 2461125.821759300, filefracday 20260326321759 and imgtype o. These exposure rows do not independently bind either detection to a packet.

Adding `--head` returned HTTP 404 for both quadrant archives.

- `/ibe/data/ztf/products/sci/2026/0322/316250/ztf_20260322316250_000417_zg_c14_o_q2_alerts.tar.gz`
- `/ibe/data/ztf/products/sci/2026/0326/321759/ztf_20260326321759_000417_zg_c14_o_q2_alerts.tar.gz`

HEAD requests for the corresponding `sciimg.fits` paths returned HTTP 200 with Content-Length 37872000 and curl exit 63 under the cap. A March 22 `diffimlog.txt` HEAD returned HTTP 200. The [release guide section 8.a](https://irsa.ipac.caltech.edu/data/ZTF/docs/releases/dr24/ztf_release_notes_dr24.pdf#page=9) supplied naming conventions only. No image data or product bodies were fetched. These results do not establish coverage, native binding or permission for local retention and derived previews of the ALeRCE packet. The existing blocker and prerequisites remain unchanged and 0015 remains in backlog.

## Deferred

None.

## Stand

Blocked. Both exposure rows agree with the March observations. The IRSA alert archive HEAD requests returned 404. The six local previews still lack an independent packet. The ALeRCE endpoint and metadata do not establish permission for retention and derived previews. Verify coverage, endpoint and terms for a keyed packet before probing. An independently permitted native trio is also acceptable. Check both identifiers, three kinds, orientation, masks and native pixels. Keep ISSUE-0015 in backlog. No other issue is ready. ISSUE-0006 and ISSUE-0024 await acceptance.

The IRSA evidence review on irsa-r1/ closed without blockers. I1 added both exact paths. Documentation only on de119bc. Checked the recorded digests and paths, local links, file size and git diff --check. No local build or browser rerun for this note. The preceding full verification passed on [GitHub Actions](https://github.com/Saturas90/ReplayTheSky/actions/runs/50643054606).
