//! Cast requests, failures and replicated HUD cast bars.

use crate::frame_error::{FrameError, report_once};
use crate::nameplate_casts::{PlateCasts, casting_bar_state, player_casting_bar_state};
use crate::{GameClient, ui::RegistryUi};
use game_engine_session::SessionScreen;
use game_engine_ui_model::cast_failed_text::cast_failed_text;
use game_engine_ui_model::casting_bar_frame_component::CastingBarState;
use game_engine_ui_model::survival_treatment::TreatmentCast;
use godot::prelude::*;
use shared::casting::CastState;
use shared::components::PowerType;
use shared::protocol::CastFailed;

impl GameClient {
    pub(crate) fn cast_spell(&mut self, spell_id: u32) -> Result<(), FrameError> {
        self.cast_spell_on_target(spell_id, self.targeting_target())
    }

    pub(crate) fn cast_spell_on_target(
        &mut self,
        spell_id: u32,
        target: Option<u64>,
    ) -> Result<(), FrameError> {
        let spell_id = if spell_id == game_engine_core::assisted_combat::SINGLE_BUTTON_ASSISTANT {
            match self.spells.cooldowns.recommendation {
                game_engine_core::cooldown_assist::Recommendation::Spell(id) => id,
                _ => {
                    if !self.spells.cooldowns.assisted_failure.is_empty() {
                        report_once(&format!(
                            "Single-Button Assistant: {}",
                            self.spells.cooldowns.assisted_failure
                        ));
                    }
                    return Ok(());
                }
            }
        } else {
            spell_id
        };
        let spell_id = self.effective_spell(spell_id);
        self.spells.cancel_ground_target();
        if self.open_profession_spell(spell_id)? {
            return Ok(());
        }
        if self.riding_mount_of(spell_id) {
            self.account.send_cancel_mount_aura()?;
            return Ok(());
        }
        let name = self
            .spells
            .catalog()
            .and_then(|data| data.get(spell_id))
            .map(|spell| spell.name.to_string())
            .unwrap_or_default();
        if self.begin_disenchant_cursor(spell_id, &name) {
            return Ok(());
        }
        if self
            .spells
            .catalog()
            .and_then(|data| data.get(spell_id))
            .is_some_and(|spell| spell.ground_targeted)
        {
            self.spells.ground.begin(shared::protocol::SpellCastIntent {
                target_item_guid: None,
                spell_id: Some(spell_id),
                spell: name,
                target_entity: None,
                witness: None,
                destination: None,
            });
            return Ok(());
        }
        if self.auto_attack_on_cast(spell_id, target)? {
            return Ok(());
        }
        let witness = self.cast_witness(target)?;
        self.account.send_cast(spell_id, &name, target, witness)?;
        self.spells.sent.push(spell_id);
        Ok(())
    }

    fn begin_disenchant_cursor(&mut self, spell_id: u32, name: &str) -> bool {
        const DISENCHANT: u32 = 13262;
        if spell_id != DISENCHANT {
            return false;
        }
        let icon = self
            .spells
            .catalog()
            .and_then(|data| data.get(spell_id))
            .map_or(0, |spell| spell.icon_fdid);
        self.spells.item.begin(
            shared::protocol::SpellCastIntent {
                spell_id: Some(spell_id),
                spell: name.to_owned(),
                target_entity: None,
                target_item_guid: None,
                witness: None,
                destination: None,
            },
            icon,
        );
        true
    }

    pub(crate) fn item_spell_cursor_icon(&self) -> Option<u32> {
        self.spells.item.icon_fdid()
    }

    /// ContainerFrame spell-targeting branch precedes pickup, use and NPC actions.
    pub(crate) fn item_spell_cursor_click(
        &mut self,
        action: &str,
        click: game_engine_ui_model::merchant::Click,
    ) -> Result<bool, FrameError> {
        if !self.spells.item.active() {
            return Ok(false);
        }
        let Some((bag, slot)) =
            game_engine_ui_model::bag_frame_component::parse_bag_slot_action(action)
        else {
            return Ok(false);
        };
        if click.right {
            self.spells.item.cancel();
            return Ok(true);
        }
        let guid = self
            .merchant
            .session
            .inventory
            .slot(bag, slot)
            .map_or(0, |item| item.item_guid);
        if let Some(intent) = self.spells.item.choose(guid) {
            let id = intent
                .spell_id
                .expect("item spell cursor stores a spell ID");
            self.account.send_spell_intent(intent)?;
            self.spells.sent.push(id);
        }
        Ok(true)
    }

    /// Whether the local player rides the mount `spell_id` summons (it is mounted and has
    /// that spell's aura): using the mount again dismounts, as Retail's mount buttons do.
    pub(super) fn riding_mount_of(&self, spell_id: u32) -> bool {
        let Some(unit) = self
            .world
            .local_player_id()
            .and_then(|id| self.replica.unit(id))
        else {
            return false;
        };
        unit.has::<shared::components::Mounted>()
            && unit
                .get::<shared::components::UnitAuras>()
                .is_some_and(|auras| auras.auras.iter().any(|aura| aura.spell_id == spell_id))
    }

    /// `CastFailed`: Retail GlobalStrings text in UIErrorsFrame.
    pub(crate) fn show_cast_failed(&mut self, failed: CastFailed) -> Result<(), String> {
        let power = self
            .spells
            .catalog()
            .and_then(|data| data.get(failed.spell_id))
            .and_then(|spell| spell.powers.first())
            .and_then(|cost| PowerType::from_db(i32::from(cost.power_type)));
        let text = cast_failed_text(failed.reason, failed.detail.as_deref(), power);
        if self.professions.book.selected == Some(failed.spell_id) {
            self.professions.error = text.clone();
        }
        self.spells.errors.push(text.clone());
        self.add_world_error(&text)
    }

    pub(super) fn spell_triggers_gcd(&self, spell_id: u32) -> bool {
        self.spells
            .catalog()
            .and_then(|data| data.get(spell_id))
            .is_none_or(|spell| spell.cooldown.gcd_ms > 0)
    }

    /// The HUD cast bars' clocks this frame (`PlayerCastingBarFrame`,
    /// `TargetFrameSpellBar`): the local player's and the target's replicated casts;
    /// bars of other units are dropped.
    pub(crate) fn update_cast_bars(&mut self, delta: f32) -> Result<(), FrameError> {
        if self.account.session.screen != SessionScreen::InWorld {
            self.cast_bars = PlateCasts::default();
            return Ok(());
        }
        let units = [self.world.local_player_id(), self.targeting_target()];
        let player = units[0];
        self.survival_health.treatment.advance(delta);
        self.account.survival_scavenging.advance(delta);
        self.account.survival_fields.advance(delta);
        self.account.survival_bases.advance(delta);
        self.survival_npcs.client.advance(delta);
        self.survival_npcs.sailing.advance(delta);
        // An ended treatment, search, craft, aimed ability, field work, fishing channel,
        // build or vehicle work finishes or interrupts its bar before a next one starts.
        if let Some(player) = player {
            let mut ended = self.survival_health.treatment.take_ended();
            ended.extend(self.account.survival_scavenging.take_ended());
            ended.extend(self.account.survival_combat.take_ended_casts());
            ended.extend(self.account.survival_fields.take_ended());
            ended.extend(self.account.survival_bases.take_ended());
            ended.extend(self.survival_npcs.client.take_ended());
            if let Some(interrupted) = self.survival_npcs.sailing.ended.take() {
                ended.push((game_engine_ui_survival::sailing::REPAIR_CAST, interrupted));
            }
            for (cast_id, interrupted) in ended {
                if interrupted {
                    let reason = shared::spell_data::CastFailReason::Interrupted;
                    self.cast_bars.spell_failure(player, cast_id, reason, None);
                } else {
                    self.cast_bars.spell_go(player, cast_id);
                }
            }
        }
        // A survivor's treatment, search, craft, aimed ability, build, field work, fishing or
        // vehicle work runs on its own cast bar.
        let own = self
            .survival_health
            .treatment
            .cast()
            .or_else(|| self.account.survival_scavenging.cast())
            .or_else(|| self.account.survival_combat.cast())
            .or_else(|| self.account.survival_bases.cast())
            .or_else(|| self.survival_npcs.client.cast())
            .or_else(|| {
                self.survival_npcs
                    .sailing
                    .repair
                    .as_ref()
                    .map(|(_, cast)| cast)
            })
            .cloned()
            .or_else(|| self.survival_field_cast());
        for id in units.into_iter().flatten() {
            let cast = self
                .replica
                .unit(id)
                .and_then(|unit| unit.get::<CastState>())
                .or_else(|| (Some(id) == player).then_some(own.as_ref()).flatten());
            self.cast_bars.observe(id, cast);
        }
        self.cast_bars
            .advance(delta, |id| units.contains(&Some(id)));
        Ok(())
    }

    /// Field work with an authored name keeps it; untitled work resolves the
    /// consumed item or Retail spell the server identified.
    fn survival_field_cast(&self) -> Option<CastState> {
        let (cast, item) = self.account.survival_fields.cast()?;
        let mut cast = cast.clone();
        if cast.spell_name.is_empty() {
            cast.spell_name = if let Some(item) = item {
                game_engine_ui_model::item_catalog::item_catalog_entry(item)?
                    .name
                    .clone()
            } else {
                self.spells.catalog()?.get(cast.spell_id)?.name.to_string()
            };
        }
        Some(cast)
    }

    /// A survivor's search shows Retail `Opening`'s icon, a craft its output item's, an
    /// aimed ability its action bar icon, a build or repair its structure's build drawer
    /// icon, field work without a Retail spell its tool's or product's, a vehicle repair
    /// `Trade_Engineering` and a taming `Ability_Hunter_BeastTaming`.
    fn survival_cast_art(&self, cast_id: u32) -> Option<u32> {
        use game_engine_ui_model::survival_ability_cast::AbilityCast;
        use game_engine_ui_model::survival_scavenging::{SEARCH_ART_SPELL, SEARCH_CAST_ID};
        if cast_id == game_engine_ui_survival::sailing::REPAIR_CAST {
            return Some(game_engine_ui_survival::sailing::REPAIR_ICON);
        }
        if cast_id == game_engine_ui_survival::npc_client::VEHICLE_WORK_CAST_ID {
            return self.survival_npcs.client.work_icon();
        }
        if let Some(ability) = AbilityCast::ability_of(cast_id) {
            return Some(game_engine_ui_model::character_frame::ability_icon(ability));
        }
        if cast_id == SEARCH_CAST_ID {
            let catalog = self.spells.catalog()?;
            return catalog.get(SEARCH_ART_SPELL).map(|spell| spell.icon_fdid);
        }
        if let Some(icon) = self.account.survival_bases.cast_icon(cast_id) {
            return Some(icon);
        }
        let item = self
            .account
            .survival_scavenging
            .craft_output(cast_id)
            .or_else(|| self.account.survival_fields.cast_item(cast_id))?;
        game_engine_ui_model::item_catalog::item_catalog()?.icon_fdid(item)
    }

    /// Retail `ToggleGameMenu`'s `SpellStopCasting` for a survivor's search, craft, felling,
    /// field work, fishing, build or repair: asks the server to stop it; false while none runs.
    pub(crate) fn stop_survival_action(&self) -> bool {
        if let Some((boat, _)) = self.survival_npcs.sailing.repair.as_ref() {
            return self
                .account
                .send_survival_boat(*boat, shared::protocol::SurvivalBoatAction::CancelRepair)
                .is_ok();
        }
        let account = &self.account;
        if account.survival_scavenging.cast().is_some() {
            return account.send_survival_cancel_action().is_ok();
        }
        if account.survival_fields.felling() {
            return account.send_survival_cancel_woodcutting().is_ok();
        }
        if account.survival_fields.working() {
            return account.send_survival_cancel_field_work().is_ok();
        }
        if account.survival_fields.fishing().is_some() {
            return account.send_survival_stop_fishing().is_ok();
        }
        self.stop_survival_build()
    }

    /// `unit`'s HUD cast bar with its spell art, while it has one.
    pub(crate) fn hud_cast_bar(&mut self, unit: u64) -> Option<CastingBarState> {
        let spell = self.cast_bars.get(unit)?.spell_id;
        let art = self
            .spells
            .catalog()
            .and_then(|catalog| catalog.get(spell))
            .map(|spell| spell.icon_fdid)
            .or_else(|| {
                // A treatment shows its item's icon.
                let item = TreatmentCast::item_of(spell)?;
                game_engine_ui_model::item_catalog::item_catalog()?.icon_fdid(item)
            })
            .or_else(|| self.survival_cast_art(spell));
        let icon = art.map(|fdid| self.drawable_fdid(fdid));
        Some(casting_bar_state(self.cast_bars.get(unit)?, icon))
    }

    pub(super) fn sync_cast_bar(&mut self) -> Result<(), String> {
        let state = self
            .world
            .local_player_id()
            .and_then(|player| {
                let state = self.hud_cast_bar(player)?;
                self.cast_bars
                    .get(player)
                    .map(|bar| player_casting_bar_state(bar, state.icon_fdid))
            })
            .unwrap_or_default();
        if let Some(ui) = self.spells.cast_ui.as_mut() {
            return ui.bind_mut().set_state(state);
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("CastingBarUI");
        ui.bind_mut().set_canvas_layer_base(2);
        self.base_mut().add_child(&ui);
        let shown = ui.bind_mut().show_casting_bar(state);
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.spells.cast_ui = Some(ui);
        Ok(())
    }
}
