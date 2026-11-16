//! Unit and world tooltips (docs/specs/unit-tooltip.md): the unit a unit frame shows or the
//! one the camera ray through the cursor picks, as Bevy `rendering/ui/unit_hover.rs` and
//! `scenes/tooltip_frame/unit_sources.rs` read it; game objects show their name. Each NPC
//! entry is asked from the server once (`CreatureTooltipQuery`) and its answer cached.

use game_engine_ui_model::char_create_data::{class_by_id, race_by_id};
use game_engine_ui_model::game_tooltip::GameTooltip;
use game_engine_ui_model::game_tooltip::unit::{
    NpcTooltipInput, PlayerTooltipInput, npc_tooltip, player_tooltip,
};
use game_engine_ui_model::tooltip_presentation::{
    TOOLTIP_WHITE, TooltipLineState, TooltipPresentation,
};
use godot::classes::Camera3D;
use godot::prelude::*;
use shared::components::{GuildMembership, Health, Npc, Player, UnitLevel};
use shared::level_scaling::{LevelScaling, level_for_viewer};
use shared::protocol::{GameObjectInfo, SurvivorBackground, SurvivorResets};

use crate::GameClient;
use crate::frame_error::FrameError;
use crate::replicated::UnitFields;
use crate::targeting::unit_classification;
use crate::tooltips::{HoveredFrame, HoveredTooltip};

impl GameClient {
    /// The unit a hovered unit frame shows: `PlayerFrame`, `TargetFrame`, and the party
    /// and raid members of the compact group frames (`UnitFrame_OnEnter`), found by name.
    pub(crate) fn unit_frame_unit(&self, hit: &HoveredFrame) -> Option<u64> {
        let ui = hit.ui.bind();
        let frame = UnitFrameName::parse(ui.registry()?.get(hit.frame)?.name.as_deref()?)?;
        drop(ui);
        match frame {
            UnitFrameName::Player => self.world.local_player_id(),
            UnitFrameName::Target => self.targeting_target(),
            UnitFrameName::Party(index) => {
                self.group_member_unit(&self.group_frames_view().party.get(index)?.name)
            }
            UnitFrameName::Raid(group, member) => {
                let view = self.group_frames_view();
                self.group_member_unit(&view.raid.get(group)?.get(member)?.name)
            }
        }
    }

    /// The replicated unit named by a party or raid frame.
    pub(crate) fn group_member_unit(&self, name: &str) -> Option<u64> {
        self.replica
            .units()
            .find(|unit| unit.name() == Some(name))
            .map(|unit| unit.server_id)
    }

    /// With no UI under the cursor: the unit or game object the cursor ray picks.
    pub(crate) fn world_tooltip(&mut self) -> Result<Option<HoveredTooltip>, FrameError> {
        let Some(viewport) = self.base().get_viewport() else {
            return Ok(None);
        };
        if viewport.gui_get_hovered_control().is_some() {
            return Ok(None);
        }
        let cleanup = self.housing.model.as_ref().is_some_and(|model| {
            model.surface == game_engine_ui_housing::housing::HousingSurface::Editor
                && model.editor.mode == game_engine_ui_housing::housing_editor::EditorMode::Cleanup
        });
        if cleanup {
            self.update_cleanup_hover(Vector2::from_array(self.physical_input.pointer()))?;
            return Ok(self
                .housing
                .model
                .as_ref()
                .and_then(|model| model.cleanup_hover_tooltip(&self.housing.authority))
                .map(HoveredTooltip::text));
        }
        let Some(camera) = viewport.get_camera_3d() else {
            return Ok(None);
        };
        let pointer = Vector2::from_array(self.physical_input.pointer());
        let Some(id) = self
            .nameplate_at(&camera, pointer)
            .or(self.world_hover_pick)
        else {
            return Ok(None);
        };
        self.request_creature_tooltip(id)?;
        Ok(self.unit_hovered_tooltip(id))
    }

    /// The unit tooltip of `id` with its health for `GameTooltipStatusBar`
    /// (`TooltipDataRules.HealthBar`: units and objects with health).
    pub(crate) fn unit_hovered_tooltip(&mut self, id: u64) -> Option<HoveredTooltip> {
        let tooltip = self.unit_tooltip(id)?;
        let health = self
            .replica
            .unit(id)
            .and_then(|unit| unit.get::<Health>())
            .filter(|health| health.max > 0.0)
            .map(|health| health.current / health.max);
        Some(HoveredTooltip {
            tooltip,
            item: None,
            health,
        })
    }

    /// The unit of the nameplate under the pointer nearest the camera (Bevy
    /// `NameplatePicker`): plates come before the unit models behind them.
    pub(crate) fn nameplate_at(&self, camera: &Gd<Camera3D>, pointer: Vector2) -> Option<u64> {
        let eye = camera.get_global_position();
        self.nameplates
            .plate_rects()
            .filter(|(_, rect)| rect.contains_point(pointer))
            .filter_map(|(id, _)| {
                let node = self.world.unit_node(id)?;
                Some((id, node.get_global_position().distance_to(eye)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// `CreatureTooltipQuery` the first time an NPC entry is hovered.
    fn request_creature_tooltip(&mut self, id: u64) -> Result<(), FrameError> {
        let Some(entry) = self
            .replica
            .unit(id)
            .and_then(|unit| unit.get::<Npc>())
            .map(|npc| npc.template_id)
        else {
            return Ok(());
        };
        if self.tooltips.take_unasked(entry) {
            self.account.send_creature_tooltip_query(entry)?;
        }
        Ok(())
    }

    /// The unit tooltip of `id`: player, NPC or game object lines.
    pub(crate) fn unit_tooltip(&mut self, id: u64) -> Option<GameTooltip> {
        let unit = self.replica.unit(id)?;
        if let Some(object) = unit.get::<GameObjectInfo>() {
            let mut tooltip = game_object_tooltip(&object.name);
            if object.entry == shared::protocol::SURVIVAL_FARM_PLOT_ENTRY
                && let Some(plot) = self.account.survival_fields.plot(id)
            {
                tooltip.content.lines = farm_plot_lines(plot);
            }
            return Some(tooltip);
        }
        let level = self.displayed_level(id);
        let reaction = self.reaction_to(id);
        let unit = self.replica.unit(id)?;
        if let Some(player) = unit.get::<Player>() {
            return Some(player_tooltip(&PlayerTooltipInput {
                name: &player.name,
                reaction,
                guild: unit
                    .get::<GuildMembership>()
                    .map(|guild| guild.guild_name.as_str()),
                level,
                race: race_by_id(player.race).map_or("Unknown", |race| race.name),
                race_id: player.race,
                class: class_by_id(player.class).map_or("Unknown", |class| class.name),
                class_id: player.class,
                background: unit.get::<SurvivorBackground>().map(|survivor| survivor.0),
                resets: unit
                    .get::<SurvivorResets>()
                    .map(|resets| resets.label.as_str()),
            }));
        }
        let npc = unit.get::<Npc>()?.clone();
        let classification = unit_classification(unit);
        let faction = self.unit_faction_name(id);
        Some(npc_tooltip(
            &NpcTooltipInput {
                entry: npc.template_id,
                name: &npc.name,
                reaction,
                level,
                classification,
                faction: faction.as_deref(),
                data: self.tooltips.creature(npc.template_id),
            },
            self.tooltips.appearances(),
        ))
    }

    /// The level the target frame shows: a tuned creature's level against the viewer
    /// (`UnitEffectiveLevel`), otherwise its replicated level.
    fn displayed_level(&self, id: u64) -> Option<u8> {
        let unit = self.replica.unit(id)?;
        let level = *unit.get::<UnitLevel>()?;
        let viewer = self.player_level().map_or(level.0, |level| level as u8);
        Some(level_for_viewer(level, unit.get::<LevelScaling>(), viewer))
    }

    /// The reputation faction of the unit's `FactionTemplate` ("Stormwind").
    fn unit_faction_name(&mut self, id: u64) -> Option<String> {
        let template = self.replica.unit(id)?.faction_template()?;
        let faction = self
            .nameplates
            .templates(&self.data_root)
            .ok()?
            .get(&template)?
            .faction;
        let data_root = self.data_root.clone();
        let names = self.tooltips.faction_names(&data_root)?;
        names.get(faction).map(str::to_owned)
    }
}

/// Unit frames by name: `PlayerFrame`, `TargetFrame`, `CompactPartyFrameMember{n}` and
/// `CompactRaidGroup{g}Member{m}` (1-based).
enum UnitFrameName {
    Player,
    Target,
    Party(usize),
    Raid(usize, usize),
}

impl UnitFrameName {
    fn parse(name: &str) -> Option<Self> {
        match name {
            "PlayerFrame" => return Some(Self::Player),
            "TargetFrame" => return Some(Self::Target),
            _ => {}
        }
        if let Some(index) = name.strip_prefix("CompactPartyFrameMember") {
            return Some(Self::Party(index.parse::<usize>().ok()?.checked_sub(1)?));
        }
        let (group, member) = name
            .strip_prefix("CompactRaidGroup")?
            .split_once("Member")?;
        Some(Self::Raid(
            group.parse::<usize>().ok()?.checked_sub(1)?,
            member.parse::<usize>().ok()?.checked_sub(1)?,
        ))
    }
}

/// A farm plot's state under its name: `HIGHLIGHT_FONT_COLOR`, warnings in
/// `RED_FONT_COLOR`.
fn farm_plot_lines(plot: &shared::protocol::SurvivalFarmPlot) -> Vec<TooltipLineState> {
    use game_engine_ui_model::item_tooltip::RED_FONT_COLOR;
    game_engine_ui_model::survival_fields::plot_tooltip_lines(plot)
        .into_iter()
        .map(|line| TooltipLineState {
            left_color: if line.warning {
                RED_FONT_COLOR
            } else {
                TOOLTIP_WHITE
            },
            ..TooltipLineState::new(line.text)
        })
        .collect()
}

/// A game object's name (`C_TooltipInfo.GetWorldCursor` for objects).
fn game_object_tooltip(name: &str) -> GameTooltip {
    GameTooltip::new(
        TooltipPresentation {
            title: name.to_owned(),
            title_color: TOOLTIP_WHITE,
            ..TooltipPresentation::hidden()
        },
        None,
    )
}
