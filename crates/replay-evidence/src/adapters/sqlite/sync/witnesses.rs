//! A different search can only contradict an exact detection key. Pin one
//! differing receipt per current key before publishing, independently of
//! later backdated reports, revalidations or changes to the lookup index.
use super::*;
use sha2::{Digest, Sha256};

fn current(run: &Run) -> BTreeMap<&str, &Measurement> {
    let mut keys = BTreeMap::new();
    for row in run.pages.iter().flat_map(|p| &p.detections) {
        keys.entry(row.candid.as_str()).or_insert(row);
    }
    keys
}

impl Fink {
    // Stream distinct scientific variants only. Never scan revalidations
    // or decode old bodies to establish a negative lookup. Bind the fields
    // used to select a witness, including its original request scope.
    fn variant_set(db: &Connection, synthetic: bool, candid: &str) -> Result<Option<String>> {
        let mut statement = db.prepare(
            "SELECT json_array(v.synthetic,v.candid,v.science,v.received_at,v.handle,v.row_number,
                     e.synthetic,e.received_at,e.refresh,e.revision,e.report,e.seal,
                     d.object_id,d.candid,p.serial,p.seal)
             FROM variants v LEFT JOIN events e ON e.handle=v.handle
             LEFT JOIN detections d ON d.handle=v.handle AND d.row_number=v.row_number
             LEFT JOIN publications p ON p.handle=v.handle
             WHERE v.synthetic=? AND v.candid=? ORDER BY v.science",
        )?;
        let mut records = statement.query(params![synthetic, candid])?;
        let mut hash = Sha256::new();
        let mut any = false;
        while let Some(record) = records.next()? {
            any = true;
            hash.update(record.get::<_, String>(0)?);
            hash.update(b"\n");
        }
        Ok(any.then(|| format!("{:x}", hash.finalize())))
    }

    pub(super) fn check_variant_set(db: &Connection, synthetic: bool, candid: &str) -> Result<()> {
        let key = params![synthetic, candid];
        let expected: Option<String> = db
            .query_row(
                "SELECT seal FROM variant_sets WHERE synthetic=? AND candid=?",
                key,
                |row| row.get(0),
            )
            .optional()?;
        if Self::variant_set(db, synthetic, candid)? != expected {
            return Err(StoreError::Unavailable);
        }
        // A missing set and missing seal can only describe a new key.
        if expected.is_none() && db.prepare(
            "SELECT 1 FROM detections JOIN events USING(handle) WHERE synthetic=? AND candid=?",
        )?.exists(key)? {
            return Err(StoreError::Unavailable);
        }
        Ok(())
    }

    pub(super) fn seal_variant_set(&self, candid: &str) -> Result<()> {
        let seal = Self::variant_set(&self.db, self.mode == Mode::Synthetic, candid)?
            .ok_or(StoreError::Unavailable)?;
        self.db.execute(
            "INSERT INTO variant_sets VALUES(?,?,?)
             ON CONFLICT(synthetic,candid) DO UPDATE SET seal=excluded.seal",
            params![self.mode == Mode::Synthetic, candid, seal],
        )?;
        Ok(())
    }

    // All indexed rows have already been published. The single writer holds
    // the provider lock until the new membership is sealed and committed.
    pub(super) fn select_witnesses(&self, run: &Run, head: &Stored) -> Result<Vec<Variant>> {
        let mut lookup = self.db.prepare(
            "SELECT v.handle,v.row_number,e.revision,e.report FROM variants v JOIN events e USING(handle)
             WHERE v.synthetic=? AND v.candid=? AND v.received_at<=? AND v.science<>? AND e.refresh<>?
             ORDER BY v.received_at,v.science LIMIT 1",
        )?;
        let mut witnesses = vec![];
        for (candid, row) in current(run) {
            Self::check_variant_set(&self.db, self.mode == Mode::Synthetic, candid)?;
            let science = digest(&serde_json::to_vec(&row.science())?);
            let earlier = lookup
                .query_row(
                    params![
                        self.mode == Mode::Synthetic,
                        candid,
                        head.received_at,
                        science,
                        run.refresh
                    ],
                    |r| {
                        Ok(Variant {
                            handle: r.get(0)?,
                            row: r.get::<_, u32>(1)? as usize,
                            revision: r.get(2)?,
                            report_sha256: r.get(3)?,
                            candid: candid.into(),
                        })
                    },
                )
                .optional()?;
            if let Some(variant) = earlier {
                witnesses.push(variant);
            }
        }
        Ok(witnesses)
    }

    pub(super) fn verify_witnesses(&self, run: &Run, head: &Stored) -> Result<()> {
        if run.previous_variants.is_empty() {
            return Ok(());
        }
        let mut keys = current(run);
        let mut sources = BTreeMap::<_, Vec<_>>::new();
        for variant in &run.previous_variants {
            sources.entry(&variant.handle).or_default().push(variant);
        }
        let mut remaining = 32 * 1024 * 1024_usize;
        for (handle, links) in sources {
            let source = self.evidence(handle, false)?;
            let serial = source.serial().ok_or(StoreError::Unavailable)?;
            if source.refresh == run.refresh
                || source.at()? > head.at()?
                || head.serial().is_some_and(|last| serial >= last)
            {
                return Err(StoreError::Unavailable);
            }
            let query: serde_json::Value =
                serde_json::from_str(source.query.as_deref().ok_or(StoreError::Unavailable)?)?;
            let object = query["history"].as_str().ok_or(StoreError::Unavailable)?;
            let query = Lookup::History(ObjectId(object.into()));
            source.require_query(&query)?;
            let data = source.data()?;
            let hash = data.sha256.as_deref().ok_or(StoreError::Unavailable)?;
            remaining = remaining
                .checked_sub(files::size(&self.dir, hash)?)
                .ok_or(StoreError::EvaluationTooLarge)?;
            let page = self
                .decode(&query, &data, source.at()?)?
                .map_err(|_| StoreError::Unavailable)?;
            let previous = page
                .detections
                .iter()
                .map(|row| (row.row, row))
                .collect::<BTreeMap<_, _>>();
            for link in links {
                let old = previous.get(&link.row).ok_or(StoreError::Unavailable)?;
                let now = keys
                    .remove(link.candid.as_str())
                    .ok_or(StoreError::Unavailable)?;
                if old.candid != link.candid
                    || old.same_science(now)
                    || link.report_sha256 != source.report
                    || link.revision != source.revision
                {
                    return Err(StoreError::Unavailable);
                }
            }
        }
        Ok(())
    }
}
