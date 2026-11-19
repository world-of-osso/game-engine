use shared::casting::CastType;
use shared::protocol::{
    SurvivalActionState, SurvivalFarmPlot, SurvivalFieldError, SurvivalFieldWork,
    SurvivalFieldWorkFailed, SurvivalFieldWorkProgress, SurvivalFishing, SurvivalFishingEnd,
    SurvivalFishingRefusal, SurvivalFishingState, SurvivalPlotStage, SurvivalPlotStall,
    SurvivalReel, SurvivalReelTension,
};

use super::*;

const SOIL: u64 = 0x2_0000_01b3;
const CROP: u64 = 0x2_0000_01b4;
const BOBBER: u64 = 0x3_0000_0042;

fn growing() -> SurvivalFarmPlot {
    SurvivalFarmPlot {
        object: SOIL,
        crop_object: Some(CROP),
        stage: SurvivalPlotStage::Growing,
        crop: Some(74840),
        growth: 0.555,
        ripens_in: Some(1_296),
        withers_in: None,
        watered: false,
        infested: true,
        covered: false,
        stall: Some(SurvivalPlotStall::Unwatered),
    }
}

#[test]
fn a_plot_is_found_by_its_soil_and_its_crop() {
    let mut state = SurvivalFieldsState::default();
    state.receive_plot(growing());
    assert_eq!(state.plot(SOIL), Some(&growing()));
    assert_eq!(state.plot(CROP), Some(&growing()));
    // Harvested: the crop object is gone.
    state.receive_plot(SurvivalFarmPlot {
        crop_object: None,
        stage: SurvivalPlotStage::Untilled,
        ..growing()
    });
    assert_eq!(state.plot(CROP), None);
    assert_eq!(state.plot(SOIL).unwrap().stage, SurvivalPlotStage::Untilled);
}

#[test]
fn plot_tooltips_say_how_far_the_crop_is_and_what_it_needs() {
    let text = |plot: &SurvivalFarmPlot| -> Vec<(String, bool)> {
        plot_tooltip_lines(plot)
            .into_iter()
            .map(|line| (line.text, line.warning))
            .collect()
    };
    assert_eq!(
        text(&growing()),
        [
            ("Growth: 55%".into(), false),
            ("Ripe in 21 Hr 36 Min".into(), false),
            ("Needs water".into(), true),
            ("Infested: half the harvest".into(), true),
        ]
    );
    let ripe = SurvivalFarmPlot {
        stage: SurvivalPlotStage::Ripe,
        growth: 1.0,
        ripens_in: None,
        withers_in: Some(5 * 1440 - 30),
        watered: true,
        infested: false,
        covered: true,
        stall: None,
        ..growing()
    };
    assert_eq!(
        text(&ripe),
        [
            ("Ready to harvest.".into(), false),
            ("Withers in 4 Days 23 Hr".into(), false),
            ("Covered against frost".into(), false),
        ]
    );
    let winter = SurvivalFarmPlot {
        watered: true,
        infested: false,
        stall: Some(SurvivalPlotStall::Winter),
        ..growing()
    };
    assert_eq!(
        text(&winter).last().unwrap(),
        &("Nothing grows in winter.".into(), true)
    );
    assert_eq!(game_time_text(45), "45 Min");
    assert_eq!(game_time_text(1440), "1 Day");
    assert_eq!(game_time_text(60 * 3 + 20), "3 Hr 20 Min");
}

#[test]
fn camp_crafting_boiling_uses_the_waterskin_icon_and_its_own_cast() {
    let mut state = SurvivalFieldsState::default();
    let work = SurvivalFieldWork::BoilWaterskin { item_guid: 42 };
    let progress = SurvivalFieldWorkProgress {
        work,
        state: SurvivalActionState::Started { duration_ms: 5_000 },
        spell: None,
        story: None,
    };
    state.receive_progress(progress.clone());
    assert_eq!(state.cast().unwrap().0.spell_name, "Boiling Water");
    let id = field_cast_id(&progress);
    assert_eq!(
        crate::survival_bases::SurvivalBasesState::cast_kind(id),
        None
    );
    assert_eq!(state.cast_item(id), Some(7770));
    state.receive_failed(SurvivalFieldWorkFailed {
        work,
        error: SurvivalFieldError::NeedsLitCampfire,
    });
    assert_eq!(
        state.take_errors(|_| unreachable!()),
        ["You need a lit campfire."]
    );
    state.receive_progress(SurvivalFieldWorkProgress {
        state: SurvivalActionState::Interrupted,
        ..progress
    });
    assert!(state.cast().is_none());
}

#[test]
fn consumption_field_progress_is_an_interruptible_channel_with_the_consumed_item() {
    use shared::casting::CastType;

    let mut state = SurvivalFieldsState::default();
    let progress = SurvivalFieldWorkProgress {
        work: SurvivalFieldWork::Consume { item: 117 },
        state: SurvivalActionState::Started { duration_ms: 6_000 },
        spell: None,
        story: None,
    };
    let cast_id = field_cast_id(&progress);
    assert_eq!(
        crate::survival_bases::SurvivalBasesState::cast_kind(cast_id),
        None
    );
    state.receive_progress(progress.clone());
    assert!(state.working(), "Escape takes the field-action path");
    state.advance(3.0);
    let (cast, item) = state.cast().unwrap();
    assert_eq!(cast.cast_type, CastType::Channel);
    assert_eq!(cast.duration - cast.elapsed, 3.0);
    assert!(cast.interruptible);
    assert_eq!(item, Some(117));
    state.receive_progress(SurvivalFieldWorkProgress {
        state: SurvivalActionState::Interrupted,
        ..progress
    });
    assert!(!state.working());
    assert_eq!(state.take_ended(), [(cast_id, true)]);
    assert_eq!(state.cast_item(cast_id), Some(117), "keep art through fade");
}

/// Field work runs on the player cast bar as its Retail spell, or under its own name and
/// item icon; its end finishes or interrupts the bar; a refusal waits for the
/// UIErrorsFrame.
#[test]
fn story_work_uses_only_the_server_title_icon_and_refusal() {
    let mut state = SurvivalFieldsState::default();
    let work = SurvivalFieldWork::Story { object: 42 };
    let mut progress = SurvivalFieldWorkProgress {
        work,
        state: SurvivalActionState::Started {
            duration_ms: 10_000,
        },
        spell: None,
        story: None,
    };
    state.receive_progress(progress.clone());
    assert!(state.cast().is_none(), "there is no guessed story title");
    progress.story = Some(shared::protocol::SurvivalStoryWorkPresentation {
        title: "Plagued Granary".into(),
        icon_item: 23_480,
    });
    state.receive_progress(progress);
    let (cast, item) = state.cast().expect("server-authored work cast");
    assert_eq!(cast.spell_name, "Plagued Granary");
    assert_eq!(cast.duration, 10.0);
    assert_eq!(item, Some(23_480));
    let id = cast.spell_id;
    state.receive_progress(SurvivalFieldWorkProgress {
        work,
        state: SurvivalActionState::Interrupted,
        spell: None,
        story: None,
    });
    assert_eq!(state.take_ended(), [(id, true)]);
    assert!(state.cast().is_none());
    state.receive_failed(SurvivalFieldWorkFailed {
        work,
        error: SurvivalFieldError::Story("Light a torch first.".into()),
    });
    assert_eq!(
        state.take_errors(|_| String::new()),
        ["Light a torch first."]
    );
}

#[test]
fn field_work_runs_on_the_cast_bar_and_refusals_wait_for_the_error_frame() {
    let mut state = SurvivalFieldsState::default();
    let till = SurvivalFieldWorkProgress {
        work: SurvivalFieldWork::Till { object: SOIL },
        state: SurvivalActionState::Started { duration_ms: 3_000 },
        spell: Some(115_344),
        story: None,
    };
    state.receive_progress(till.clone());
    let (cast, item) = state.cast().unwrap();
    assert_eq!((cast.spell_id, cast.duration, item), (115_344, 3.0, None));
    assert!(cast.spell_name.is_empty(), "named from the spell catalog");
    assert!(state.working());
    state.advance(1.0);
    assert_eq!(state.cast().unwrap().0.elapsed, 1.0);
    state.receive_progress(SurvivalFieldWorkProgress {
        state: SurvivalActionState::Completed,
        ..till
    });
    assert!(state.cast().is_none());
    assert_eq!(state.take_ended(), [(115_344, false)]);

    let cut = SurvivalFieldWorkProgress {
        work: SurvivalFieldWork::CutIce,
        state: SurvivalActionState::Started {
            duration_ms: 10_000,
        },
        spell: None,
        story: None,
    };
    state.receive_progress(cut.clone());
    let (cast, item) = state.cast().unwrap();
    assert_eq!(cast.spell_name, "Cutting Ice");
    assert_eq!(item, Some(853));
    let id = cast.spell_id;
    assert_eq!(state.cast_item(id), Some(853));
    state.receive_progress(SurvivalFieldWorkProgress {
        state: SurvivalActionState::Interrupted,
        ..cut
    });
    assert_eq!(state.take_ended(), [(id, true)]);
    assert_eq!(
        state.cast_item(id),
        Some(853),
        "the icon stays through the fade"
    );

    // A crop without a Retail harvest spell (server-defined spinach, 9000002): the bar
    // says Harvest with the crop's icon.
    state.receive_plot(SurvivalFarmPlot {
        stage: SurvivalPlotStage::Ripe,
        crop: Some(9_000_002),
        ..growing()
    });
    state.receive_progress(SurvivalFieldWorkProgress {
        work: SurvivalFieldWork::Harvest { object: CROP },
        state: SurvivalActionState::Started { duration_ms: 2_000 },
        spell: None,
        story: None,
    });
    let (cast, item) = state.cast().unwrap();
    assert_eq!(
        (cast.spell_name.as_str(), item),
        ("Harvest", Some(9_000_002))
    );

    state.receive_failed(SurvivalFieldWorkFailed {
        work: SurvivalFieldWork::Till { object: SOIL },
        error: SurvivalFieldError::MissingTool { item: 114_979 },
    });
    state.receive_failed(SurvivalFieldWorkFailed {
        work: SurvivalFieldWork::Harvest { object: SOIL },
        error: SurvivalFieldError::NotRipe,
    });
    let names = |item: u32| match item {
        114_979 => "Farmer's Hoe".to_string(),
        _ => String::new(),
    };
    assert_eq!(
        state.take_errors(names),
        ["Requires Farmer's Hoe", "It isn't ripe yet."]
    );
}

/// A cast runs the Fishing channel; the bite keeps it; reeling ends it and shows the
/// tension bar with the window as its neutral zone; the reel is sent when its state
/// changes; an escape shows Retail's text.
#[test]
fn fishing_channels_then_reels_on_the_tension_bar() {
    let mut state = SurvivalFieldsState::default();
    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Cast {
            bobber: BOBBER,
            wait_ms: 30_000,
        },
    });
    let (cast, _) = state.cast().unwrap();
    assert_eq!(cast.spell_id, FISHING_SPELL);
    assert_eq!(cast.cast_type, CastType::Channel);
    assert_eq!(cast.duration, 30.0);
    assert!(!state.working());
    assert_eq!(state.bobber(), Some(BOBBER));
    assert_eq!(state.reel(true), None, "nothing to reel before a bite");
    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Bite {
            bobber: BOBBER,
            window_ms: 5_000,
        },
    });
    assert_eq!(state.fishing(), Some(FishingPhase::Bite));
    assert!(state.cast().is_some());
    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Reeling { bobber: BOBBER },
    });
    assert!(state.cast().is_none());
    assert_eq!(state.take_ended(), [(FISHING_SPELL, false)]);
    assert_eq!(state.tension_bar().shown, None, "no tension yet");
    let tension = SurvivalReelTension {
        tension: 0.5,
        low: 0.32,
        high: 0.68,
        landed: 0.1,
        pulling: false,
    };
    state.receive_tension(tension);
    let bar = state.tension_bar().shown.unwrap();
    assert_eq!(bar.value, 0.5);
    assert!((bar.neutral_center - 0.5).abs() < 1e-6);
    assert!((bar.neutral_size - 0.36).abs() < 1e-6);
    assert_eq!(bar.moved, None);
    state.receive_tension(SurvivalReelTension {
        tension: 0.6,
        ..tension
    });
    assert_eq!(state.tension_bar().shown.unwrap().moved, Some(Moved::Right));
    state.advance(1.0);
    assert_eq!(
        state.tension_bar().shown.unwrap().moved,
        None,
        "the arrow fades"
    );
    assert_eq!(state.reel(true), Some(SurvivalReel { held: true }));
    assert_eq!(state.reel(true), None, "sent once");
    assert_eq!(state.reel(false), Some(SurvivalReel { held: false }));

    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Ended(SurvivalFishingEnd::Lost),
    });
    assert_eq!(state.tension_bar().shown, None);
    assert_eq!(state.fishing(), None);
    assert_eq!(
        state.take_errors(|_| String::new()),
        ["Your fish got away!"]
    );

    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Refused(SurvivalFishingRefusal::NoBait),
    });
    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Cast {
            bobber: BOBBER,
            wait_ms: 30_000,
        },
    });
    state.receive_fishing(SurvivalFishing {
        state: SurvivalFishingState::Ended(SurvivalFishingEnd::NoBite),
    });
    assert_eq!(state.take_ended(), [(FISHING_SPELL, true)]);
    assert_eq!(
        state.take_errors(|_| String::new()),
        ["Requires Fishing Bait", "No fish are hooked."]
    );
}

#[test]
fn a_landed_fish_is_kept_for_its_loot_line_and_other_ends_are_not() {
    let mut state = SurvivalFieldsState::default();
    for end in [
        SurvivalFishingEnd::Caught { item: 6291 },
        SurvivalFishingEnd::Lost,
        SurvivalFishingEnd::Caught { item: 6303 },
    ] {
        state.receive_fishing(SurvivalFishing {
            state: SurvivalFishingState::Ended(end),
        });
    }
    assert_eq!(state.take_caught(), [6291, 6303]);
    assert!(state.take_caught().is_empty(), "printed once");
}

/// Felling a tree runs Harvesting Timber on the cast bar; a refusal waits for the error
/// frame and the felling's end finishes or interrupts the bar.
#[test]
fn felling_runs_harvesting_timber_on_the_cast_bar() {
    use shared::protocol::{
        SURVIVAL_FELLING_SPELL, SurvivalWoodcuttingError, SurvivalWoodcuttingFailed,
        SurvivalWoodcuttingProgress,
    };
    const TREE: u64 = 0x4_0000_0007;
    let mut state = SurvivalFieldsState::default();
    state.receive_felling_failed(SurvivalWoodcuttingFailed {
        tree: TREE,
        error: SurvivalWoodcuttingError::NoAxe,
    });
    assert_eq!(state.take_errors(|_| String::new()), ["Requires Axe"]);
    assert!(state.cast().is_none());

    state.receive_felling(SurvivalWoodcuttingProgress {
        tree: TREE,
        state: SurvivalActionState::Started {
            duration_ms: 10_500,
        },
        spell: SURVIVAL_FELLING_SPELL,
    });
    let (cast, item) = state.cast().unwrap();
    assert_eq!((cast.spell_id, cast.duration, item), (269_331, 10.5, None));
    assert_eq!(cast.cast_type, CastType::Normal);
    assert!(state.felling());
    assert!(
        !state.working(),
        "Escape cancels the felling, not field work"
    );
    state.advance(4.0);
    assert_eq!(state.cast().unwrap().0.elapsed, 4.0);

    state.receive_felling(SurvivalWoodcuttingProgress {
        tree: TREE,
        state: SurvivalActionState::Interrupted,
        spell: SURVIVAL_FELLING_SPELL,
    });
    assert!(state.cast().is_none());
    assert!(!state.felling());
    assert_eq!(state.take_ended(), [(269_331, true)]);

    state.receive_felling(SurvivalWoodcuttingProgress {
        tree: TREE,
        state: SurvivalActionState::Started { duration_ms: 3000 },
        spell: SURVIVAL_FELLING_SPELL,
    });
    state.receive_felling(SurvivalWoodcuttingProgress {
        tree: TREE,
        state: SurvivalActionState::Completed,
        spell: SURVIVAL_FELLING_SPELL,
    });
    assert_eq!(state.take_ended(), [(269_331, false)]);
    assert!(state.cast().is_none());
}
