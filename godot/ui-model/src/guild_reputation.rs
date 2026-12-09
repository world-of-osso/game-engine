//! CommunitiesFrame.xml:30–50 and GuildRewards.xml:68–134; GuildRewards.lua:168–249.
use crate::bank_art::{cropped, texture};
use crate::character_frame::break_up_large_numbers;
use crate::csv_records::CsvTable;
use crate::global_strings::require;
use crate::quest_art::DynName;
use shared::protocol_snapshots::ReputationSnapshot;
use shared::reputation::{Standing, standing_for_value, tier_progress};
use std::sync::OnceLock;
use ui_toolkit::text_measure::measure_text;
use ui_toolkit::widgets::font_string::GameFont;
use ui_toolkit::{rsx, widget_def::Element};

pub const BAR: &str = "CommunitiesGuildFactionBar";
const GUILD_FACTION: u32 = 1168; // Faction.csv:414 (Retail 70448).
const BAR_WIDTH: f32 = 184.0;
const FONT_SIZE: f32 = 10.0; // SystemFont_Shadow_Small, Shared/Fonts.xml:39–45.
const GUILD_FRAME: u32 = 410251;
const STATUS_BAR: u32 = 137012;
static DESCRIPTION: OnceLock<Result<String, String>> = OnceLock::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuildReputationView {
    value: Option<i32>,
    hovered: bool,
}

impl GuildReputationView {
    pub fn from_owner(snapshot: Option<&ReputationSnapshot>, hovered: bool) -> Self {
        let value = snapshot.and_then(|snapshot| {
            snapshot
                .entries
                .iter()
                .find(|entry| entry.faction_id == GUILD_FACTION)
                .map(|entry| entry.value)
        });
        Self { value, hovered }
    }
}

pub fn description() -> Result<&'static str, String> {
    DESCRIPTION
        .get_or_init(|| {
            let path = crate::paths::resolve_data_path("db2/active/Faction.csv");
            let table = CsvTable::read(&path)?;
            let id = table.column("ID")?;
            let description = table.column("Description_lang")?;
            table
                .records()
                .find(|row| row[id].parse() == Ok(GUILD_FACTION) && !row[description].is_empty())
                .map(|row| row[description].to_string())
                .ok_or_else(|| {
                    format!(
                        "{} missing faction {GUILD_FACTION} description",
                        path.display()
                    )
                })
        })
        .as_deref()
        .map_err(Clone::clone)
}

struct Progress {
    standing: Standing,
    current: i32,
    maximum: i32,
}

impl Progress {
    fn new(value: i32) -> Self {
        let standing = standing_for_value(value);
        let (current, maximum) = if standing == Standing::Exalted {
            (1, 1)
        } else {
            tier_progress(value)
        };
        Self {
            standing,
            current,
            maximum,
        }
    }

    fn label(&self, hovered: bool) -> String {
        if !hovered {
            let reaction = self.standing as u8 + 1;
            return require(&format!("FACTION_STANDING_LABEL{reaction}")).into();
        }
        require("GUILD_EXPERIENCE_LABEL")
            .replacen("%s", &break_up_large_numbers(self.current.into()), 1)
            .replacen("%s", &break_up_large_numbers(self.maximum.into()), 1)
    }

    fn tooltip(&self) -> String {
        let percent = (self.current * 100 + self.maximum - 1) / self.maximum;
        let current = require("GUILD_EXPERIENCE_CURRENT")
            .replacen("%s", &break_up_large_numbers(self.current.into()), 1)
            .replacen("%s", &break_up_large_numbers(self.maximum.into()), 1)
            .replacen("%s", &percent.to_string(), 1)
            .replace("%%", "%");
        let description = description().expect("required guild reputation faction description");
        format!("{description}\n{current}")
    }
}

pub(crate) fn frame(view: GuildReputationView) -> Element {
    let Some(value) = view.value else {
        return vec![];
    };
    let title = require("GUILD_REPUTATION_COLON");
    let (width, _) = measure_text(title, GameFont::FrizQuadrata, FONT_SIZE)
        .expect("Guild Reputation label requires the installed Friz Quadrata font");
    let progress = Progress::new(value);
    let bar = bar(&progress, view.hovered, width + 4.0);
    // Benefits is 194/63 to bottom inset 30; FactionFrame BOTTOMLEFT is y=-25.
    rsx! { r#frame {name:"CommunitiesGuildFactionFrame", left:194.0, top:401.0,
        width:{width + 4.0 + BAR_WIDTH}, height:20.0, pos_type:"absolute",
        fontstring {name:"CommunitiesGuildFactionTitle", text:title, font_object:"GameFontNormalSmall",
            font_size:FONT_SIZE, justify_h:"LEFT", width, height:FONT_SIZE,
            pos_type:"absolute", left:0.0, bottom:4.5 }
        {bar}
    } }
}

fn bar(progress: &Progress, hovered: bool, left: f32) -> Element {
    let label = progress.label(hovered);
    let tooltip = progress.tooltip();
    let max_fill = BAR_WIDTH - 4.0;
    let fill = max_fill * progress.current as f32 / progress.maximum as f32;
    let art = bar_art(fill, fill <= max_fill - 4.0);
    rsx! { r#frame {name:{DynName(BAR.into())}, left, top:-1.5, width:BAR_WIDTH, height:20.0,
        pos_type:"absolute", mouse_enabled:true, tooltip_title:{require("GUILD_REPUTATION")},
        tooltip_text:{tooltip.as_str()}, tooltip_text_color:"1,1,1,1", tooltip_wrap:true,
        tooltip_anchor:"ANCHOR_RIGHT",
        {art}
        fontstring {name:"CommunitiesGuildFactionStanding", text:{label.as_str()},
            font_object:"GameFontHighlightSmall", font_size:FONT_SIZE, justify_h:"CENTER",
            width:BAR_WIDTH, height:FONT_SIZE, pos_type:"absolute", left:0.0, bottom:4.0 }
    } }
}

fn bar_art(fill: f32, show_shadow: bool) -> Element {
    let mut art = cropped(
        "CommunitiesGuildFactionBackground".into(),
        GUILD_FRAME,
        "0.39843750,0.41210938,0.96875000,0.99609375",
        (0.0, 4.0, BAR_WIDTH, 14.0),
    );
    art.extend(texture(
        "CommunitiesGuildFactionFill".into(),
        STATUS_BAR,
        (1.0, 4.0, fill + 1.0, 14.0),
        "0.224,0.396,0.839,1",
    ));
    if show_shadow {
        art.extend(cropped(
            "CommunitiesGuildFactionShadow".into(),
            GUILD_FRAME,
            "0.41601563,0.42480469,0.88671875,0.91406250",
            (fill + 2.0, 4.0, 9.0, 14.0),
        ));
    }
    for (name, coords, rect) in [
        (
            "CommunitiesGuildFactionLeft",
            "0.60742188,0.62500000,0.78710938,0.82226563",
            (0.0, 2.0, 18.0, 18.0),
        ),
        (
            "CommunitiesGuildFactionMiddle",
            "0.60742188,0.62500000,0.74804688,0.78320313",
            (18.0, 2.0, BAR_WIDTH - 36.0, 18.0),
        ),
        (
            "CommunitiesGuildFactionRight",
            "0.60742188,0.62500000,0.82617188,0.86132813",
            (BAR_WIDTH - 18.0, 2.0, 18.0, 18.0),
        ),
    ] {
        art.extend(cropped(name.into(), GUILD_FRAME, coords, rect));
    }
    art
}
