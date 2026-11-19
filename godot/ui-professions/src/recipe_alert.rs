//! Retail `NewRecipeLearnedAlertSystem`: two displayed alerts and six more queued.

use std::collections::VecDeque;

use game_engine_ui_model::global_strings::require;
use game_engine_ui_model::icon_mask::{IconMask, masked};
use game_engine_ui_model::inworld_unit_frames_component::inworld_unit_frames_art::AtlasArt;
use game_engine_ui_model::quest_art::{DynName, atlas_texture, atlas_texture_blend};
use game_engine_ui_model::ui::strata::FrameStrata;
use shared::protocol::RecipeLearned;
use ui_toolkit::widgets::texture::BlendMode;
use ui_toolkit::{rsx, screen::SharedContext, widget_def::Element};

/// `INV_Misc_Wrench_01`, the existing Survival Crafting profession portrait.
pub const SURVIVAL_CRAFTING_ICON: u32 = 134_520;
const BG: AtlasArt = art(1_337_565, (512.0, 128.0), (1.0, 313.0, 1.0, 90.0));
const GLOW: AtlasArt = art(235_399, (512.0, 256.0), (0.0, 400.0, 0.0, 171.0));
const SHINE: AtlasArt = art(235_399, (512.0, 256.0), (400.0, 467.0, 0.0, 72.0));
const STARS: [AtlasArt; 3] = [
    art(1_342_533, (32.0, 32.0), (0.0, 21.0, 0.0, 21.0)),
    art(1_342_537, (64.0, 32.0), (0.0, 42.0, 0.0, 21.0)),
    art(1_342_538, (64.0, 32.0), (0.0, 64.0, 0.0, 21.0)),
];

pub const ART: &[u32] = &[
    BG.fdid,
    GLOW.fdid,
    STARS[0].fdid,
    STARS[1].fdid,
    STARS[2].fdid,
];
const WIDTH: f32 = 312.0;
const HEIGHT: f32 = 89.0;
const BOTTOM: f32 = 128.0;
const TITLE_CENTER_X: f32 = WIDTH / 2.0 + 31.0;
const NAME_LEFT: f32 = 98.0;
const NAME_TOP: f32 = 34.0;
const NAME_WIDTH: f32 = WIDTH - NAME_LEFT - 32.0;
const NAME_HEIGHT: f32 = HEIGHT - NAME_TOP - 17.0;
const INTRO: f32 = 0.2;
const HOLD: f32 = 4.0; // AlertFrame_PlayOutroAnimation overrides XML's 4.05.
const OUTRO: f32 = 1.5;
const POST_HOVER_HOLD: f32 = 1.0;
const SHINE_TIME: f32 = 0.65;
const SHINE_TRAVEL: f32 = 240.0;
const VISIBLE_LIMIT: usize = 2;
const QUEUE_LIMIT: usize = 6;

const fn art(fdid: u32, atlas: (f32, f32), rect: (f32, f32, f32, f32)) -> AtlasArt {
    AtlasArt { fdid, atlas, rect }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeTarget {
    Profession(u32),
    Survival(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecipeToast {
    pub target: RecipeTarget,
    pub name: String,
    pub icon_fdid: u32,
    rank: Option<u8>,
}

impl From<RecipeLearned> for RecipeToast {
    fn from(notice: RecipeLearned) -> Self {
        match notice {
            RecipeLearned::Profession {
                spell_id,
                name,
                skill_icon_fdid,
                rank,
            } => Self {
                target: RecipeTarget::Profession(spell_id),
                name,
                icon_fdid: skill_icon_fdid,
                rank,
            },
            RecipeLearned::Survival {
                recipe_id, name, ..
            } => Self {
                target: RecipeTarget::Survival(recipe_id),
                name,
                icon_fdid: SURVIVAL_CRAFTING_ICON,
                rank: None,
            },
        }
    }
}

impl RecipeToast {
    pub fn chat_line(&self) -> String {
        require("ERR_LEARN_RECIPE_S").replacen("%s", &self.name, 1)
    }

    pub fn title(&self) -> &'static str {
        let upgraded = self.rank.is_some_and(|rank| rank > 1);
        require(if upgraded {
            "UPGRADED_RECIPE_LEARNED_TITLE"
        } else {
            "NEW_RECIPE_LEARNED_TITLE"
        })
    }
}

#[derive(Default)]
pub struct RecipeAlerts {
    active: Vec<PlayingToast>,
    pending: VecDeque<RecipeToast>,
}

impl RecipeAlerts {
    pub fn enqueue(&mut self, toast: RecipeToast) {
        // Fill any still-unused display slots as well as the queue before the next tick.
        let capacity = VISIBLE_LIMIT + QUEUE_LIMIT - self.active.len();
        if self.pending.len() < capacity {
            self.pending.push_back(toast);
        }
    }

    pub fn advance(&mut self, seconds: f32, hover: Option<usize>) -> usize {
        for (index, toast) in self.active.iter_mut().enumerate() {
            toast.advance(seconds, hover == Some(index));
        }
        self.active.retain(|toast| toast.remaining > 0.0);
        let mut shown = 0;
        while self.active.len() < VISIBLE_LIMIT {
            let Some(toast) = self.pending.pop_front() else {
                break;
            };
            self.active.push(PlayingToast {
                toast,
                age: 0.0,
                remaining: HOLD + OUTRO,
                hovered: false,
            });
            shown += 1;
        }
        shown
    }

    pub fn playing(&self) -> &[PlayingToast] {
        &self.active
    }

    pub fn dismiss(&mut self, index: usize) {
        if index < self.active.len() {
            self.active.remove(index);
        }
    }
}

pub struct PlayingToast {
    pub toast: RecipeToast,
    age: f32,
    remaining: f32,
    hovered: bool,
}

impl PlayingToast {
    fn advance(&mut self, seconds: f32, hover: bool) {
        self.age += seconds;
        if self.hovered && !hover {
            self.remaining = POST_HOVER_HOLD + OUTRO;
        } else if !hover {
            self.remaining -= seconds;
        }
        self.hovered = hover;
    }

    pub fn animation(&self) -> ToastAnimation {
        let intro_alpha = (self.age / INTRO).min(1.0);
        let outro_alpha = if self.hovered {
            1.0
        } else {
            (self.remaining / OUTRO).min(1.0)
        };
        ToastAnimation {
            alpha: intro_alpha * outro_alpha,
            glow_alpha: flash_alpha(self.age, 0.5),
            shine_alpha: flash_alpha(
                self.age.min(INTRO) + (self.age - INTRO - 0.25).max(0.0),
                0.45,
            ),
            shine_left: SHINE_TRAVEL * ((self.age - INTRO) / SHINE_TIME).clamp(0.0, 1.0),
        }
    }
}

fn flash_alpha(age: f32, fade: f32) -> f32 {
    if age < INTRO {
        age / INTRO
    } else {
        (1.0 - (age - INTRO) / fade).max(0.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToastAnimation {
    pub alpha: f32,
    pub glow_alpha: f32,
    pub shine_alpha: f32,
    pub shine_left: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecipeAlertView(pub Vec<RecipeToast>);

pub fn frame_name(index: usize) -> String {
    format!("NewRecipeLearnedAlertFrame{}", index + 1)
}

pub fn recipe_alert_screen(ctx: &SharedContext) -> Element {
    ctx.get::<RecipeAlertView>()
        .expect("recipe alert view")
        .0
        .iter()
        .enumerate()
        .flat_map(|(index, toast)| build_toast(toast, index))
        .collect()
}

/// Mainline `AlertFrameSystems.xml` `NewRecipeLearnedAlertFrameTemplate`.
fn build_toast(toast: &RecipeToast, index: usize) -> Element {
    let prefix = frame_name(index);
    let action = index.to_string();
    let bottom = BOTTOM + index as f32 * HEIGHT;
    let icon = toast_icon(&prefix, toast.icon_fdid);
    let background = atlas_texture(
        format!("{prefix}Background"),
        &BG,
        (0.0, 0.0, WIDTH, HEIGHT),
    );
    let glow = atlas_texture_blend(
        format!("{prefix}Glow"),
        &GLOW,
        (-44.0, -41.0, 400.0, 171.0),
        BlendMode::Additive,
    );
    let shine = atlas_texture_blend(
        format!("{prefix}Shine"),
        &SHINE,
        (0.0, 4.0, 67.0, 82.0),
        BlendMode::Additive,
    );
    let title_name = DynName(format!("{prefix}Title"));
    let label = recipe_label(toast, &prefix);
    rsx! {
        r#frame { name: {DynName(prefix)}, width: WIDTH, height: HEIGHT,
            pos_type: "absolute", left: "50%", translate_x: "-50%", bottom,
            strata: FrameStrata::Dialog, mouse_enabled: true, onclick: {action.as_str()},
            {icon} {background} {label}
            fontstring { name: {title_name}, font_object: "GameFontHighlight", text: {toast.title()},
                width: NAME_WIDTH, height: 12.0, pos_type: "absolute",
                left: TITLE_CENTER_X, translate_x: "-50%", top: 15.0,
                justify_h: "CENTER",
            }
            {glow} {shine}
        }
    }
}

fn toast_icon(prefix: &str, fdid: u32) -> Element {
    masked(
        rsx! {
            texture { name: {DynName(format!("{prefix}Icon"))}, width: 64.0, height: 64.0,
                pos_type: "absolute", left: 18.0, top: 12.5, texture_fdid: fdid,
            }
        },
        IconMask::Circle,
    )
}

fn recipe_label(toast: &RecipeToast, prefix: &str) -> Element {
    let stars = toast.rank.and_then(rank_stars);
    let star_width = stars.map_or(0.0, |(_, width)| width);
    let (left, name_w) = if stars.is_some() {
        let font = ui_toolkit::widgets::font_string::GameFont::FrizQuadrata;
        let measured = ui_toolkit::text_measure::measure_text(&toast.name, font, 12.0)
            .expect("recipe toast font is loaded")
            .0;
        let name_width = (measured + 4.0).min(NAME_WIDTH - star_width);
        let left = NAME_LEFT + (NAME_WIDTH - name_width - star_width) / 2.0;
        (left, name_width)
    } else {
        (NAME_LEFT, NAME_WIDTH)
    };
    let mut label = rsx! {
        fontstring { name: {DynName(format!("{prefix}Name"))}, font_object: "GameFontNormal",
            text: {toast.name.as_str()}, width: name_w, height: NAME_HEIGHT,
            pos_type: "absolute", left, top: NAME_TOP,
            justify_h: "CENTER", justify_v: "MIDDLE",
        }
    };
    if let Some((stars, star_width)) = stars {
        let left = left + name_w;
        let top = NAME_TOP + (NAME_HEIGHT - 12.0) / 2.0;
        label.extend(atlas_texture(
            format!("{prefix}Rank"),
            stars,
            (left, top, star_width, 12.0),
        ));
    }
    label
}

fn rank_stars(rank: u8) -> Option<(&'static AtlasArt, f32)> {
    let index = usize::from(rank.checked_sub(1)?);
    Some((STARS.get(index)?, 12.0 * f32::from(rank)))
}
