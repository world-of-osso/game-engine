//! Survival story's native frames (game-server `docs/specs/survival-mode.md` section 22):
//! the Retail ContributionCollectionFrame (`Blizzard_Contribution.xml`), PlayerChoiceFrame
//! (`Blizzard_PlayerChoice.xml`) and StaticPopup (`Blizzard_StaticPopup_Game/GameDialog.xml`)
//! shapes. Their story and prestige lines come from the approved strings table; buttons use
//! Retail frame labels and send only IDs to the server.

use game_engine_ui_model::bank_art::{WHITE, texture};
use game_engine_ui_model::quest_art::{DynName, named_atlas_texture, panel_button};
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
use ui_toolkit::widgets::font_string::GameFont;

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
const CONTRIBUTION_CARD_GAP: f32 = 8.0;
const CHOICE_WIDTH: f32 = 600.0;
const CHOICE_HEIGHT: f32 = 544.0;
const CHOICE_TILE_WIDTH: f32 = 232.0;
const CHOICE_TILE_HEIGHT: f32 = 123.0;
const CHOICES_PER_PAGE: usize = 6;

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
    let card_count = view.cards.len();
    let content_width = card_count as f32 * CONTRIBUTION_CARD_WIDTH
        + card_count.saturating_sub(1) as f32 * CONTRIBUTION_CARD_GAP;
    let left = (CONTRIBUTION_WIDTH - content_width) / 2.0;
    let cards: Element = view
        .cards
        .iter()
        .enumerate()
        .map(|(index, card)| {
            contribution_card(
                card,
                left + index as f32 * (CONTRIBUTION_CARD_WIDTH + CONTRIBUTION_CARD_GAP),
                index,
            )
        })
        .flatten()
        .collect();
    let background = named_atlas_texture(
        "ContributionCollectionBackground".into(),
        "Legionfall_Background",
        (0.0, 0.0, CONTRIBUTION_WIDTH, CONTRIBUTION_HEIGHT),
    );
    let close = close_button(
        "ContributionCollectionClose",
        (CONTRIBUTION_WIDTH - 52.0, 10.0),
        CLOSE_ACTION,
    );
    let title = rsx! {
        fontstring {
            name: "ContributionCollectionTitle",
            width: 650.0,
            height: 28.0,
            text: {view.name.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 22.0,
            font_color: "0.12,0.08,0.04,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: "50%",
            translate_x: "-50%",
            top: 17.0,
        }
    };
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
            strata: FrameStrata::Dialog,
            {background}
            {title}
            {cards}
            {close}
        }
    }
}

/// Retail ContributionTemplate geometry: header 251×39, state 256×150, description
/// 103 px high, status bar 224×15 and ContributeButton 169×24.
fn contribution_card(card: &ContributionCardView, left: f32, index: usize) -> Element {
    let prefix = format!("Contribution{index}");
    let header = named_atlas_texture(
        format!("{prefix}Header"),
        card.state_banner_atlas,
        (left + 2.5, 0.0, 251.0, 39.0),
    );
    let header_text = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}HeaderText"))},
            width: 203.0,
            height: 28.0,
            text: {card.card.name.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 16.0,
            font_color: "0,0,0,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: {left + 26.5},
            top: 4.0,
        }
    };
    let state_border = named_atlas_texture(
        format!("{prefix}StateBorder"),
        card.state_border_atlas,
        (left + 25.5, 45.0, 205.0, 97.0),
    );
    let state_icon = named_atlas_texture(
        format!("{prefix}StateIcon"),
        card.state_icon_atlas,
        (left + 29.0, 48.0, 198.0, 90.0),
    );
    let state_text_background = named_atlas_texture(
        format!("{prefix}StateTextBackground"),
        "Legionfall_BuildingInfoBackground",
        (left + 24.5, 132.0, 207.0, 30.0),
    );
    let state_name = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}StateName"))},
            width: 224.0,
            height: 20.0,
            text: {card.state_text},
            font: GameFont::FrizQuadrata,
            font_size: 13.0,
            font_color: "0.12,0.08,0.04,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: {left + 16.0},
            top: 150.0,
        }
    };
    let description = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}Description"))},
            width: 204.0,
            height: 103.0,
            text: {card.card.description.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 12.0,
            font_color: "0.10,0.08,0.05,1",
            justify_h: "LEFT",
            justify_v: "TOP",
            word_wrap: true,
            pos_type: "absolute",
            left: {left + 26.0},
            top: 192.0,
        }
    };
    let item_icon = texture(
        format!("{prefix}RequiredItemIcon"),
        card.item_icon_fdid,
        (left + 28.0, 305.0, 36.0, 36.0),
        WHITE,
    );
    let required = format!("{} × {}", card.card.item_count, card.item_name);
    let item_line = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}RequiredItem"))},
            width: 172.0,
            height: 38.0,
            text: {required.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 12.0,
            font_color: "0.10,0.08,0.05,1",
            justify_h: "LEFT",
            justify_v: "MIDDLE",
            word_wrap: true,
            pos_type: "absolute",
            left: {left + 72.0},
            top: 304.0,
        }
    };
    let bar_background = named_atlas_texture(
        format!("{prefix}StatusBackground"),
        "Legionfall_BarBackground",
        (left + 16.0, 365.0, 224.0, 15.0),
    );
    let percent = card.card.state_amount.clamp(0.0, 1.0);
    let fill = named_atlas_texture(
        format!("{prefix}StatusFill"),
        card.state_bar_atlas,
        (left + 16.0, 365.0, 224.0 * percent, 15.0),
    );
    let bar_frame = named_atlas_texture(
        format!("{prefix}StatusFrame"),
        "Legionfall_BarFrame",
        (left + 8.0, 357.0, 240.0, 31.0),
    );
    let spark = if card.card.state == shared::protocol::SurvivalContributionState::Building
        && percent > 0.0
        && percent < 1.0
    {
        named_atlas_texture(
            format!("{prefix}StatusSpark"),
            "Legionfall_BarSpark",
            (left + 16.0 + 224.0 * percent - 4.0, 356.0, 8.0, 32.0),
        )
    } else {
        Element::default()
    };
    let status = format!("{}/{}", card.card.current, card.card.required);
    let status_text = rsx! {
        fontstring {
            name: {DynName(format!("{prefix}StatusText"))},
            width: 224.0,
            height: 15.0,
            text: {status.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 11.0,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            justify_v: "MIDDLE",
            pos_type: "absolute",
            left: {left + 16.0},
            top: 365.0,
        }
    };
    let count = format!("{} × {}", card.card.item_count, card.item_name);
    let action = format!("{CONTRIBUTE_PREFIX}{}", card.card.contribution_id);
    let contribute = panel_button(
        format!("{prefix}Contribute"),
        &count,
        &action,
        card.card.can_contribute,
        (left + 43.5, 402.0, 169.0, 24.0),
    );
    [
        header,
        header_text,
        state_border,
        state_icon,
        state_text_background,
        state_name,
        description,
        item_icon,
        item_line,
        bar_background,
        fill,
        bar_frame,
        spark,
        status_text,
        contribute,
    ]
    .into_iter()
    .flatten()
    .collect()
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
        .map(|(slot, choice)| {
            let row = slot / 2;
            let col = slot % 2;
            let left = x0 + col as f32 * (CHOICE_TILE_WIDTH + 18.0);
            let top = 112.0 + row as f32 * (CHOICE_TILE_HEIGHT + 8.0);
            legacy_choice_tile(
                choice,
                view.selected.as_deref() == Some(&choice.key),
                left,
                top,
            )
        })
        .flatten()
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
            top: -17.0,
        }
    };
    let close = close_button(
        "PlayerChoiceClose",
        (CHOICE_WIDTH - 46.0, 7.0),
        RESET_CANCEL,
    );
    let prev_enabled = view.page > 0;
    let next_enabled = (view.page + 1) * CHOICES_PER_PAGE < view.offer.choices.len();
    let prev = panel_button(
        "PlayerChoicePrevious".into(),
        "‹",
        PAGE_PREVIOUS,
        prev_enabled,
        (192.0, CHOICE_HEIGHT - 49.0, 80.0, 24.0),
    );
    let next = panel_button(
        "PlayerChoiceNext".into(),
        "›",
        PAGE_NEXT,
        next_enabled,
        (328.0, CHOICE_HEIGHT - 49.0, 80.0, 24.0),
    );
    let children = [frame_art, title, choices, prev, next, close]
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
            strata: FrameStrata::Dialog,
            {children}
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
    let title_middle = atlas_tile(
        "PlayerChoiceTitleMiddle",
        AtlasArt {
            fdid: 2_142_239,
            atlas: (1024.0, 1024.0),
            rect: (0.0, 128.0, 1.0, 86.0),
        },
        (252.0, -33.0, 96.0, 85.0),
        true,
        false,
    );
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
        (left, top, CHOICE_TILE_WIDTH, CHOICE_TILE_HEIGHT),
    );
    let border = named_atlas_texture(
        format!("{frame_name}Border"),
        "ui-frame-neutral-portrait",
        (
            left + 3.0,
            top + 3.0,
            CHOICE_TILE_WIDTH - 6.0,
            CHOICE_TILE_HEIGHT - 6.0,
        ),
    );
    let title_width = CHOICE_TILE_WIDTH - 44.0;
    let title_left = left + 22.0;
    let title_top = top + 97.0;
    let selected_art = if selected {
        named_atlas_texture(
            format!("{frame_name}Selected"),
            "ui-frame-genericplayerchoice-cardframe-gold-glow",
            (
                left - 4.0,
                top - 4.0,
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
        (left + 92.0, top + 16.0, 48.0, 48.0),
        WHITE,
    );
    let gradient = named_atlas_texture(
        format!("{frame_name}TextBackground"),
        "ui-frame-neutral-subtitle",
        (left + 1.0, top + 73.0, CHOICE_TILE_WIDTH - 2.0, 49.0),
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
            strata: FrameStrata::Dialog,
            {tile}
            {border}
            {icon}
            {selected_art}
            {gradient}
            {title}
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
            strata: FrameStrata::Tooltip,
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
            top: 21.0,
        }
    };
    let title_text = format!("{} · {}", view.chapter, view.place);
    let title = rsx! {
        fontstring {
            name: "StoryChapterToastTitle",
            width: 200.0,
            height: 24.0,
            text: {title_text.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 13.0,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: 84.0,
            top: 42.0,
        }
    };
    let rewards = rsx! {
        fontstring {
            name: "StoryChapterToastRewards",
            width: 206.0,
            height: 12.0,
            text: {view.reward_line.as_str()},
            font: GameFont::FrizQuadrata,
            font_size: 10.0,
            font_color: "1,1,1,1",
            justify_h: "CENTER",
            pos_type: "absolute",
            left: 82.0,
            top: 61.0,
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
            strata: FrameStrata::Dialog,
            {texture}
        }
    }
}
