# Offline IRSA packet qualification

The two public programme 1 IRSA archive URLs, retrieval times, sizes and digests are in [irsa.json](irsa.json). The [evidence note](kontext.md#direct-irsa-qualification) explains how the archive names were identified. Do not fetch nightly archives. Place both archives under `.local/qualification-0014` at the repository root with their exact URL basenames. Keep downloads and previews private.

For each `uri` in the manifest use host `irsa.ipac.caltech.edu` and its path. Python selected a global, nonreserved, non-multicast IPv4 A record from DNS and bound it with `--resolve`. The sanitized invocation ran through Python subprocess with a 12-second timeout.

```text
curl.exe -q --silent --show-error --proto '=https' --max-redirs 0 --max-time 10 --noproxy '*' --max-filesize 5242880 --header 'Accept-Encoding: identity' --resolve "${hostName}:443:${addr}" --write-out '\n%{http_code} %{content_type}' "https://${hostName}${path}"
```

This is an HTTPS GET without `-L`. Split binary stdout before interpreting the final status line with `data, _, status = result.stdout.rpartition(b'\n')`. Accept only curl exit 0, HTTP 200 and at most 5 MiB. Compare exact size and SHA-256 with the manifest before saving under an unused exact basename. Stop on any mismatch. The offline check limits decompressed data to 5 MiB and does not extract tar members to disk.

From `crates/replay-evidence`, provision dependencies online and then run the checks.

```sh
cargo fetch --locked
cargo test --locked --offline --lib irsa
cargo run --locked --offline --example qualify_ztf
```

The example takes no arguments. It checks archive and member digests, object and detection identities, exposure fields, cutout names, FITS data, native pixels and invalid masks. Incorrect IDs, altered archives, duplicate members and unsupported FITS layouts fail. A successful run creates a `verified-<timestamp>` directory under `.local/qualification-0014` with `report.json` and six PNGs. The report records binding, digests, orientation and independent image stretches. Previews are not photometric comparisons.

On 2026-12-20 fastavro 1.14.0 independently decoded detections 3367316265315015017 and 3371321755315015006 for ZTF26aaonmha. All six native pixel hashes and invalid masks matched. No values were invalid. The check covered 23,814 grey and alpha pairs. This does not qualify Fink PNGs or establish historical availability. ISSUE-0015 uses the qualified packets in the explicit local IRSA demo.

Credit IRSA and ZTF. See [IRSA terms sections 1.1–1.4](https://irsa.ipac.caltech.edu/data_use_terms.html), the [IRSA ZTF overview](https://irsa.ipac.caltech.edu/onlinehelp/ztf/ztf/overview.html), [IRSA service citation](https://doi.org/10.26131/IRSA539) and [ZTF releases](https://www.ztf.caltech.edu/ztf-public-releases.html). IRSA describes CC0 for most public holdings, not a blanket licence. These terms do not transfer Fink or ALeRCE rights.

Both direct IRSA Avro records have `programid=1`, the public survey in the [ZTF documentation](https://irsa.ipac.caltech.edu/data/ZTF/docs/ztf_pipelines_deliverables.pdf#page=72). [ZTF Public Releases](https://www.ztf.caltech.edu/ztf-public-releases.html) describes real-time alerts. The [IRSA overview](https://irsa.ipac.caltech.edu/onlinehelp/ztf/ztf/overview.html) requires login for proprietary downloads. These two downloads were anonymous, and each packet contains its three FITS cutouts from IRSA. IRSA terms sections 1.1–1.4 name Euclid and Digital Sky Survey as exceptions and no separate restriction for ZTF Avro or its cutouts was found there. This supports the project decision for local retention, checking and private previews with IRSA and ZTF credit. It does not authorize publication or establish broker rights.
