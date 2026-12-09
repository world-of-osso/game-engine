//! Survival story's native frames (game-server `docs/specs/survival-mode.md` section 23):
//! the Retail ContributionCollectionFrame (`Blizzard_Contribution.xml`), PlayerChoiceFrame
//! (`Blizzard_PlayerChoice.xml`) and StaticPopup (`Blizzard_StaticPopup_Game/GameDialog.xml`)
//! shapes. Their story and prestige lines come from the approved strings table; buttons use
//! Retail frame labels and send only IDs to the server.

use game_engine_ui_model::bank_art::{WHITE, texture};
use game_engine_ui_model::quest_art::{
    DynName, HIGHLIGHT_FONT_COLOR, NORMAL_FONT_COLOR, named_atlas_texture, panel_button,
};
use game_engine_ui_model::survival_story::{
    ContributionCardView, ContributionFrameView, LegacyChoiceView, ResetConfirmView,
    StoryChapterToastView, SurvivalStoryView,
};
use game_engine_ui_model::ui::screens::inworld_unit_frames_component::inworld_unit_frames_art::AtlasArt;
use game_engine_ui_model::ui::strata::FrameStrata;
use shared::protocol::SurvivalLegacyChoice;
use ui_toolkit::rsx;
use ui_toolkit::screen::SharedContext;
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::font_string::{FontColor, GameFont};

pub const CONTRIBUTION_FRAME: &str = "ContributionCollectionFrame";
pub const PLAYER_CHOICE_FRAME: &str = "PlayerChoiceFrame";
pub const RESET_CONFIRM_FRAME: &str = "SurvivalPrestigeConfirm";
pub const STORY_TOAST_FRAME: &str = "SurvivalStoryChapterToast";
pub const CLOSE_ACTION: &str = "survival:story:close";
pub const CONTRIBUTE_PREFIX: &str = "survival:story:contribute:";
pub const CHOICE_PREFIX: &str = "survival:story:legacy:";
pub const PAGE_PREVIOUS: &str = "survival:story:page:previous";
pub const PAGE_NEXT: &str = "survival:story:page:next";
pub const RESET_CONFIRM: &str = "survival:story:reset:confirm";
pub const RESET_CANCEL: &str = "survival:story:reset:cancel";

const CONTRIBUTION_WIDTH: f32 = 869.0;
const CONTRIBUTION_HEIGHT: f32 = 579.0;
const CONTRIBUTION_CARD_WIDTH: f32 = 256.0;
const CONTRIBUTION_CARD_HEIGHT: f32 = 455.0;
const CONTRIBUTION_CARD_GAP: f32 = 8.0;
const CONTRIBUTION_LEFT_PADDING: f32 = 45.0;
const CONTRIBUTION_TOP_PADDING: f32 = 62.0;
const CONTRIBUTION_HEADER_WIDTH: f32 = 251.0;
const CONTRIBUTION_HEADER_HEIGHT: f32 = 39.0;
const CONTRIBUTION_HEADER_TEXT_HORIZONTAL_INSET: f32 = 24.0;
const CONTRIBUTION_HEADER_TEXT_TOP_INSET: f32 = 4.0;
const CONTRIBUTION_HEADER_TEXT_BOTTOM_INSET: f32 = 13.0;
const CONTRIBUTION_HEADER_TEXT_WIDTH: f32 =
    CONTRIBUTION_HEADER_WIDTH - 2.0 * CONTRIBUTION_HEADER_TEXT_HORIZONTAL_INSET;
const CONTRIBUTION_HEADER_TEXT_HEIGHT: f32 = CONTRIBUTION_HEADER_HEIGHT
    - CONTRIBUTION_HEADER_TEXT_TOP_INSET
    - CONTRIBUTION_HEADER_TEXT_BOTTOM_INSET;
const CONTRIBUTION_STATE_HEADER_OVERLAP: f32 = 6.0;
const CONTRIBUTION_STATE_TOP: f32 = CONTRIBUTION_HEADER_HEIGHT - CONTRIBUTION_STATE_HEADER_OVERLAP;
const CONTRIBUTION_STATE_HEIGHT: f32 = 150.0;
const CONTRIBUTION_STATE_BORDER_WIDTH: f32 = 205.0;
const CONTRIBUTION_STATE_BORDER_HEIGHT: f32 = 97.0;
const CONTRIBUTION_STATE_ICON_INSET: f32 = 7.0;
const CONTRIBUTION_STATE_ICON_WIDTH: f32 =
    CONTRIBUTION_STATE_BORDER_WIDTH - 2.0 * CONTRIBUTION_STATE_ICON_INSET;
const CONTRIBUTION_STATE_ICON_HEIGHT: f32 =
    CONTRIBUTION_STATE_BORDER_HEIGHT - 2.0 * CONTRIBUTION_STATE_ICON_INSET;
const CONTRIBUTION_STATE_TEXT_BACKGROUND_WIDTH: f32 = 207.0;
const CONTRIBUTION_STATE_TEXT_BACKGROUND_HEIGHT: f32 = 30.0;
const CONTRIBUTION_STATE_TEXT_BACKGROUND_OFFSET: f32 = 10.0;
const CONTRIBUTION_DESCRIPTION_WIDTH: f32 = 204.0;
const CONTRIBUTION_DESCRIPTION_HEIGHT: f32 = 103.0;
const CONTRIBUTION_DESCRIPTION_LEFT_INSET: f32 = 26.0;
const CONTRIBUTION_DESCRIPTION_TOP_INSET: f32 = 3.0;
const CONTRIBUTION_STATUS_WIDTH: f32 = 224.0;
const CONTRIBUTION_STATUS_HEIGHT: f32 = 15.0;
const CONTRIBUTION_STATUS_BOTTOM_INSET: f32 = 29.0;
const CONTRIBUTION_STATUS_TOP: f32 =
    CONTRIBUTION_CARD_HEIGHT - CONTRIBUTION_STATUS_BOTTOM_INSET - CONTRIBUTION_STATUS_HEIGHT;
const CONTRIBUTION_STATUS_X_OFFSET: f32 = 3.0;
const CONTRIBUTION_STATUS_BACKGROUND_OUTSET: f32 = 2.0;
const CONTRIBUTION_STATUS_FRAME_OUTSET: f32 = 8.0;
const CONTRIBUTION_STATUS_FRAME_WIDTH: f32 =
    CONTRIBUTION_STATUS_WIDTH + 2.0 * CONTRIBUTION_STATUS_FRAME_OUTSET;
const CONTRIBUTION_STATUS_FRAME_HEIGHT: f32 =
    CONTRIBUTION_STATUS_HEIGHT + 2.0 * CONTRIBUTION_STATUS_FRAME_OUTSET;
const CONTRIBUTION_STATUS_SPARK_WIDTH: f32 = 8.0;
const CONTRIBUTION_STATUS_SPARK_HEIGHT: f32 = 32.0;
const CONTRIBUTION_STATUS_SPARK_TOP_OFFSET: f32 =
    (CONTRIBUTION_STATUS_HEIGHT - CONTRIBUTION_STATUS_SPARK_HEIGHT) / 2.0;
const CONTRIBUTION_BUTTON_WIDTH: f32 = 169.0;
const CONTRIBUTION_BUTTON_HEIGHT: f32 = 24.0;
const CONTRIBUTION_BUTTON_STATUS_OFFSET: f32 = 24.0;
const CONTRIBUTION_BUTTON_TOP: f32 =
    CONTRIBUTION_STATUS_TOP + CONTRIBUTION_STATUS_HEIGHT + CONTRIBUTION_BUTTON_STATUS_OFFSET;
const CONTRIBUTION_BUTTON_ICON_SIZE: f32 = 16.0;
const CONTRIBUTION_DISABLED_FONT_COLOR: &str = "0.5,0.5,0.5,1.0";
const CHOICE_WIDTH: f32 = 600.0;
const CHOICE_HEIGHT: f32 = 544.0;
const CHOICE_TILE_WIDTH: f32 = 232.0;
const CHOICE_TILE_HEIGHT: f32 = 123.0;
const CHOICES_PER_PAGE: usize = 6;
const CHOICE_GRID_COLUMNS: usize = 2;
const CHOICE_GRID_TOP: f32 = 112.0;
const CHOICE_ROW_GAP: f32 = 8.0;
const CHOICE_PAGING_TOP: f32 = CHOICE_GRID_TOP
    + (CHOICES_PER_PAGE / CHOICE_GRID_COLUMNS) as f32 * CHOICE_TILE_HEIGHT
    + (CHOICES_PER_PAGE / CHOICE_GRID_COLUMNS - 1) as f32 * CHOICE_ROW_GAP;
const PAGE_ARROW_SIZE: f32 = 32.0;
const PAGE_ARROW_GAP: f32 = 5.0;

/// The complete story surface. Each member is a separate top-level Retail frame.
pub fn survival_story_screen(ctx: &SharedContext) -> Element {
    let view = ctx
        .get::<SurvivalStoryView>()
        .expect("SurvivalStoryView in context");
    [
        view.collector.as_ref().map(contribution_frame),
        view.choice.as_ref().map(legacy_choice_frame),
        view.confirm.as_ref().map(reset_confirmation),
        view.toast.as_ref().map(chapter_toast),
    ]
    .into_iter()
    .flatten()
    .flatten()
    .collect()
}

fn contribution_frame(view: &ContributionFrameView) -> Element {
    let cards: Element = view
        .cards
        .iter()
        .enumerate()
        .flat_map(|(index, card)| {
            let left = CONTRIBUTION_LEFT_PADDING
                + index as f32 * (CONTRIBUTION_CARD_WIDTH + CONTRIBUTION_CARD_GAP);
            contribution_card(card, left, index)
        })
        .collect();
    let background = named_atlas_texture(
        "ContributionCollectionBackground".into(),
        "Legionfall_Background",
        (0.0, 0.0, CONTRIBUTION_WIDTH, CONTRIBUTION_HEIGHT),
    );
    let close_left = CONTRIBUTION_WIDTH - 15.0 - 32.0;
    let close_top = 18.0;
    let close_background = named_atlas_texture(
        "ContributionCollectionCloseBackground".into(),
        "Legionfall_ExitFrame",
        (close_left - 0.5, close_top, 33.0, 32.0),
    );
    let close = close_button(
        "ContributionCollectionClose",
        (close_left, close_top),
        CLOSE_ACTION,
    );
    rsx! {
        r#frame {
            name: {DynName(CONTRIBUTION_FRAME.into())},
            width: CONTRIBUTION_WIDTH,
            height: CONTRIBUTION_HEIGHT,
            pos_type: "absolute",
            left: "50%",
            top: "50%",
            translate_x: "-50%",
            translate_y: "-50%",
            strata: FrameStrata::High,
            {background}
            {cards}
            {close_background}
            {close}
        }
    }
}

/// Retail ContributionTemplate geometry: header 251×39, state 256×150, description
/// 103 px high, status bar 224×15 and ContributeButton 169×24.
fn contribution_card(card: &ContributionCardView, left: f32, index: usize) -> Element {
    let prefix = format!("Contribution{index}");
    let top = CONTRIBUTION_TOP_PADDING;
    let action = format!("{CONTRIBUTE_PREFIX}{}", card.card.contribution_id);
    let contribute = contribution_button(
        card,
        format!("{prefix}Contribute"),
        &action,
        (
            left + (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_BUTTON_WIDTH) / 2.0,
            top + CONTRIBUTION_BUTTON_TOP,
            CONTRIBUTION_BUTTON_WIDTH,
            CONTRIBUTION_BUTTON_HEIGHT,
        ),
    );
    [
        contribution_header(card, &prefix, left, top),
        contribution_state(card, &prefix, left, top),
        contribution_description(card, &prefix, left, top),
        contribution_progress(card, &prefix, left, top),
        contribute,
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn contribution_header(card: &ContributionCardView, prefix: &str, left: f32, top: f32) -> Element {
    let header_left = (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_HEADER_WIDTH) / 2.0;
    let header = named_atlas_texture(
        format!("{prefix}Header"),
        card.state_banner_atlas,
        (
            left + header_left,
            top,
            CONTRIBUTION_HEADER_WIDTH,
            CONTRIBUTION_HEADER_HEIGHT,
        ),
    );
    let (name_width, _) =
        ui_toolkit::text_measure::measure_text(&card.card.name, GameFont::FrizQuadrata, 16.0)
            .expect("Contribution header font is loaded");
    let font_size = if name_width > CONTRIBUTION_HEADER_TEXT_WIDTH {
        16.0 * CONTRIBUTION_HEADER_TEXT_WIDTH / name_width
    } else {
        16.0
    };
    let header_text = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}HeaderText"))},
            width: CONTRIBUTION_HEADER_TEXT_WIDTH,
            height: CONTRIBUTION_HEADER_TEXT_HEIGHT,
            text: {card.card.name.as_str()},
            font: GameFont::FrizQuadrata,
            font_size,
            font_color: "0,0,0,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: {left + header_left + CONTRIBUTION_HEADER_TEXT_HORIZONTAL_INSET},
            top: {top + CONTRIBUTION_HEADER_TEXT_TOP_INSET},
        }
    };
    [header, header_text].into_iter().flatten().collect()
}

fn contribution_state(card: &ContributionCardView, prefix: &str, left: f32, top: f32) -> Element {
    let border = contribution_state_art(card, prefix, left, top);
    let label = contribution_state_label(card, prefix, left, top);
    [border, label].into_iter().flatten().collect()
}

fn contribution_state_art(
    card: &ContributionCardView,
    prefix: &str,
    left: f32,
    top: f32,
) -> Element {
    let border_left = (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_STATE_BORDER_WIDTH) / 2.0;
    let border_top = top + CONTRIBUTION_STATE_TOP;
    let border = named_atlas_texture(
        format!("{prefix}StateBorder"),
        card.state_border_atlas,
        (
            left + border_left,
            border_top,
            CONTRIBUTION_STATE_BORDER_WIDTH,
            CONTRIBUTION_STATE_BORDER_HEIGHT,
        ),
    );
    let icon = optional_named_atlas_texture(
        format!("{prefix}StateIcon"),
        card.state_icon_atlas,
        (
            left + border_left + CONTRIBUTION_STATE_ICON_INSET,
            border_top + CONTRIBUTION_STATE_ICON_INSET,
            CONTRIBUTION_STATE_ICON_WIDTH,
            CONTRIBUTION_STATE_ICON_HEIGHT,
        ),
    );
    let text_background_left =
        (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_STATE_TEXT_BACKGROUND_WIDTH) / 2.0;
    let text_background_top =
        border_top + CONTRIBUTION_STATE_BORDER_HEIGHT + CONTRIBUTION_STATE_TEXT_BACKGROUND_OFFSET;
    let text_background = named_atlas_texture(
        format!("{prefix}StateTextBackground"),
        "Legionfall_BuildingInfoBackground",
        (
            left + text_background_left,
            text_background_top,
            CONTRIBUTION_STATE_TEXT_BACKGROUND_WIDTH,
            CONTRIBUTION_STATE_TEXT_BACKGROUND_HEIGHT,
        ),
    );
    [border, icon, text_background]
        .into_iter()
        .flatten()
        .collect()
}

fn contribution_state_label(
    card: &ContributionCardView,
    prefix: &str,
    left: f32,
    top: f32,
) -> Element {
    let label_left = (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_STATE_TEXT_BACKGROUND_WIDTH) / 2.0;
    let label_top = top
        + CONTRIBUTION_STATE_TOP
        + CONTRIBUTION_STATE_BORDER_HEIGHT
        + CONTRIBUTION_STATE_TEXT_BACKGROUND_OFFSET;
    rsx! {
        fontstring {
            name: {DynName(format!("{prefix}StateName"))},
            width: CONTRIBUTION_STATE_TEXT_BACKGROUND_WIDTH,
            height: CONTRIBUTION_STATE_TEXT_BACKGROUND_HEIGHT,
            text: {card.state_text},
            font: GameFont::FrizQuadrata,
            font_size: 13.0,
            font_color: {FontColor(card.state_color)},
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: {left + label_left},
            top: label_top,
        }
    }
}

fn contribution_description(
    card: &ContributionCardView,
    prefix: &str,
    left: f32,
    top: f32,
) -> Element {
    let description_top = top
        + CONTRIBUTION_STATE_TOP
        + CONTRIBUTION_STATE_HEIGHT
        + CONTRIBUTION_DESCRIPTION_TOP_INSET;
    rsx! {
        fontstring {
            name: {DynName(format!("{prefix}Description"))},
            width: CONTRIBUTION_DESCRIPTION_WIDTH,
            height: CONTRIBUTION_DESCRIPTION_HEIGHT,
            text: {card.card.description.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 12.0,
            font_color: "0.10,0.08,0.05,1",
            justify_h: "LEFT",
            justify_v: "TOP",
            word_wrap: true,
            pos_type: "absolute",
            left: {left + CONTRIBUTION_DESCRIPTION_LEFT_INSET},
            top: description_top,
        }
    }
}

fn contribution_progress(
    card: &ContributionCardView,
    prefix: &str,
    left: f32,
    top: f32,
) -> Element {
    let status_left = left
        + (CONTRIBUTION_CARD_WIDTH - CONTRIBUTION_STATUS_WIDTH) / 2.0
        + CONTRIBUTION_STATUS_X_OFFSET;
    let status_top = top + CONTRIBUTION_STATUS_TOP;
    let background = named_atlas_texture(
        format!("{prefix}StatusBackground"),
        "Legionfall_BarBackground",
        (
            status_left - CONTRIBUTION_STATUS_BACKGROUND_OUTSET,
            status_top - CONTRIBUTION_STATUS_BACKGROUND_OUTSET,
            CONTRIBUTION_STATUS_WIDTH + 2.0 * CONTRIBUTION_STATUS_BACKGROUND_OUTSET,
            CONTRIBUTION_STATUS_HEIGHT + 2.0 * CONTRIBUTION_STATUS_BACKGROUND_OUTSET,
        ),
    );
    let percent = card.card.state_amount.clamp(0.0, 1.0);
    let fill = optional_named_atlas_texture(
        format!("{prefix}StatusFill"),
        card.state_bar_atlas,
        (
            status_left,
            status_top,
            CONTRIBUTION_STATUS_WIDTH * percent,
            CONTRIBUTION_STATUS_HEIGHT,
        ),
    );
    let border = named_atlas_texture(
        format!("{prefix}StatusFrame"),
        "Legionfall_BarFrame",
        (
            status_left - CONTRIBUTION_STATUS_FRAME_OUTSET,
            status_top - CONTRIBUTION_STATUS_FRAME_OUTSET,
            CONTRIBUTION_STATUS_FRAME_WIDTH,
            CONTRIBUTION_STATUS_FRAME_HEIGHT,
        ),
    );
    let spark = contribution_status_spark(card, prefix, status_left, status_top, percent);
    [background, fill, border, spark]
        .into_iter()
        .flatten()
        .collect()
}

fn contribution_status_spark(
    card: &ContributionCardView,
    prefix: &str,
    status_left: f32,
    status_top: f32,
    percent: f32,
) -> Element {
    if card.card.state != shared::protocol::SurvivalContributionState::Building {
        return Element::default();
    }
    if percent <= 0.0 || percent >= 1.0 {
        return Element::default();
    }
    named_atlas_texture(
        format!("{prefix}StatusSpark"),
        "Legionfall_BarSpark",
        (
            status_left + CONTRIBUTION_STATUS_WIDTH * percent
                - CONTRIBUTION_STATUS_SPARK_WIDTH / 2.0,
            status_top + CONTRIBUTION_STATUS_SPARK_TOP_OFFSET,
            CONTRIBUTION_STATUS_SPARK_WIDTH,
            CONTRIBUTION_STATUS_SPARK_HEIGHT,
        ),
    )
}

fn optional_named_atlas_texture(
    name: String,
    atlas: &str,
    (left, top, width, height): (f32, f32, f32, f32),
) -> Element {
    if atlas.is_empty() {
        Element::default()
    } else {
        named_atlas_texture(name, atlas, (left, top, width, height))
    }
}

fn read_contribution_button_text(card: &ContributionCardView) -> String {
    if card.card.state == shared::protocol::SurvivalContributionState::Building {
        game_engine_ui_model::global_strings::require("CONTIBUTION_REQUIRED_ITEM")
            .replace("%s", &card.card.item_count.to_string())
    } else {
        game_engine_ui_model::global_strings::require("CONTRIBUTION_DISABLED").to_owned()
    }
}

fn measure_contribution_button_label(
    text: &str,
    button_width: f32,
    show_item_icon: bool,
) -> (f32, f32, f32) {
    let font = GameFont::FrizQuadrata;
    let font_size = 12.0;
    let label_width = ui_toolkit::text_measure::measure_text(text, font, font_size)
        .expect("Retail contribution button label metrics")
        .0;
    let icon_gap = if show_item_icon {
        ui_toolkit::text_measure::measure_text(" ", font, font_size)
            .expect("Retail contribution button spacing metrics")
            .0
    } else {
        0.0
    };
    let icon_width = if show_item_icon {
        CONTRIBUTION_BUTTON_ICON_SIZE
    } else {
        0.0
    };
    let label_left = (button_width - label_width - icon_gap - icon_width) / 2.0;
    (label_width, label_left, label_left + label_width + icon_gap)
}

fn build_contribution_button_label(
    card: &ContributionCardView,
    name: &str,
    (button_width, button_height): (f32, f32),
) -> (Element, f32) {
    let show_item_icon = card.card.state == shared::protocol::SurvivalContributionState::Building;
    let text = read_contribution_button_text(card);
    let (label_width, label_left, icon_left) =
        measure_contribution_button_label(&text, button_width, show_item_icon);
    let label_color = if card.card.can_contribute {
        HIGHLIGHT_FONT_COLOR
    } else {
        CONTRIBUTION_DISABLED_FONT_COLOR
    };
    let label = rsx! {
        fontstring {
            name: {DynName(format!("{name}Text"))},
            width: label_width,
            height: button_height,
            text: {text.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 12.0,
            font_color: label_color,
            justify_h: "LEFT",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: label_left,
            top: 0.0,
        }
    };
    (label, icon_left)
}

fn contribution_button_item_icon(
    card: &ContributionCardView,
    name: &str,
    icon_left: f32,
    button_height: f32,
) -> Element {
    if card.card.state != shared::protocol::SurvivalContributionState::Building {
        return Element::default();
    }
    texture(
        format!("{name}Icon"),
        card.item_icon_fdid,
        (
            icon_left,
            (button_height - CONTRIBUTION_BUTTON_ICON_SIZE) / 2.0,
            CONTRIBUTION_BUTTON_ICON_SIZE,
            CONTRIBUTION_BUTTON_ICON_SIZE,
        ),
        WHITE,
    )
}

fn contribution_button(
    card: &ContributionCardView,
    name: String,
    action: &str,
    (left, top, width, height): (f32, f32, f32, f32),
) -> Element {
    let enabled = card.card.can_contribute;
    let disabled = !enabled;
    let action = if enabled { action } else { "" };
    let requirement = card.requirement_tooltip();
    let requirement_color = if card.carried_count >= card.card.item_count {
        NORMAL_FONT_COLOR
    } else {
        CONTRIBUTION_DISABLED_FONT_COLOR
    };
    let (label, icon_left) = build_contribution_button_label(card, &name, (width, height));
    let icon = contribution_button_item_icon(card, &name, icon_left, height);
    rsx! {
        button {
            name: {DynName(name)},
            width,
            height,
            text: "",
            onclick: action,
            disabled,
            tooltip_text: {requirement.as_str()},
            tooltip_text_color: requirement_color,
            tooltip_anchor: "ANCHOR_RIGHT",
            motion_scripts_while_disabled: true,
            strata: FrameStrata::High,
            button_template: "UIPanelButtonTemplate",
            pos_type: "absolute",
            left,
            top,
            {label}
            {icon}
        }
    }
}

/// Retail PlayerChoiceFrame: 600×544, with the neutral choice art and a paged 2×3 grid of
/// PlayerChoiceNormalOptionGridTemplate-sized cards (232×123).
fn legacy_choice_frame(view: &LegacyChoiceView) -> Element {
    let x0 = (CHOICE_WIDTH - 2.0 * CHOICE_TILE_WIDTH - 18.0) / 2.0;
    let visible = view
        .offer
        .choices
        .iter()
        .skip(view.page * CHOICES_PER_PAGE)
        .take(CHOICES_PER_PAGE);
    let choices: Element = visible
        .enumerate()
        .flat_map(|(slot, choice)| {
            let row = slot / CHOICE_GRID_COLUMNS;
            let col = slot % CHOICE_GRID_COLUMNS;
            let left = x0 + col as f32 * (CHOICE_TILE_WIDTH + 18.0);
            let top = CHOICE_GRID_TOP + row as f32 * (CHOICE_TILE_HEIGHT + CHOICE_ROW_GAP);
            legacy_choice_tile(
                choice,
                view.selected.as_deref() == Some(&choice.key),
                left,
                top,
            )
        })
        .collect();
    let frame_art = neutral_choice_frame_art();
    let title = rsx! {
        fontstring {
            name: "PlayerChoiceTitle",
            width: 500.0,
            height: 85.0,
            text: {view.offer.title.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 28.0,
            font_color: "1,0.82,0,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: 50.0,
            top: -33.0,
        }
    };
    let close = close_button(
        "PlayerChoiceClose",
        (CHOICE_WIDTH - 46.0, 7.0),
        RESET_CANCEL,
    );
    let paging = legacy_choice_paging(view);
    let children = [frame_art, title, choices, paging, close]
        .into_iter()
        .flatten()
        .collect::<Element>();
    rsx! {
        r#frame {
            name: {DynName(PLAYER_CHOICE_FRAME.into())},
            width: CHOICE_WIDTH,
            height: CHOICE_HEIGHT,
            pos_type: "absolute",
            left: "50%",
            top: "50%",
            translate_x: "-50%",
            translate_y: "-50%",
            strata: FrameStrata::High,
            {children}
        }
    }
}

/// PagingControlsHorizontalTemplate: PageText, 32 px arrows and 5 px spacing.
fn legacy_choice_paging(view: &LegacyChoiceView) -> Element {
    let pages = view.offer.choices.len().div_ceil(CHOICES_PER_PAGE);
    let page_text = game_engine_ui_model::global_strings::require("PAGE_NUMBER_WITH_MAX")
        .replacen("%d", &(view.page + 1).to_string(), 1)
        .replacen("%d", &pages.to_string(), 1);
    let text_width =
        ui_toolkit::text_measure::measure_text(&page_text, GameFont::FrizQuadrata, 12.0)
            .expect("PagingControls PageText metrics")
            .0;
    let width = text_width + 2.0 * (PAGE_ARROW_SIZE + PAGE_ARROW_GAP);
    let previous = legacy_page_button(
        "PlayerChoicePrevious",
        PAGE_PREVIOUS,
        view.page > 0,
        (130_869, 130_868, 130_867),
        text_width + PAGE_ARROW_GAP,
    );
    let next = legacy_page_button(
        "PlayerChoiceNext",
        PAGE_NEXT,
        view.page + 1 < pages,
        (130_866, 130_865, 130_864),
        text_width + PAGE_ARROW_SIZE + 2.0 * PAGE_ARROW_GAP,
    );
    rsx! {
        r#frame {
            name: "PlayerChoicePagingControls", width, height: PAGE_ARROW_SIZE,
            pos_type: "absolute", left: "50%", translate_x: "-50%", top: CHOICE_PAGING_TOP,
            fontstring {
                name: "PlayerChoicePageText", text: {page_text.as_str()},
                width: text_width, height: PAGE_ARROW_SIZE, font_size: 12.0,
                font_color: HIGHLIGHT_FONT_COLOR, justify_v: "MIDDLE",
                pos_type: "absolute", left: 0.0, top: 0.0,
            }
            {previous}
            {next}
        }
    }
}

fn legacy_page_button(
    name: &str,
    action: &str,
    enabled: bool,
    (up, pushed, disabled_art): (u32, u32, u32),
    left: f32,
) -> Element {
    let disabled = !enabled;
    let action = if enabled { action } else { "" };
    rsx! {
        button {
            name: {DynName(name.into())}, width: PAGE_ARROW_SIZE, height: PAGE_ARROW_SIZE,
            pos_type: "absolute", left, top: 0.0,
            onclick: action, disabled, button_default_skin: false,
            button_fdid_normal: up, button_fdid_pushed: pushed,
            button_fdid_disabled: disabled_art, button_fdid_highlight: 130_757,
            button_highlight_blend_mode: "ADD",
        }
    }
}

fn neutral_choice_frame_art() -> Element {
    let background_name = DynName("PlayerChoiceBackground".into());
    let background = rsx! {
        texture {
            name: {background_name},
            texture_atlas: "UI-Frame-Neutral-BackgroundTile",
            width: CHOICE_WIDTH,
            height: CHOICE_HEIGHT,
            left: 0.0,
            top: 0.0,
            pos_type: "absolute",
            horiz_tile: true,
            vert_tile: true,
            draw_layer: "BACKGROUND",
        }
    };
    let title_left = named_atlas_texture(
        "PlayerChoiceTitleLeft".into(),
        "ui-frame-neutral-titleleft",
        (50.0, -33.0, 202.0, 85.0),
    );
    // PlayerChoiceFrame.Title.Middle overlaps each cap by 60 px.
    let title_middle = rsx! {
        texture {
            name: "PlayerChoiceTitleMiddle",
            texture_atlas: "_ui-frame-neutral-titlemiddle",
            width: 216.0,
            height: 85.0,
            pos_type: "absolute",
            left: 192.0,
            top: -33.0,
            horiz_tile: true,
            draw_layer: "BACKGROUND",
        }
    };
    let title_right = named_atlas_texture(
        "PlayerChoiceTitleRight".into(),
        "ui-frame-neutral-titleright",
        (348.0, -33.0, 202.0, 85.0),
    );
    let top = atlas_tile(
        "PlayerChoiceFrameTop",
        AtlasArt {
            fdid: 2_142_239,
            atlas: (1024.0, 1024.0),
            rect: (0.0, 256.0, 88.0, 118.0),
        },
        (0.0, 0.0, CHOICE_WIDTH, 30.0),
        true,
        false,
    );
    let bottom = atlas_tile(
        "PlayerChoiceFrameBottom",
        AtlasArt {
            fdid: 2_142_239,
            atlas: (1024.0, 1024.0),
            rect: (0.0, 256.0, 120.0, 150.0),
        },
        (0.0, CHOICE_HEIGHT - 30.0, CHOICE_WIDTH, 30.0),
        true,
        false,
    );
    let left = atlas_tile(
        "PlayerChoiceFrameLeft",
        AtlasArt {
            fdid: 2_142_370,
            atlas: (64.0, 256.0),
            rect: (1.0, 31.0, 0.0, 256.0),
        },
        (0.0, 30.0, 30.0, CHOICE_HEIGHT - 60.0),
        false,
        true,
    );
    let right = atlas_tile(
        "PlayerChoiceFrameRight",
        AtlasArt {
            fdid: 2_142_370,
            atlas: (64.0, 256.0),
            rect: (33.0, 63.0, 0.0, 256.0),
        },
        (CHOICE_WIDTH - 30.0, 30.0, 30.0, CHOICE_HEIGHT - 60.0),
        false,
        true,
    );
    [
        background,
        title_left,
        title_middle,
        title_right,
        top,
        bottom,
        left,
        right,
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn atlas_tile(
    name: &str,
    art: AtlasArt,
    (left, top, width, height): (f32, f32, f32, f32),
    horiz_tile: bool,
    vert_tile: bool,
) -> Element {
    let name = DynName(name.into());
    let tex_coords = art.tex_coords(1.0);
    rsx! {
        texture {
            name: {name},
            texture_fdid: {art.fdid},
            tex_coords: {tex_coords.as_str()},
            width,
            height,
            left,
            top,
            pos_type: "absolute",
            horiz_tile,
            vert_tile,
            draw_layer: "BORDER",
        }
    }
}

fn legacy_choice_tile(
    choice: &SurvivalLegacyChoice,
    selected: bool,
    left: f32,
    top: f32,
) -> Element {
    let frame_name = format!("PlayerChoiceOption_{}", choice.key);
    let select = format!("{CHOICE_PREFIX}{}", choice.key);
    let tile = named_atlas_texture(
        format!("{frame_name}Tile"),
        "ui-frame-neutral-cardparchment",
        (0.0, 0.0, CHOICE_TILE_WIDTH, CHOICE_TILE_HEIGHT),
    );
    let border = named_atlas_texture(
        format!("{frame_name}Border"),
        "ui-frame-neutral-portrait",
        (3.0, 3.0, CHOICE_TILE_WIDTH - 6.0, CHOICE_TILE_HEIGHT - 6.0),
    );
    let title_width = CHOICE_TILE_WIDTH - 44.0;
    let title_left = 22.0;
    let title_top = 97.0;
    let selected_art = if selected {
        named_atlas_texture(
            format!("{frame_name}Selected"),
            "ui-frame-genericplayerchoice-cardframe-gold-glow",
            (
                -4.0,
                -4.0,
                CHOICE_TILE_WIDTH + 8.0,
                CHOICE_TILE_HEIGHT + 8.0,
            ),
        )
    } else {
        Element::default()
    };
    let icon = texture(
        format!("{frame_name}Icon"),
        choice.icon_file_data_id,
        (16.0, 16.0, 48.0, 48.0),
        WHITE,
    );
    let description = rsx! {
        fontstring {
            name: {DynName(format!("{frame_name}Description"))},
            width: 140.0,
            height: 60.0,
            text: {choice.description.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 12.0,
            font_color: "0,0,0,1",
            justify_h: "LEFT",
            justify_v: "MIDDLE",
            word_wrap: true,
            pos_type: "absolute",
            left: 72.0,
            top: 12.0,
        }
    };
    let gradient = named_atlas_texture(
        format!("{frame_name}TextBackground"),
        "ui-frame-neutral-subtitle",
        (1.0, 73.0, CHOICE_TILE_WIDTH - 2.0, 49.0),
    );
    let title = rsx! {
        fontstring {
            name: {DynName(format!("{frame_name}Name"))},
            width: {title_width},
            height: 20.0,
            text: {choice.name.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 14.0,
            font_color: "1,1,1,1",
            justify_h: "LEFT",
            pos_type: "absolute",
            left: {title_left},
            top: {title_top},
        }
    };
    rsx! {
        button {
            name: {DynName(frame_name)},
            width: CHOICE_TILE_WIDTH,
            height: CHOICE_TILE_HEIGHT,
            pos_type: "absolute",
            left,
            top,
            onclick: {select.as_str()},
            tooltip_title: {choice.name.as_str()},
            tooltip_text: {choice.description.as_str()},
            strata: FrameStrata::High,
            {tile}
            {border}
            {icon}
            {selected_art}
            {gradient}
            {title}
            {description}
        }
    }
}

/// Retail StaticPopupTemplate geometry: a centered game dialog, wrapped text, ACCEPT/CANCEL.
fn reset_confirmation(view: &ResetConfirmView) -> Element {
    let width = 420.0;
    let height = 235.0;
    let background = named_atlas_texture(
        "SurvivalResetDialogBackground".into(),
        "ui-dialogbox-background-dark",
        (7.0, 7.0, width - 14.0, height - 14.0),
    );
    let border = named_atlas_texture(
        "SurvivalResetDialogBorder".into(),
        "ui-diamonddialogbox-border",
        (0.0, 0.0, width, height),
    );
    let title_width = width - 56.0;
    let text_width = width - 64.0;
    let title = rsx! {
        fontstring {
            name: "SurvivalResetDialogTitle",
            width: {title_width},
            height: 30.0,
            text: {view.title.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 20.0,
            font_color: "1,0.82,0,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: 28.0,
            top: 23.0,
        }
    };
    let text = rsx! {
        fontstring {
            name: "SurvivalResetDialogText",
            width: {text_width},
            height: 115.0,
            text: {view.text.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 14.0,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            word_wrap: true,
            pos_type: "absolute",
            left: 32.0,
            top: 63.0,
        }
    };
    let accept = panel_button(
        "SurvivalResetAccept".into(),
        "Accept",
        RESET_CONFIRM,
        true,
        (55.0, 183.0, 128.0, 24.0),
    );
    let cancel = panel_button(
        "SurvivalResetCancel".into(),
        "Cancel",
        RESET_CANCEL,
        true,
        (237.0, 183.0, 128.0, 24.0),
    );
    let children = [border, background, title, text, accept, cancel]
        .into_iter()
        .flatten()
        .collect::<Element>();
    rsx! {
        r#frame {
            name: {DynName(RESET_CONFIRM_FRAME.into())},
            width,
            height,
            pos_type: "absolute",
            left: "50%",
            top: "50%",
            translate_x: "-50%",
            translate_y: "-50%",
            strata: FrameStrata::Dialog,
            mouse_enabled: true,
            {children}
        }
    }
}

/// Retail InvasionAlertSystem's ScenarioLegionInvasionAlertFrameTemplate (311×78,
/// bottom +128, 0.2 s in, held 4.05 s, 1.5 s out).
fn chapter_toast(view: &StoryChapterToastView) -> Element {
    let width = 311.0;
    let height = 78.0;
    let background = named_atlas_texture(
        "StoryChapterToastBackground".into(),
        "legioninvasion-toast-frame",
        (0.0, 0.0, width, height),
    );
    let icon = texture(
        "StoryChapterToastIcon".into(),
        view.icon_file_data_id,
        (15.0, 15.0, 48.0, 48.0),
        WHITE,
    );
    let subtitle = rsx! {
        fontstring {
            name: "StoryChapterToastStory",
            width: 200.0,
            height: 12.0,
            text: {view.story.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 11.0,
            font_color: "0.973,0.937,0.58,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: 84.0,
            top: 22.0,
        }
    };
    let title_text = format!("{} · {}", view.chapter, view.place);
    let title = rsx! {
        fontstring {
            name: "StoryChapterToastTitle",
            width: 200.0,
            height: 16.0,
            text: {title_text.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 13.0,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: 84.0,
            // Retail ZoneName is centered 46 px below the top.
            top: 38.0,
        }
    };
    // The added reward line fits between ZoneName and the atlas's lower vine trim.
    let rewards_width = 206.0;
    let (reward_text_width, _) =
        ui_toolkit::text_measure::measure_text(&view.reward_line, GameFont::FrizQuadrata, 10.0)
            .expect("chapter toast font is loaded");
    let reward_font_size = if reward_text_width > rewards_width {
        10.0 * rewards_width / reward_text_width
    } else {
        10.0
    };
    let rewards = rsx! {
        fontstring {
            name: "StoryChapterToastRewards",
            width: rewards_width,
            height: 10.0,
            text: {view.reward_line.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: reward_font_size,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: 82.0,
            top: 54.0,
        }
    };
    rsx! {
        r#frame {
            name: {DynName(STORY_TOAST_FRAME.into())}
            width,
            height,
            pos_type: "absolute",
            left: "50%",
            translate_x: "-50%",
            top: "100%",
            margin_top: {-206.0},
            strata: FrameStrata::Dialog,
            alpha: {view.alpha},
            {background}
            {icon}
            {subtitle}
            {title}
            {rewards}
        }
    }
}

fn close_button(name: &str, (left, top): (f32, f32), action: &str) -> Element {
    let texture = named_atlas_texture(
        format!("{name}Art"),
        "redbutton-exit",
        (0.0, 0.0, 32.0, 32.0),
    );
    rsx! {
        button {
            name: {DynName(name.into())},
            width: 32.0,
            height: 32.0,
            pos_type: "absolute",
            left,
            top,
            onclick: action,
            tooltip_title: "Close",
            strata: FrameStrata::High,
            {texture}
        }
    }
}
