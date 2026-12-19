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

## Deferred

None.

## Stand

Blocked. The evidence review on qualification-r1/ closed with no high or critical findings. Q1 retained the three prerequisites in the source contract and this note. Q2 records the command and exact ID comparison above. The metadata and schemas do not establish native binding or permission for local retention and derived previews. Before a packet probe, confirm current coverage for this exact detection, the endpoint and those terms. A separately keyed permitted native trio is also acceptable. Check both identifiers and three kinds, verify orientation, masks and native pixels, then record the bindings. Keep 0015 in backlog.

Documentation only. Local link and anchor checks, file budgets and git diff --check passed. No CI workflows or project tests read the changed documents. No build or browser rerun. Next independent task is ISSUE-0012.
