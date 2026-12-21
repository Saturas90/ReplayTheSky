use super::*;
use crate::core::{angles, decimal, time};

impl Plan {
    /// Rebuild the work list from this refresh's received prefix. Initially
    /// pass an empty slice. Schedule cones before the coalesced histories.
    pub fn evaluate<'a>(
        &'a self,
        pages: &'a [Page],
        cutoff: UtcTime,
    ) -> Result<Evaluation<'a>, InvalidRefresh> {
        self.evaluate_with_conflicts(pages, cutoff, &BTreeSet::new())
    }

    /// Validated receipts and conflicts are still inspectable when the
    /// assessment budget is exhausted. No spatial or attachment decisions.
    pub(crate) fn evidence<'a>(
        &'a self,
        pages: &'a [Page],
        cutoff: UtcTime,
        previous: &BTreeSet<&str>,
    ) -> Result<Evaluation<'a>, InvalidRefresh> {
        if time::Tai::from_utc(cutoff).is_none() || cutoff < self.scope.report_cutoff {
            return Err(InvalidRefresh::WrongScope);
        }
        let mut due = BTreeMap::<_, Vec<_>>::new();
        let mut synthetic = None;
        for page in pages.iter().filter(|p| p.received_at <= cutoff) {
            if time::Tai::from_utc(page.received_at).is_none()
                || page.received_at < self.scope.report_cutoff
                || synthetic
                    .replace(page.synthetic)
                    .is_some_and(|s| s != page.synthetic)
            {
                return Err(InvalidRefresh::WrongScope);
            }
            due.entry(&page.query).or_default().push(page);
        }
        // Keep the plan's cone order. Coalesce named and returned histories
        // by borrowed ID before copying the key into its single work item.
        let mut cones = Vec::new();
        let mut histories = BTreeMap::new();
        for (query, origins) in &self.seeds {
            match query {
                Lookup::Cone(_) => cones.push((query.clone(), origins.clone())),
                Lookup::History(id) => {
                    histories.insert(id, origins.clone());
                }
            }
        }
        let mut cones = cones.into_iter();
        let mut requests = Vec::new();
        while let Some((query, origins)) = cones.next().or_else(|| {
            histories
                .pop_first()
                .map(|(id, origins)| (Lookup::History(id.clone()), origins))
        }) {
            let mut replies = due.remove(&query).unwrap_or_default();
            replies.sort_unstable_by_key(|page| page.number);
            let mut next_page = Some(1);
            let mut earliest = self.scope.report_cutoff;
            for page in &replies {
                if next_page != Some(page.number) || page.received_at < earliest {
                    return Err(InvalidRefresh::InconsistentPages);
                }
                earliest = page.received_at;
                next_page = match page.state {
                    PageState::More => {
                        Some(page.number.checked_add(1).ok_or(InvalidRefresh::TooLarge)?)
                    }
                    PageState::Last | PageState::Truncated => None,
                };
                for object in &page.objects {
                    histories
                        .entry(&object.object_id)
                        .or_default()
                        .push(Origin::Returned {
                            cone: requests.len(),
                            page: page.number,
                            row: object.row,
                        });
                }
            }
            requests.push(Work {
                query,
                origins,
                pages: replies,
                next_page,
            });
        }
        if !due.is_empty() {
            return Err(InvalidRefresh::WrongScope);
        }
        Ok(Evaluation {
            scope: &self.scope,
            cutoff,
            conflicting_candids: conflicts(&requests, previous),
            requests,
            pending_followups: vec![],
            spatial: vec![],
            attachments: vec![],
        })
    }

    /// Old measurements can contradict a current row. They cannot supply
    /// missing follow-ups, complete a page or contribute new candidates.
    pub(crate) fn evaluate_with_conflicts<'a>(
        &'a self,
        pages: &'a [Page],
        cutoff: UtcTime,
        previous: &BTreeSet<&str>,
    ) -> Result<Evaluation<'a>, InvalidRefresh> {
        let mut result = self.evidence(pages, cutoff, previous)?;
        let mut budget = 100_000_usize;
        for (history, work) in result.requests.iter().enumerate() {
            let Lookup::History(object) = &work.query else {
                continue;
            };
            let mut cones = BTreeMap::new();
            for origin in &work.origins {
                if let Origin::Returned { cone, page, .. } = *origin {
                    let received = result.requests[cone].pages[page as usize - 1].received_at;
                    cones.entry(cone).or_insert(received);
                }
            }
            // A previously named lookup cannot supply a later cone.
            if let Some(first) = work.pages.first()
                && !work.origins.iter().any(|o| matches!(o, Origin::Named(_)))
                && cones.values().all(|at| *at > first.received_at)
            {
                return Err(InvalidRefresh::WrongScope);
            }
            for (cone, since) in cones {
                if work.pages.first().is_none_or(|p| p.received_at < since) {
                    result
                        .pending_followups
                        .push(PendingFollowup { cone, history });
                }
                let Lookup::Cone(circle) = &result.requests[cone].query else {
                    return Err(InvalidRefresh::WrongScope);
                };
                let (centre, radius) = circle.geometry()?;
                let mut seen = BTreeSet::new();
                for page in work.pages.iter().filter(|p| p.received_at >= since) {
                    for row in &page.detections {
                        let conflict = result.conflicting_candids.contains(row.candid.as_str());
                        if !conflict && !seen.insert(&row.candid) {
                            continue;
                        }
                        budget = budget.checked_sub(1).ok_or(InvalidRefresh::TooLarge)?;
                        let distance = angles::between(centre.each_ref(), row.centre.each_ref())
                            .ok_or(InvalidRefresh::WrongScope)?;
                        let inside = distance
                            .within(&radius, None)
                            .ok_or(InvalidRefresh::WrongScope)?;
                        result.spatial.push(Spatial {
                            cone,
                            history,
                            page: page.number,
                            row: row.row,
                            candid: &row.candid,
                            separation_arcsec: distance.arcsec,
                            inside,
                            candidate: inside && !conflict,
                        });
                    }
                }
            }
            for claim in self.descriptions.iter().filter(|m| m.object == *object) {
                result.attachments.push(attach(
                    claim,
                    work,
                    &result.conflicting_candids,
                    &mut budget,
                )?);
            }
        }
        result
            .spatial
            .sort_by_key(|s| (s.cone, s.history, s.candid));
        Ok(result)
    }
}

impl Circle {
    fn geometry(&self) -> Result<([Angle; 2], Angle), InvalidRefresh> {
        let [ra, dec] = self.centre_deg();
        Ok((
            [
                Angle::right_ascension(ra).map_err(|_| InvalidRefresh::WrongScope)?,
                Angle::declination(dec).map_err(|_| InvalidRefresh::WrongScope)?,
            ],
            Angle::positive_arcseconds(self.radius_arcsec())
                .map_err(|_| InvalidRefresh::WrongScope)?,
        ))
    }
}

fn conflicts<'a>(work: &[Work<'a>], previous: &BTreeSet<&str>) -> BTreeSet<&'a str> {
    let mut first = BTreeMap::new();
    let mut conflicts = BTreeSet::new();
    for row in work
        .iter()
        .flat_map(|w| &w.pages)
        .flat_map(|p| &p.detections)
    {
        let earlier = first.entry(row.candid.as_str()).or_insert(row);
        if previous.contains(row.candid.as_str()) || !earlier.same_science(row) {
            conflicts.insert(row.candid.as_str());
        }
    }
    conflicts
}

impl Measurement {
    /// Keep replay comparisons and the durable scientific variant index in
    /// agreement. Row offsets and raw decimal spellings are provenance.
    pub(crate) fn science(&self) -> impl Serialize + Ord + '_ {
        let metadata = self
            .metadata
            .iter()
            .map(|(key, value)| {
                (
                    *key,
                    if self.decimal_metadata.contains(key) {
                        (Some(decimal::key(value)), None)
                    } else {
                        (None, Some(value.as_str()))
                    },
                )
            })
            .collect::<Vec<_>>();
        (
            &self.object_id,
            decimal::key(&self.ra_deg),
            decimal::key(&self.dec_deg),
            self.filter_id,
            decimal::key(&self.jd),
            decimal::key(&self.mag),
            self.sigma_mag.as_deref().map(decimal::key),
            metadata,
            self.synthetic_start_utc,
        )
    }

    pub(crate) fn same_science(&self, row: &Self) -> bool {
        self.science() == row.science()
    }
}

fn compatible(claim: &Description, row: &Measurement) -> bool {
    if row.band.is_some_and(|b| b != claim.band) {
        return false;
    }
    if let (Some(t), Some(start)) = (claim.utc, row.synthetic_start_utc)
        && !time::rounds_to(start, t)
    {
        return false;
    }
    let (Some(sigma), Some(error)) = (&claim.sigma_mag, &row.sigma_mag) else {
        return true;
    };
    decimal::overlap([&claim.mag, &row.mag, sigma, error, &claim.rounding])
}

fn attach<'a>(
    claim: &Description,
    work: &Work<'a>,
    conflicts: &BTreeSet<&str>,
    budget: &mut usize,
) -> Result<Attachment<'a>, InvalidRefresh> {
    use MentionState::*;
    let mut possible = BTreeSet::new();
    let mut matches = BTreeSet::new();
    let mut unknown_band = false;
    let mut unknown_time = claim.utc.is_none();
    for row in work.pages.iter().flat_map(|p| &p.detections) {
        *budget = budget.checked_sub(1).ok_or(InvalidRefresh::TooLarge)?;
        if compatible(claim, row) {
            possible.insert(row.candid.as_str());
            unknown_band |= row.band.is_none();
            unknown_time |= row.synthetic_start_utc.is_none();
            if row.band.is_some() && claim.utc.is_some() && row.synthetic_start_utc.is_some() {
                matches.insert(row.candid.as_str());
            }
        }
    }
    let complete = work
        .pages
        .last()
        .is_some_and(|p| p.state == PageState::Last)
        && work
            .pages
            .iter()
            .all(|p| p.synthetic && p.quarantine.is_empty())
        && work
            .pages
            .iter()
            .any(|p| p.complete_bin_utc.is_some() && p.complete_bin_utc == claim.utc);
    let (state, reason) = if !possible.is_disjoint(conflicts) {
        (
            ConflictingDetection,
            "Conflicting detection fields or object identity",
        )
    } else if matches.len() > 1 {
        (Ambiguous, "Multiple compatible detections")
    } else if work.next_page.is_some() {
        (IncompleteCoverage, "History page pending")
    } else if unknown_time {
        (Unresolved, "Exposure time or time scale unverified")
    } else if unknown_band {
        (UnknownBand, "A possible detection has an unknown filter")
    } else if !complete {
        (
            IncompleteCoverage,
            "No complete coverage of the reported second",
        )
    } else if matches.is_empty() {
        (Unresolved, "No compatible detection")
    } else {
        (Attached, "Unique within the synthetic selection")
    };
    Ok(Attachment {
        origin: claim.anchor,
        state,
        possible,
        reason,
    })
}
