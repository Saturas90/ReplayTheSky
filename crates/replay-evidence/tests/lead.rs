//! Frozen protocol controls. No data here enter a performance sample.
use replay_evidence::adapters::{case_a, snapshot};
use replay_evidence::core::{
    Mode,
    correlation::evaluate,
    lead::{Dates, Exclusion, Mention, Pair, Proposal, Sample, Trial},
    time::{Format, Rounding, Time},
};
use std::collections::BTreeMap;

const PAIR: Pair = Pair {
    episode: "event/01",
    candidate: "survey/0007",
};

fn exact(raw: &str) -> Result<Time<'_>, String> {
    Time::parse(raw, Format::Utc, Rounding::Exact).ok_or_else(|| format!("invalid UTC {raw}"))
}

#[test]
fn case_a_cannot_turn_a_replayed_detection_into_a_historical_lead() -> Result<(), String> {
    let through = exact("2026-03-22T23:10:00Z")?.latest;
    let pilot = snapshot(&case_a::pilot(), through.utc().ok_or("unsupported cutoff")?)?;
    assert!(!evaluate(&pilot).candidates.is_empty());
    let mut trial = Trial {
        through,
        mode: pilot.mode,
        editions: BTreeMap::new(),
        proposals: &[],
        mentions: &[],
    };
    for mode in [pilot.mode, Mode::Reconstruction] {
        trial.mode = mode;
        assert_eq!(
            trial.lead(PAIR, Sample::Development),
            Err(Exclusion::NonStrictClock)
        );
    }
    for mode in [Mode::StrictReceived, Mode::StrictPublic] {
        let archive = case_a::archive::Archive::new(mode, true).ok_or("unsupported archive")?;
        let strict = archive.prefix(through)?;
        assert!(evaluate(&strict).candidates.is_empty());
        trial.mode = strict.mode;
        assert_eq!(
            trial.lead(PAIR, Sample::Development),
            Err(Exclusion::Development)
        );
    }
    Ok(())
}

#[test]
fn a_correction_needs_its_own_bound_on_the_selected_clock() -> Result<(), String> {
    // Case B edition timestamps. The association and local deliveries below
    // are arithmetic controls, unrelated to an actual public claim.
    let original = exact("2026-12-16T12:09:04.400Z")?;
    let edit = exact("2026-12-16T13:08:16.224Z")?;
    let receipt = exact("2026-12-16T13:20:00Z")?.latest;
    let reference = exact("2026-12-16T13:15:00Z")?;
    let mut trial = Trial {
        through: receipt,
        mode: Mode::StrictPublic,
        editions: BTreeMap::from([
            ("GCN/46458/v1", Dates::published(&original)),
            ("GCN/46458/v2", Dates::published(&edit)),
            ("ref/1", Dates::published(&reference)),
        ]),
        proposals: &[receipt, edit.latest, original.latest].map(|at| Proposal {
            pair: PAIR,
            at,
            inputs: &["GCN/46458/v2"],
        }),
        mentions: &[Mention {
            pair: PAIR,
            edition: "ref/1",
        }],
    };
    let measure = |t: &Trial<'_>| {
        t.lead(PAIR, Sample::CoveredMatch)
            .map(|lead| lead.nanoseconds())
    };
    assert_eq!(measure(&trial), Ok(403_776_000_000..=403_776_000_000));
    trial.mode = Mode::StrictReceived;
    trial
        .editions
        .get_mut("GCN/46458/v1")
        .ok_or("missing v1")?
        .received = Some(original.latest);
    assert_eq!(measure(&trial), Err(Exclusion::UnavailableInputs));
    trial
        .editions
        .get_mut("GCN/46458/v2")
        .ok_or("missing v2")?
        .received = Some(receipt);
    assert_eq!(measure(&trial), Ok(-300_000_000_000..=-300_000_000_000));
    Ok(())
}

#[test]
fn all_inputs_must_be_available_at_the_reproduced_proposal() -> Result<(), String> {
    let rounded = Time::parse("2026-01-01T00:00:02Z", Format::Utc, Rounding::Rounded)
        .ok_or("invalid rounded UTC")?;
    let search = exact("2026-01-01T00:00:02Z")?;
    let mut trial = Trial {
        mode: Mode::StrictPublic,
        through: rounded.latest,
        editions: BTreeMap::from([
            (
                "cone/01",
                Dates {
                    public_capture: Some(search.latest),
                    ..Dates::default()
                },
            ),
            ("alert/01", Dates::published(&rounded)),
        ]),
        proposals: &[Proposal {
            pair: PAIR,
            at: search.latest,
            inputs: &["cone/01", "alert/01"],
        }],
        mentions: &[Mention {
            pair: PAIR,
            edition: "alert/01",
        }],
    };
    assert_eq!(
        trial.lead(PAIR, Sample::CoveredMatch),
        Err(Exclusion::UnavailableInputs)
    );
    let original = trial.proposals;
    let replayed = [Proposal {
        pair: PAIR,
        at: rounded.latest,
        inputs: &["cone/01", "alert/01"],
    }];
    trial.proposals = &replayed;
    let result = trial
        .lead(PAIR, Sample::CoveredMatch)
        .map(|lead| lead.nanoseconds());
    assert_eq!(result, Ok(-1_000_000_000..=0));

    // Neither individual claim supplies the whole earliest interval.
    let single = trial.mentions;
    trial.editions.insert("ref/2", Dates::published(&search));
    trial.mentions = &[
        Mention {
            pair: PAIR,
            edition: "alert/01",
        },
        Mention {
            pair: PAIR,
            edition: "ref/2",
        },
    ];
    assert_eq!(
        trial
            .lead(PAIR, Sample::CoveredMatch)
            .map(|lead| lead.nanoseconds()),
        Ok(-1_000_000_000..=-500_000_000)
    );

    // A later uncertain claim cannot erase a known earlier one.
    trial.through = search.latest;
    let independent = [Proposal {
        pair: PAIR,
        at: search.latest,
        inputs: &["cone/01"],
    }];
    trial.proposals = &independent;
    let earlier = exact("2026-01-01T00:00:01Z")?;
    trial.editions.insert("ref/2", Dates::published(&earlier));
    assert_eq!(
        trial
            .lead(PAIR, Sample::CoveredMatch)
            .map(|lead| lead.nanoseconds()),
        Ok(-1_000_000_000..=-1_000_000_000)
    );
    // A public capture narrows both eligibility and the statement's upper bound.
    trial.mentions = single;
    assert_eq!(
        trial.lead(PAIR, Sample::CoveredMatch),
        Err(Exclusion::UnknownPublication)
    );
    trial.proposals = original;
    trial
        .editions
        .get_mut("alert/01")
        .ok_or("missing alert")?
        .public_capture = Some(search.latest);
    assert_eq!(
        trial
            .lead(PAIR, Sample::CoveredMatch)
            .map(|lead| lead.nanoseconds()),
        Ok(-500_000_000..=0)
    );
    trial.editions.remove("cone/01");
    assert_eq!(
        trial.lead(PAIR, Sample::CoveredMatch),
        Err(Exclusion::UnavailableInputs)
    );
    Ok(())
}

#[test]
fn first_matching_pair_survives_reordering_repeats_and_the_leap_second() -> Result<(), String> {
    let start = exact("2016-12-31T23:59:59Z")?;
    let first = exact("2017-01-01T00:00:00Z")?;
    let later = exact("2017-01-01T00:00:04Z")?;
    let other = Pair {
        candidate: "survey/7",
        ..PAIR
    };
    let mut proposals = [later.latest, start.latest, start.latest].map(|at| Proposal {
        pair: PAIR,
        at,
        inputs: &["input"],
    });
    let mut mentions = [
        Mention {
            pair: other,
            edition: "input",
        },
        Mention {
            pair: PAIR,
            edition: "ref/b",
        },
        Mention {
            pair: PAIR,
            edition: "ref/a",
        },
    ];
    for _ in 0..2 {
        let mut trial = Trial {
            mode: Mode::StrictPublic,
            through: later.latest,
            editions: BTreeMap::from([
                ("input", Dates::published(&start)),
                ("ref/a", Dates::published(&first)),
                ("ref/b", Dates::published(&later)),
            ]),
            proposals: &proposals,
            mentions: &mentions,
        };
        let result = trial
            .lead(PAIR, Sample::CoveredMatch)
            .map(|lead| lead.nanoseconds());
        assert_eq!(result, Ok(2_000_000_000..=2_000_000_000));
        assert_eq!(
            trial.lead(other, Sample::CoveredMatch),
            Err(Exclusion::NoProposal)
        );
        for (sample, reason) in [
            (Sample::Unadjudicated, Exclusion::Unadjudicated),
            (Sample::IncompleteCoverage, Exclusion::IncompleteCoverage),
        ] {
            assert_eq!(trial.lead(PAIR, sample), Err(reason));
        }
        trial.through = start.latest;
        assert_eq!(
            trial.lead(PAIR, Sample::CoveredMatch),
            Err(Exclusion::NoMention)
        );
        trial.through = later.latest;
        for capture in [later.latest, exact("2017-01-01T00:00:05Z")?.latest] {
            trial.editions.insert(
                "ref/a",
                Dates {
                    public_capture: Some(capture),
                    ..Dates::default()
                },
            );
            assert_eq!(
                trial.lead(PAIR, Sample::CoveredMatch),
                Err(Exclusion::UnknownPublication)
            );
        }
        proposals.reverse();
        mentions.reverse();
    }
    Ok(())
}
