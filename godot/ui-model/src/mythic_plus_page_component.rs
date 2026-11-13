//! Retail `ChallengesFrame` content inside the Group Finder window.
use crate::bank_art::{WHITE, label, texture};
use crate::follower_dungeons::View;
use crate::quest_art::{DynName, NORMAL_FONT_COLOR, named_atlas_texture};
use crate::ui::screens::auction_house_frame_component::inset_border;
use shared::protocol::{KeystoneInfo, MythicPlusPageSnapshot, MythicPlusSeasonDungeon};
use ui_toolkit::{rsx, widget_def::Element};

const FRAME_WIDTH: f32 = 563.0;
const FRAME_HEIGHT: f32 = 428.0;
const CONTENT_LEFT: f32 = 6.0;
const CONTENT_TOP: f32 = 12.0;
const CONTENT_WIDTH: f32 = 550.0;
const WEEKLY_LABEL_TOP: f32 = CONTENT_TOP + 25.0;
const WEEKLY_LABEL_HEIGHT: f32 = 20.0;
const AFFIX_TOP: f32 = WEEKLY_LABEL_TOP + WEEKLY_LABEL_HEIGHT + 10.0;
const AFFIX_SIZE: f32 = 52.0;
const AFFIX_GAP: f32 = 10.0;
const DUNGEON_GAP: f32 = 2.0;
const KEYSTONE_ICON: u32 = 4_352_494;

pub(crate) fn challenges_frame(view: &View) -> Element {
    let children = challenges_content(view);
    rsx! {
        r#frame {
            name: "ChallengesFrame",
            width: FRAME_WIDTH,
            height: FRAME_HEIGHT,
            pos_type: "absolute",
            left: 0.0,
            top: 0.0,
            mouse_enabled: true,
            {children}
        }
    }
}

fn challenges_content(view: &View) -> Element {
    let mut children = challenges_inset();
    children.extend(rune_background());
    children.extend(weekly_info());
    children.extend(weekly_label());
    children.extend(snapshot_content(view));
    children
}

fn challenges_inset() -> Element {
    rsx! {
        r#frame {
            name: "ChallengesFrameInset",
            width: 555.0,
            height: 404.0,
            left: 4.0,
            top: 20.0,
            pos_type: "absolute",
            {inset_border("ChallengesFrameInsetBorder", (0.0, 0.0, 555.0, 404.0))}
        }
    }
}

fn weekly_info() -> Element {
    rsx! {
        r#frame {
            name: "ChallengesFrameWeeklyInfo",
            width: CONTENT_WIDTH,
            height: 392.0,
            left: CONTENT_LEFT,
            top: CONTENT_TOP,
            pos_type: "absolute",
        }
    }
}

fn weekly_label() -> Element {
    label(
        "ChallengesThisWeekLabel".into(),
        "THIS WEEK",
        (
            CONTENT_LEFT,
            WEEKLY_LABEL_TOP,
            CONTENT_WIDTH,
            WEEKLY_LABEL_HEIGHT,
        ),
        (20.0, WHITE, "CENTER"),
    )
}

fn snapshot_content(view: &View) -> Element {
    let Some(snapshot) = &view.mythic_plus else {
        return Vec::new();
    };
    if let Some(error) = &snapshot.error {
        return label(
            "ChallengesPageError".into(),
            error,
            (CONTENT_LEFT + 16.0, 180.0, CONTENT_WIDTH - 32.0, 42.0),
            (14.0, "1.0,0.2,0.2,1.0", "CENTER"),
        );
    }
    let mut children = affix_icons(snapshot);
    children.extend(current_keystone(view, snapshot));
    children.extend(overall_score(snapshot));
    children.extend(dungeon_icons(snapshot));
    children
}

fn rune_background() -> Element {
    let mut textures = rune_base();
    textures.extend(large_runes());
    textures.extend(small_runes());
    textures
}

fn rune_base() -> Element {
    rsx! {
        texture {
            name: "ChallengesRuneBG",
            texture_atlas: "ChallengeMode-RuneBG",
            width: 360.0,
            height: 360.0,
            left: 1.0,
            top: -22.0,
            alpha: "0.6",
            draw_layer: "BACKGROUND",
            pos_type: "absolute",
        }
    }
}

fn large_runes() -> Element {
    rsx! {
        texture {
            name: "ChallengesRunesLarge",
            texture_atlas: "ChallengeMode-Runes-Large",
            width: 196.0,
            height: 196.0,
            left: 83.0,
            top: 60.0,
            alpha: "0.08",
            draw_layer: "BACKGROUND",
            pos_type: "absolute",
        }
    }
}

fn small_runes() -> Element {
    rsx! {
        texture {
            name: "ChallengesRunesSmall",
            texture_atlas: "ChallengeMode-Runes-Small",
            width: 125.0,
            height: 125.0,
            left: 117.5,
            top: 95.5,
            alpha: "0.08",
            draw_layer: "BACKGROUND",
            pos_type: "absolute",
        }
    }
}

fn affix_icons(snapshot: &MythicPlusPageSnapshot) -> Element {
    let count = snapshot.weekly_affixes.len();
    let total_width = count as f32 * AFFIX_SIZE + count.saturating_sub(1) as f32 * AFFIX_GAP;
    let first_left = CONTENT_LEFT + (CONTENT_WIDTH - total_width) * 0.5;
    snapshot
        .weekly_affixes
        .iter()
        .enumerate()
        .flat_map(|(index, affix)| {
            let left = first_left + index as f32 * (AFFIX_SIZE + AFFIX_GAP);
            affix_icon(affix, index, left)
        })
        .collect()
}

fn affix_icon(affix: &shared::protocol::MythicPlusAffix, index: usize, left: f32) -> Element {
    let name = format!("ChallengesAffix{}", index + 1);
    let mut art = texture(
        format!("{name}Portrait"),
        affix.icon_file_data_id,
        (1.0, 1.0, 50.0, 50.0),
        WHITE,
    );
    art.extend(named_atlas_texture(
        format!("{name}Border"),
        "ChallengeMode-AffixRing-Lg",
        (0.0, 0.0, AFFIX_SIZE, AFFIX_SIZE),
    ));
    rsx! {
        button {
            name: {DynName(name)},
            width: AFFIX_SIZE,
            height: AFFIX_SIZE,
            left,
            top: AFFIX_TOP,
            pos_type: "absolute",
            button_default_skin: false,
            tooltip_title: {affix.name.as_str()},
            tooltip_anchor: "ANCHOR_RIGHT",
            {art}
        }
    }
}

fn current_keystone(view: &View, snapshot: &MythicPlusPageSnapshot) -> Element {
    let Some(key) = view.challenge.keys.first() else {
        return label(
            "ChallengesCurrentKeystone".into(),
            "No Keystone",
            (CONTENT_LEFT, 164.0, CONTENT_WIDTH, 42.0),
            (18.0, NORMAL_FONT_COLOR, "CENTER"),
        );
    };
    let dungeon_name = dungeon_name(snapshot, key);
    let mut children = texture(
        "ChallengesCurrentKeystoneIcon".into(),
        KEYSTONE_ICON,
        ((FRAME_WIDTH - 48.0) * 0.5, 145.0, 48.0, 48.0),
        WHITE,
    );
    children.extend(label(
        "ChallengesCurrentKeystoneLevel".into(),
        &format!("Current Keystone +{}", key.level),
        (CONTENT_LEFT, 196.0, CONTENT_WIDTH, 26.0),
        (18.0, NORMAL_FONT_COLOR, "CENTER"),
    ));
    children.extend(label(
        "ChallengesCurrentKeystoneDungeon".into(),
        dungeon_name,
        (CONTENT_LEFT, 222.0, CONTENT_WIDTH, 24.0),
        (16.0, WHITE, "CENTER"),
    ));
    children
}

fn dungeon_name<'a>(snapshot: &'a MythicPlusPageSnapshot, key: &KeystoneInfo) -> &'a str {
    snapshot
        .dungeons
        .iter()
        .find(|dungeon| dungeon.challenge_id == key.challenge_id)
        .map_or("Unknown Dungeon", |dungeon| dungeon.name.as_str())
}

fn overall_score(snapshot: &MythicPlusPageSnapshot) -> Element {
    let Some(score) = snapshot.overall_score else {
        return Vec::new();
    };
    let mut children = label(
        "ChallengesDungeonScoreTitle".into(),
        "DUNGEON SCORE",
        (181.5, 270.0, 200.0, 22.0),
        (14.0, WHITE, "CENTER"),
    );
    children.extend(label(
        "ChallengesDungeonScore".into(),
        &score.to_string(),
        (181.5, 292.0, 200.0, 38.0),
        (30.0, NORMAL_FONT_COLOR, "CENTER"),
    ));
    children
}

fn dungeon_icons(snapshot: &MythicPlusPageSnapshot) -> Element {
    let count = snapshot.dungeons.len();
    if count == 0 {
        return Vec::new();
    }
    let icon_size = (CONTENT_WIDTH - DUNGEON_GAP * count as f32) / count as f32;
    let first_left = (FRAME_WIDTH - CONTENT_WIDTH) * 0.5;
    let top = FRAME_HEIGHT - 5.0 - icon_size;
    let mut children = label(
        "ChallengesSeasonBest".into(),
        "SEASON BEST",
        (first_left + 5.0, top - 15.0, CONTENT_WIDTH, 16.0),
        (14.0, WHITE, "LEFT"),
    );
    for (index, dungeon) in snapshot.dungeons.iter().enumerate() {
        children.extend(dungeon_icon(
            dungeon,
            index,
            first_left + index as f32 * (icon_size + DUNGEON_GAP),
            top,
            icon_size,
        ));
    }
    children
}

fn dungeon_icon(
    dungeon: &MythicPlusSeasonDungeon,
    index: usize,
    left: f32,
    top: f32,
    size: f32,
) -> Element {
    let name = format!("ChallengesDungeonIcon{}", index + 1);
    let art = dungeon_icon_art(dungeon, &name, size);
    let tooltip_text = dungeon.best.as_ref().map(|best| best_run_tooltip(best));
    rsx! {
        button {
            name: {DynName(name)},
            width: size,
            height: size,
            left,
            top,
            pos_type: "absolute",
            button_default_skin: false,
            tooltip_title: {dungeon.name.as_str()},
            tooltip_text: {tooltip_text.as_deref().unwrap_or("")},
            tooltip_anchor: "ANCHOR_RIGHT",
            {art}
        }
    }
}

fn dungeon_icon_art(dungeon: &MythicPlusSeasonDungeon, name: &str, size: f32) -> Element {
    let mut art = texture(
        format!("{name}Icon"),
        dungeon.icon_file_data_id,
        (0.0, 0.0, size, size),
        WHITE,
    );
    art.extend(named_atlas_texture(
        format!("{name}Border"),
        "ChallengeMode-DungeonIconFrame",
        (0.0, 0.0, size, size),
    ));
    if let Some(best) = &dungeon.best {
        art.extend(label(
            format!("{name}HighestLevel"),
            &best.level.to_string(),
            (0.0, 4.0, size, 24.0),
            (20.0, WHITE, "CENTER"),
        ));
    }
    art
}

fn best_run_tooltip(best: &shared::protocol::MythicPlusBestRun) -> String {
    let result = if best.elapsed_ms <= best.time_limit_ms {
        String::new()
    } else {
        " (Overtime)".into()
    };
    format!(
        "Best Run: +{} — {}{}",
        best.level,
        run_duration(best.elapsed_ms),
        result
    )
}

fn run_duration(elapsed_ms: u64) -> String {
    let seconds = elapsed_ms / 1000;
    let hours = seconds / 3600;
    let minutes = seconds / 60 % 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{}:{seconds:02}", elapsed_ms / 60_000)
    }
}
