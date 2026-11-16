//! Story and prestige frame trees follow the authored Retail XML sizes and use the
//! approved story text sent by the server.

use game_engine_ui_model::survival_story::{
    ContributionCardView, ContributionFrameView, LegacyChoiceView, ResetConfirmView,
    StoryChapterToastView, SurvivalStoryView,
};
use game_engine_ui_survival::story_component::{
    CLOSE_ACTION, CONTRIBUTE_PREFIX, CONTRIBUTION_FRAME, PAGE_NEXT, PAGE_PREVIOUS,
    PLAYER_CHOICE_FRAME, RESET_CANCEL, RESET_CONFIRM, RESET_CONFIRM_FRAME, STORY_TOAST_FRAME,
    survival_story_screen,
};
use shared::protocol::{
    SurvivalContributionCard, SurvivalContributionState, SurvivalLegacyChoice,
    SurvivalPrestigeOffer,
};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};

fn data_root() {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

fn card(id: u32, can_contribute: bool) -> ContributionCardView {
    let card = SurvivalContributionCard {
        contribution_id: id,
        name: format!("Story project {id}"),
        description: "You: 2. Your group: 5.".into(),
        state: if can_contribute {
            SurvivalContributionState::Building
        } else {
            SurvivalContributionState::Active
        },
        state_amount: 0.25,
        item_id: 4470,
        item_count: 1,
        can_contribute,
        current: 25,
        required: 100,
        mine: 2,
        group: 5,
    };
    ContributionCardView::new(card, "Simple Wood".into(), 133124)
}

fn offer() -> SurvivalPrestigeOffer {
    SurvivalPrestigeOffer {
        object: 99,
        title: "Choose a Legacy".into(),
        confirm: "You start over at level 1 in Campaign 2. Your items, skills, levels, talents and claim stay behind. You keep your background, your reset bonus and every legacy you chose.".into(),
        choices: (0..8)
            .map(|index| SurvivalLegacyChoice {
                key: format!("legacy_{index}"),
                name: format!("Legacy {index}"),
                description: format!("Legacy effect {index}."),
                icon_file_data_id: 133741 + index,
            })
            .collect(),
    }
}

fn sync(view: SurvivalStoryView) -> FrameRegistry {
    data_root();
    let mut shared = SharedContext::new();
    shared.insert(view);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(survival_story_screen);
    screen.sync(&shared, &mut registry);
    registry
}

fn has(registry: &FrameRegistry, name: &str) -> bool {
    registry.get_by_name(name).is_some()
}

fn text(registry: &FrameRegistry, name: &str) -> String {
    let id = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name} missing"));
    match registry
        .get(id)
        .and_then(|frame| frame.widget_data.as_ref())
    {
        Some(WidgetData::FontString(text)) => text.text.clone(),
        Some(WidgetData::Button(button)) => button.text.clone(),
        other => panic!("{name} has no text: {other:?}"),
    }
}

fn onclick(registry: &FrameRegistry, name: &str) -> Option<String> {
    let id = registry
        .get_by_name(name)
        .unwrap_or_else(|| panic!("{name} missing"));
    registry.get(id).and_then(|frame| frame.onclick.clone())
}

#[test]
fn the_collector_uses_retail_contribution_geometry_and_actions() {
    for skin in [ActiveSkin::Forever, ActiveSkin::Modern] {
        set_thread_skin(skin);
        let registry = sync(SurvivalStoryView {
            viewport: [1920.0, 1080.0],
            collector: Some(ContributionFrameView {
                viewport: [1920.0, 1080.0],
                object: 99,
                name: "Lion's Pride Stockpile".into(),
                cards: vec![card(102, true), card(103, false)],
            }),
            ..Default::default()
        });
        assert!(has(&registry, CONTRIBUTION_FRAME));
        let frame = registry
            .get(registry.get_by_name(CONTRIBUTION_FRAME).unwrap())
            .unwrap();
        assert_eq!((frame.width.value(), frame.height.value()), (869.0, 579.0));
        assert_eq!(
            text(&registry, "ContributionCollectionTitle"),
            "Lion's Pride Stockpile"
        );
        let first = registry
            .get(registry.get_by_name("Contribution0HeaderText").unwrap())
            .unwrap();
        assert_eq!(first.width.value(), 203.0);
        assert_eq!(
            text(&registry, "Contribution0HeaderText"),
            "Story project 102"
        );
        assert_eq!(
            text(&registry, "Contribution0Description"),
            "You: 2. Your group: 5."
        );
        assert_eq!(
            onclick(&registry, "Contribution0Contribute").as_deref(),
            Some(format!("{CONTRIBUTE_PREFIX}102").as_str())
        );
        assert_eq!(
            onclick(&registry, "Contribution1Contribute").as_deref(),
            Some("")
        );
        assert_eq!(
            onclick(&registry, "ContributionCollectionClose").as_deref(),
            Some(CLOSE_ACTION)
        );
    }
}

#[test]
fn the_legacy_picker_is_a_paged_retail_player_choice_frame() {
    set_thread_skin(ActiveSkin::Forever);
    let registry = sync(SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        choice: Some(LegacyChoiceView {
            viewport: [1920.0, 1080.0],
            offer: offer(),
            page: 0,
            selected: Some("legacy_0".into()),
            error: None,
        }),
        ..Default::default()
    });
    let frame = registry
        .get(registry.get_by_name(PLAYER_CHOICE_FRAME).unwrap())
        .unwrap();
    assert_eq!((frame.width.value(), frame.height.value()), (600.0, 544.0));
    assert_eq!(text(&registry, "PlayerChoiceTitle"), "Choose a Legacy");
    assert!(has(&registry, "PlayerChoiceOption_legacy_0"));
    assert!(has(&registry, "PlayerChoiceOption_legacy_5"));
    assert!(
        !has(&registry, "PlayerChoiceOption_legacy_6"),
        "paged off-screen options are absent"
    );
    assert!(has(&registry, "PlayerChoiceOption_legacy_0Selected"));
    assert_eq!(
        onclick(&registry, "PlayerChoiceOption_legacy_0").as_deref(),
        Some("survival:story:legacy:legacy_0")
    );
    assert_eq!(
        onclick(&registry, "PlayerChoicePrevious").as_deref(),
        Some("")
    );
    assert_eq!(
        onclick(&registry, "PlayerChoiceNext").as_deref(),
        Some(PAGE_NEXT)
    );
    let second_page = sync(SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        choice: Some(LegacyChoiceView {
            viewport: [1920.0, 1080.0],
            offer: offer(),
            page: 1,
            selected: None,
            error: None,
        }),
        ..Default::default()
    });
    assert!(has(&second_page, "PlayerChoiceOption_legacy_6"));
    assert!(has(&second_page, "PlayerChoiceOption_legacy_7"));
    assert!(!has(&second_page, "PlayerChoiceOption_legacy_0"));
    assert_eq!(
        onclick(&second_page, "PlayerChoicePrevious").as_deref(),
        Some(PAGE_PREVIOUS)
    );
    assert_eq!(
        onclick(&second_page, "PlayerChoiceNext").as_deref(),
        Some("")
    );
}

#[test]
fn the_static_popup_confirms_the_exact_approved_reset_text() {
    let confirm = SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        choice: Some(LegacyChoiceView {
            viewport: [1920.0, 1080.0],
            offer: offer(),
            page: 0,
            selected: Some("legacy_0".into()),
            error: None,
        }),
        confirm: Some(ResetConfirmView {
            viewport: [1920.0, 1080.0],
            title: "Choose a Legacy".into(),
            text: offer().confirm,
            legacy_name: "Quick Study".into(),
        }),
        ..Default::default()
    };
    let registry = sync(confirm);
    let frame = registry
        .get(registry.get_by_name(RESET_CONFIRM_FRAME).unwrap())
        .unwrap();
    assert_eq!((frame.width.value(), frame.height.value()), (420.0, 235.0));
    assert!(
        text(&registry, "SurvivalResetDialogText")
            .contains("Your items, skills, levels, talents and claim stay behind.")
    );
    assert!(text(&registry, "SurvivalResetDialogText").contains("every legacy you chose."));
    assert_eq!(
        onclick(&registry, "SurvivalResetAccept").as_deref(),
        Some(RESET_CONFIRM)
    );
    assert_eq!(
        onclick(&registry, "SurvivalResetCancel").as_deref(),
        Some(RESET_CANCEL)
    );
}

#[test]
fn chapter_toast_uses_retail_invasion_alert_dimensions() {
    let registry = sync(SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        toast: Some(StoryChapterToastView {
            story: "After the Harvest".into(),
            chapter: "Take Back Goldshire".into(),
            place: "Goldshire".into(),
            reward_line: "200 XP  2 × Pathogen Antidote".into(),
            icon_file_data_id: 133518,
            alpha: 0.5,
        }),
        ..Default::default()
    });
    let frame = registry
        .get(registry.get_by_name(STORY_TOAST_FRAME).unwrap())
        .unwrap();
    assert_eq!((frame.width.value(), frame.height.value()), (311.0, 78.0));
    assert_eq!(
        text(&registry, "StoryChapterToastStory"),
        "After the Harvest"
    );
    assert_eq!(
        text(&registry, "StoryChapterToastRewards"),
        "200 XP  2 × Pathogen Antidote"
    );
}
