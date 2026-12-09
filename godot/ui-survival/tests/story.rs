//! Story and prestige frame trees follow the authored Retail XML sizes and use the
//! approved story text sent by the server.

use game_engine_ui_model::bag_data::{InventorySlot, InventoryState};
use game_engine_ui_model::game_tooltip::GameTooltip;
use game_engine_ui_model::survival_story::{
    ContributionCardView, ContributionFrameView, LegacyChoiceView, ResetConfirmView,
    StoryChapterToastView, SurvivalStoryView,
};
use game_engine_ui_survival::story_component::{
    CLOSE_ACTION, CONTRIBUTE_PREFIX, CONTRIBUTION_FRAME, PAGE_NEXT, PAGE_PREVIOUS,
    PLAYER_CHOICE_FRAME, RESET_CANCEL, RESET_CONFIRM, RESET_CONFIRM_FRAME, STORY_TOAST_FRAME,
    survival_story_screen,
};
use shared::item_data::ItemDefinitionSource;
use shared::protocol::{
    SurvivalContributionCard, SurvivalContributionState, SurvivalLegacyChoice,
    SurvivalPrestigeOffer,
};
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::WidgetData;
use ui_toolkit::layout_values::Val;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::strata::FrameStrata;
use ui_toolkit::widgets::button::ButtonState;
use ui_toolkit::widgets::texture::TextureSource;

#[test]
fn xp_only_chapter_end_opens_a_forever_toast_without_an_item_catalog() {
    use game_engine_ui_model::survival_story::{EXPERIENCE_ICON, chapter_toast};
    use shared::protocol::SurvivalStoryChapterEnded;

    set_thread_skin(ActiveSkin::Forever);
    let end = SurvivalStoryChapterEnded {
        world_id: 1,
        story: "After the Harvest".into(),
        act: 1,
        chapter: "The Siege of Goldshire".into(),
        place: "Goldshire".into(),
        experience: 200,
        items: vec![],
        points: 1,
        top_contributors: vec!["Wren".into()],
        chat_line: "Most of the work was done by Wren.".into(),
    };
    let mut toast = chapter_toast(&end, None).unwrap().unwrap();
    assert_eq!(toast.icon_file_data_id, EXPERIENCE_ICON);
    toast.alpha = 1.0;
    let registry = sync(SurvivalStoryView {
        viewport: [1920., 1080.],
        toast: Some(toast),
        ..Default::default()
    });
    assert!(has(&registry, STORY_TOAST_FRAME));
    assert_eq!(text(&registry, "StoryChapterToastRewards"), "200 XP");
}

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
    ContributionCardView::new(card, 133_124, "Simple Wood", &InventoryState::default())
}

fn carried_stack(
    item_id: u32,
    count: u32,
    definition_source: ItemDefinitionSource,
) -> InventorySlot {
    InventorySlot {
        item_id,
        count,
        definition_source,
        ..Default::default()
    }
}

#[test]
fn contribution_hover_follows_the_selected_supply_and_carried_bags() {
    use ItemDefinitionSource::{Forever70205, Retail};

    set_thread_skin(ActiveSkin::Forever);
    data_root();
    let mut inventory = InventoryState {
        slots: vec![
            vec![
                carried_stack(4470, 2, Retail),
                carried_stack(4470, 50, Forever70205),
            ],
            vec![
                carried_stack(4470, 3, Retail),
                carried_stack(4359, 7, Retail),
            ],
        ],
        bank_slots: vec![vec![carried_stack(4470, 20, Retail)]],
        ..Default::default()
    };
    let mut supply = card(102, true).card;
    supply.item_count = 2;
    let mut shared = SharedContext::new();
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    let mut screen = Screen::new(survival_story_screen);
    let mut hover = |supply, icon, name: &str, inventory: &InventoryState| {
        shared.insert(SurvivalStoryView {
            viewport: [1920., 1080.],
            collector: Some(ContributionFrameView {
                viewport: [1920., 1080.],
                cards: vec![ContributionCardView::new(supply, icon, name, inventory)],
            }),
            ..Default::default()
        });
        screen.sync(&shared, &mut registry);
        contribution_hover(&registry)
    };

    let (enabled, stocked) = hover(supply.clone(), 135_435, "Simple Wood", &inventory);
    assert!(enabled);
    assert_eq!(stocked.content.title, "You have 5/2 Simple Wood.");
    assert_eq!(stocked.content.title_color, [1.0, 0.82, 0.0, 1.0]);

    inventory.slots[0][0] = InventorySlot::default();
    inventory.slots[1][0] = InventorySlot::default();
    supply.can_contribute = false;
    let (enabled, missing) = hover(supply.clone(), 135_435, "Simple Wood", &inventory);
    assert!(!enabled);
    assert_eq!(missing.content.title, "You have 0/2 Simple Wood.");
    assert_eq!(missing.content.title_color, [0.5, 0.5, 0.5, 1.0]);

    supply.item_id = 4359;
    supply.item_count = 5;
    supply.can_contribute = true;
    let (enabled, changed) = hover(supply, 134_068, "Handful of Copper Bolts", &inventory);
    assert!(enabled);
    assert_eq!(
        changed.content.title,
        "You have 7/5 Handful of Copper Bolts."
    );
    assert!(changed.content.lines.is_empty());
}

fn contribution_hover(registry: &FrameRegistry) -> (bool, GameTooltip) {
    let button_id = registry.get_by_name("Contribution0Contribute").unwrap();
    let frame = registry.get(button_id).unwrap();
    let Some(WidgetData::Button(button)) = &frame.widget_data else {
        panic!("Contribution tooltip owner is not a button");
    };
    let enabled = button.state != ButtonState::Disabled;
    let binding = frame.tooltip.as_ref().expect("Contribute tooltip binding");
    let tooltip = GameTooltip::from_binding(binding, enabled, [40.0, 60.0, 169.0, 24.0])
        .expect("Contribute hover must display the supply");
    (enabled, tooltip)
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
                cards: vec![card(102, true), card(103, false)],
            }),
            ..Default::default()
        });
        assert!(has(&registry, CONTRIBUTION_FRAME));
        let frame = registry
            .get(registry.get_by_name(CONTRIBUTION_FRAME).unwrap())
            .unwrap();
        assert_eq!((frame.width.value(), frame.height.value()), (869.0, 579.0));
        assert!(!has(&registry, "ContributionCollectionTitle"));
        let first_header = registry
            .get(registry.get_by_name("Contribution0Header").unwrap())
            .unwrap();
        let second_header = registry
            .get(registry.get_by_name("Contribution1Header").unwrap())
            .unwrap();
        assert_eq!(first_header.position.top, Val::Px(62.0));
        assert_eq!(first_header.position.left, Val::Px(47.5));
        let state_border = registry
            .get(registry.get_by_name("Contribution0StateBorder").unwrap())
            .unwrap();
        let state_icon = registry
            .get(registry.get_by_name("Contribution0StateIcon").unwrap())
            .unwrap();
        let description = registry
            .get(registry.get_by_name("Contribution0Description").unwrap())
            .unwrap();
        let status_fill = registry
            .get(registry.get_by_name("Contribution0StatusFill").unwrap())
            .unwrap();
        let contribute_button = registry
            .get(registry.get_by_name("Contribution0Contribute").unwrap())
            .unwrap();
        assert_eq!(state_border.position.top, Val::Px(95.0));
        assert_eq!(state_icon.position.top, Val::Px(102.0));
        assert_eq!(state_icon.height.value(), 83.0);
        assert_eq!(description.position.top, Val::Px(248.0));
        assert_eq!(status_fill.position.left, Val::Px(64.0));
        assert_eq!(status_fill.position.top, Val::Px(473.0));
        assert_eq!(
            (status_fill.width.value(), status_fill.height.value()),
            (56.0, 15.0)
        );
        assert_eq!(contribute_button.position.top, Val::Px(512.0));
        assert_eq!(second_header.position.left, Val::Px(311.5));
        let first = registry
            .get(registry.get_by_name("Contribution0HeaderText").unwrap())
            .unwrap();
        assert_eq!(first.width.value(), 203.0);
        assert_eq!(first.height.value(), 22.0);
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
            text(&registry, "Contribution0ContributeText"),
            "Contribute 1"
        );
        assert_eq!(text(&registry, "Contribution1ContributeText"), "Contribute");
        for (name, expected) in [
            ("Contribution0StateName", [1.0, 209.0 / 255.0, 0.0, 1.0]),
            (
                "Contribution1StateName",
                [26.0 / 255.0, 1.0, 26.0 / 255.0, 1.0],
            ),
        ] {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let Some(WidgetData::FontString(label)) = &frame.widget_data else {
                panic!("{name} must show the contribution state");
            };
            assert_eq!(label.color, expected);
        }
        assert_eq!(
            onclick(&registry, "Contribution1Contribute").as_deref(),
            Some("")
        );
        assert!(has(&registry, "Contribution0ContributeIcon"));
        assert!(!has(&registry, "Contribution1ContributeIcon"));
        let icon = registry
            .get(registry.get_by_name("Contribution0ContributeIcon").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(icon)) = &icon.widget_data else {
            panic!("the Retail contribute button item icon must render as a texture");
        };
        assert_eq!(icon.source, TextureSource::FileDataId(133_124));
        assert!(!has(&registry, "Contribution0RequiredItemIcon"));
        assert!(!has(&registry, "Contribution0RequiredItem"));
        assert!(!has(&registry, "Contribution0StatusText"));
        assert_eq!(
            onclick(&registry, "ContributionCollectionClose").as_deref(),
            Some(CLOSE_ACTION)
        );
    }
}

#[test]
fn the_collector_fits_its_full_long_project_name() {
    set_thread_skin(ActiveSkin::Forever);
    let mut project = card(102, true);
    project.card.name = "Supplies for the Lion's Pride".into();
    let registry = sync(SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        collector: Some(ContributionFrameView {
            viewport: [1920.0, 1080.0],
            cards: vec![project],
        }),
        ..Default::default()
    });
    let header = registry
        .get(registry.get_by_name("Contribution0HeaderText").unwrap())
        .unwrap();
    let Some(WidgetData::FontString(label)) = &header.widget_data else {
        panic!("Contribution header must show its project name");
    };
    assert_eq!(label.text, "Supplies for the Lion's Pride");
    let (text_width, _) =
        ui_toolkit::text_measure::measure_text(&label.text, label.font, label.font_size)
            .expect("Contribution font is loaded");
    assert!(text_width <= header.width.value());
}

#[test]
fn a_contribution_without_a_state_hides_unavailable_atlas_art() {
    set_thread_skin(ActiveSkin::Forever);
    let mut data = card(104, false).card;
    data.state = SurvivalContributionState::None;
    let registry = sync(SurvivalStoryView {
        viewport: [1920.0, 1080.0],
        collector: Some(ContributionFrameView {
            viewport: [1920.0, 1080.0],
            cards: vec![ContributionCardView::new(
                data,
                133_124,
                "Simple Wood",
                &InventoryState::default(),
            )],
        }),
        ..Default::default()
    });
    assert!(!has(&registry, "Contribution0StateIcon"));
    assert!(!has(&registry, "Contribution0StatusFill"));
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
    assert_eq!(frame.strata, FrameStrata::High);
    for index in 0..6 {
        let tile = registry
            .get(
                registry
                    .get_by_name(&format!("PlayerChoiceOption_legacy_{index}Tile"))
                    .unwrap(),
            )
            .unwrap();
        let icon = registry
            .get(
                registry
                    .get_by_name(&format!("PlayerChoiceOption_legacy_{index}Icon"))
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(tile.position.left, Val::Px(0.0));
        assert_eq!(tile.position.top, Val::Px(0.0));
        assert_eq!(icon.position.left, Val::Px(16.0));
        assert_eq!(icon.position.top, Val::Px(16.0));
    }
    for index in 0..6 {
        assert_eq!(
            text(
                &registry,
                &format!("PlayerChoiceOption_legacy_{index}Description")
            ),
            format!("Legacy effect {index}.")
        );
    }
    assert_eq!(text(&registry, "PlayerChoiceTitle"), "Choose a Legacy");
    assert_eq!(text(&registry, "PlayerChoicePageText"), "Page 1/2");
    let middle = registry
        .get(registry.get_by_name("PlayerChoiceTitleMiddle").unwrap())
        .unwrap();
    assert_eq!(middle.position.left, Val::Px(192.0));
    assert_eq!(middle.width.value(), 216.0);
    for name in ["PlayerChoicePrevious", "PlayerChoiceNext"] {
        let button = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        assert_eq!((button.width.value(), button.height.value()), (32.0, 32.0));
        let Some(WidgetData::Button(art)) = &button.widget_data else {
            panic!("PagingControls arrows must be actionable buttons");
        };
        assert!(art.normal_texture.is_some());
        assert!(art.pushed_texture.is_some());
        assert!(art.disabled_texture.is_some());
    }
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
    assert_eq!(text(&second_page, "PlayerChoicePageText"), "Page 2/2");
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
    assert_eq!(frame.strata, FrameStrata::Dialog);
    for name in ["SurvivalResetAccept", "SurvivalResetCancel"] {
        let button = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        assert_eq!(button.strata, frame.strata);
        assert!(button.frame_level > frame.frame_level);
    }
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
            reward_line: "200 XP  2 × Pathogen Antidote  4 × Wool Bandage".into(),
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
        "200 XP  2 × Pathogen Antidote  4 × Wool Bandage"
    );
    let rewards = registry
        .get(registry.get_by_name("StoryChapterToastRewards").unwrap())
        .unwrap();
    let title = registry
        .get(registry.get_by_name("StoryChapterToastTitle").unwrap())
        .unwrap();
    let (Val::Px(title_top), Val::Px(rewards_top)) = (title.position.top, rewards.position.top)
    else {
        panic!("toast lines must use authored pixel offsets");
    };
    let lower_vine_trim_top = 64.0; // Atlas member 5009.
    assert!(title_top + title.height.value() <= rewards_top);
    assert!(rewards_top + rewards.height.value() <= lower_vine_trim_top);
    let Some(WidgetData::FontString(label)) = &rewards.widget_data else {
        panic!("missing reward label");
    };
    let (pixels, _) =
        ui_toolkit::text_measure::measure_text(&label.text, label.font, label.font_size)
            .expect("chapter toast font is loaded");
    assert!(
        pixels <= rewards.width.value() + 1.0,
        "reward text must fit the Retail alert"
    );
}
