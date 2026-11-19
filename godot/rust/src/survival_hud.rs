//! Survival needs HUD host (game-server docs/specs/survival-mode.md section 19): the
//! server's `SurvivalStatus`, `SurvivalInteriorState` and `SurvivalPartyNeeds` drive the
//! needs HUD canvas, the thirst blur, temperature edge and waterskin click. Effects change
//! only when the server's shown values change.

use game_engine_session::SessionScreen;
use game_engine_ui_model::bag_data::InventoryState;
use game_engine_ui_model::survival_needs_hud::{
    SurvivalNeedsHud, SurvivalPartyRings, SurvivalScreenEffects, THIRST_BLUR_AMOUNT,
    THIRST_BLUR_RADIUS_PX,
};
use game_engine_ui_model::talking_head::DockedFrame;
use game_engine_ui_survival::needs_hud_component::{SURVIVAL_NEEDS_FRAME, WATERSKIN_ACTION};
use godot::classes::{ColorRect, Shader};
use godot::prelude::*;
use shared::protocol::{
    ItemLocation, SurvivalInteriorState, SurvivalPartyNeeds, SurvivalStatus, UseItem,
};

use crate::assets::uv_animation::WowMaterialClock;
use crate::rebuild_guard::{self, Rebuild};

pub(crate) mod ring_motion;
use ring_motion::NeedsMotion;

/// Thirst blur and temperature tint (survival spec sections 5 and 19).
const SCREEN_EFFECTS_SHADER: &str = r#"shader_type canvas_item;
uniform sampler2D screen_texture : hint_screen_texture, filter_linear, repeat_disable;
uniform vec3 tint = vec3(1.0);
uniform float edge_strength = 0.0;
uniform float blur_radius_px = 0.0;
uniform float blur_amount = 0.0;
void fragment() {
    vec3 source = texture(screen_texture, SCREEN_UV).rgb;
    vec2 offset = SCREEN_PIXEL_SIZE * blur_radius_px;
    vec3 blurred = source * 0.25;
    blurred += texture(screen_texture, SCREEN_UV + vec2(offset.x, 0.0)).rgb * 0.125;
    blurred += texture(screen_texture, SCREEN_UV - vec2(offset.x, 0.0)).rgb * 0.125;
    blurred += texture(screen_texture, SCREEN_UV + vec2(0.0, offset.y)).rgb * 0.125;
    blurred += texture(screen_texture, SCREEN_UV - vec2(0.0, offset.y)).rgb * 0.125;
    blurred += texture(screen_texture, SCREEN_UV + offset).rgb * 0.0625;
    blurred += texture(screen_texture, SCREEN_UV - offset).rgb * 0.0625;
    blurred += texture(screen_texture, SCREEN_UV + vec2(offset.x, -offset.y)).rgb * 0.0625;
    blurred += texture(screen_texture, SCREEN_UV + vec2(-offset.x, offset.y)).rgb * 0.0625;
    vec3 scene = mix(source, blurred, blur_amount);
    vec2 p = (UV - vec2(0.5)) * 2.0;
    float edge = smoothstep(0.55, 1.35, length(p * vec2(1.0, 0.85)));
    COLOR = vec4(mix(scene, tint, edge * edge_strength), 1.0);
}
"#;

/// Three small rings (hunger, thirst, warmth fills) on a party member's frame.
const PARTY_RINGS_SHADER: &str = r#"shader_type canvas_item;
uniform vec3 fills = vec3(0.0);
uniform vec3 hunger_color = vec3(0.82, 0.66, 0.43);
uniform vec3 thirst_color = vec3(0.36, 0.66, 0.95);
uniform vec3 warmth_color = vec3(0.96, 0.52, 0.18);
void fragment() {
    float cell = floor(UV.x * 3.0);
    vec2 uv = vec2(fract(UV.x * 3.0), UV.y);
    vec2 p = (uv - vec2(0.5)) * 2.0;
    float r = length(p);
    float aa = fwidth(r) * 1.2;
    float fill = cell < 0.5 ? fills.x : (cell < 1.5 ? fills.y : fills.z);
    vec3 color = cell < 0.5 ? hunger_color : (cell < 1.5 ? thirst_color : warmth_color);
    float angle = mod(atan(p.x, -p.y) + 6.28318530718, 6.28318530718) / 6.28318530718;
    float band = smoothstep(0.45 - aa, 0.45, r) * (1.0 - smoothstep(0.82 - aa, 0.82, r));
    float rim = smoothstep(0.82 - aa, 0.82, r) * (1.0 - smoothstep(1.0 - aa, 1.0, r));
    vec3 track = vec3(0.06, 0.05, 0.04);
    vec3 shown = mix(track, color, step(angle, fill) * step(0.0001, fill));
    vec3 bronze = vec3(0.62, 0.45, 0.24);
    float alpha = max(band * 0.95, rim);
    COLOR = vec4(mix(shown, bronze, rim), alpha);
}
"#;
/// Party ring strip: three 14 px rings side by side, 4 px in from the frame's top right.
const PARTY_RING_PX: f32 = 14.0;
const PARTY_RINGS_NODE: &str = "SurvivalPartyRings";

#[derive(Default)]
pub(crate) struct SurvivalHud {
    pub(crate) ui: Option<Gd<crate::ui::RegistryUi>>,
    pub(crate) hud: SurvivalNeedsHud,
    pub(crate) party: SurvivalPartyRings,
    /// The HUD changed since the canvas last showed it, or its overlays are incomplete.
    dirty: bool,
    needs_motion: NeedsMotion,
    material_clock: Option<Gd<WowMaterialClock>>,
    screen_effects: Option<Gd<ColorRect>>,
    shown_effects: Option<SurvivalScreenEffects>,
    /// Party frame name → ring fills last shown on it.
    shown_party: Vec<(String, [f32; 3])>,
    /// The screen was the world at the last update.
    in_world: bool,
}

impl SurvivalHud {
    /// Leaving the world forgets the survivor's state. What arrives while the world loads
    /// is kept: the server sends interior and shelter state only when they change.
    fn follow_screen(&mut self, in_world: bool) {
        if self.in_world && !in_world {
            self.hud = SurvivalNeedsHud::default();
            self.party = SurvivalPartyRings::default();
            self.dirty = true;
        }
        self.in_world = in_world;
    }

    fn sync_canvas(&mut self, ui: &mut crate::ui::RegistryUi) -> Result<(), String> {
        if !self.dirty && !self.needs_motion.active() {
            return Ok(());
        }
        let now_ms = self
            .material_clock
            .as_ref()
            .ok_or("Survival needs HUD requires /root/M2MaterialClock")?
            .bind()
            .elapsed_time_ms();
        let retired = self.needs_motion.retire(now_ms);
        if self.dirty {
            ui.update_survival_needs(self.hud.clone())?;
            self.needs_motion.retarget(self.hud.status.as_ref(), now_ms);
        }
        if self.dirty || retired {
            self.dirty = !ui.sync_survival_overlays(&self.needs_motion)?;
        }
        Ok(())
    }
}

/// The bag location of the item `item_guid`.
fn bag_location(inventory: &InventoryState, item_guid: u64) -> Option<ItemLocation> {
    inventory.slots.iter().enumerate().find_map(|(bag, slots)| {
        slots
            .iter()
            .position(|item| item.item_guid == item_guid && item_guid != 0)
            .map(|slot| ItemLocation::Bag {
                bag: bag as u8,
                slot: slot as u8,
            })
    })
}

/// The party frames of group-mates with ring values, and their fills: the portrait party
/// frame lists the others in roster order, the compact one the player first.
pub(crate) fn party_ring_frames(
    members: &[shared::protocol::GroupMemberSnapshot],
    local_name: Option<&str>,
    rings: &SurvivalPartyRings,
) -> Vec<(String, [f32; 3])> {
    let others: Vec<&shared::protocol::GroupMemberSnapshot> = members
        .iter()
        .filter(|member| Some(member.name.as_str()) != local_name)
        .collect();
    let local_listed = members.len() != others.len();
    let mut frames = Vec::new();
    for (index, member) in others.iter().enumerate() {
        let Some(fills) = rings.fills(member.character_id) else {
            continue;
        };
        frames.push((format!("PartyMemberFrame{}", index + 1), fills));
        let compact = index + 1 + usize::from(local_listed);
        frames.push((format!("CompactPartyFrameMember{compact}"), fills));
    }
    frames
}

/// What a waterskin click sends: a refill at open water, else a sip.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WaterskinClick {
    Fill(u64),
    Drink(UseItem),
}

pub(crate) fn waterskin_click(
    status: &SurvivalStatus,
    inventory: &InventoryState,
) -> Option<WaterskinClick> {
    let skin = status.waterskin?;
    if status.at_open_water {
        return Some(WaterskinClick::Fill(skin.item_guid));
    }
    let location = bag_location(inventory, skin.item_guid)?;
    Some(WaterskinClick::Drink(UseItem {
        location,
        target: None,
    }))
}

impl crate::GameClient {
    fn attach_survival_ui(&mut self) -> Result<(), String> {
        if self.survival_hud.ui.is_some() {
            return Ok(());
        }
        let clock = self
            .base()
            .try_get_node_as::<WowMaterialClock>("/root/M2MaterialClock")
            .ok_or("Survival needs HUD requires /root/M2MaterialClock")?;
        let mut ui = crate::ui::RegistryUi::new_alloc();
        ui.set_name("SurvivalNeeds");
        self.base_mut().add_child(&ui);
        let shown = ui.bind_mut().show_survival_needs();
        if let Err(error) = shown {
            ui.free();
            return Err(error);
        }
        self.survival_hud.ui = Some(ui);
        self.survival_hud.material_clock = Some(clock);
        Ok(())
    }

    pub(crate) fn receive_survival_status(&mut self, status: SurvivalStatus) -> Result<(), String> {
        self.attach_survival_ui()?;
        if self.survival_hud.hud.status.as_ref() != Some(&status) {
            self.survival_hud.hud.status = Some(status);
            self.survival_hud.dirty = true;
        }
        Ok(())
    }

    pub(crate) fn receive_survival_interior_state(&mut self, state: SurvivalInteriorState) {
        if self.survival_hud.hud.indoors != state.indoors {
            self.survival_hud.hud.indoors = state.indoors;
            self.survival_hud.dirty = true;
        }
    }

    /// The needs HUD while it shows, for the bottom frames that dock above the action bars
    /// beside it (the talking head).
    pub(crate) fn survival_needs_dock(&self) -> Option<DockedFrame> {
        let ui = self.survival_hud.ui.as_ref()?;
        let [left, right, bottom, top] = ui
            .bind()
            .shown_frame_from_bottom_centre(SURVIVAL_NEEDS_FRAME)?;
        Some(DockedFrame {
            left,
            right,
            bottom,
            top,
        })
    }

    /// What shelters the survivor, for the warmth ring's tooltip.
    pub(crate) fn receive_survival_shelter(&mut self, shelter: shared::protocol::SurvivalShelter) {
        if self.survival_hud.hud.shelter.as_ref() != Some(&shelter) {
            self.survival_hud.hud.shelter = Some(shelter);
            self.survival_hud.dirty = true;
        }
    }

    pub(crate) fn receive_survival_party_needs(&mut self, needs: SurvivalPartyNeeds) {
        self.survival_hud.party = SurvivalPartyRings::from_needs(&needs);
    }

    /// Show the latest status in the world; leaving the world forgets it.
    pub(crate) fn update_survival_hud(&mut self) -> Result<(), String> {
        let in_world = self.account.session.screen == SessionScreen::InWorld;
        self.survival_hud.follow_screen(in_world);
        let Some(mut ui) = self.survival_hud.ui.clone() else {
            return Ok(());
        };
        if ui.is_visible() != in_world {
            ui.set_visible(in_world);
        }
        let (drinks_or_fills, boils) = {
            let mut ui = ui.bind_mut();
            self.survival_hud.sync_canvas(&mut ui)?;
            let primary = ui.pop_action().to_string() == WATERSKIN_ACTION;
            let secondary = ui
                .pop_alt_click()
                .is_some_and(|(action, right, _)| right && action == WATERSKIN_ACTION);
            (primary, secondary)
        };
        if drinks_or_fills {
            self.click_waterskin()?;
        }
        if boils {
            self.boil_waterskin()?;
        }
        self.sync_screen_effects()?;
        self.sync_party_rings()
    }

    /// Ring fills on group-mates' party frames; nodes change only when a fill changes or
    /// the party frames were rebuilt.
    fn sync_party_rings(&mut self) -> Result<(), String> {
        let wanted = party_ring_frames(
            &self.account.group.members,
            self.account.session.selected_character_name.as_deref(),
            &self.survival_hud.party,
        );
        if wanted.is_empty() && self.survival_hud.shown_party.is_empty() {
            return Ok(());
        }
        let Some(ui) = self.group_frames.frame_ui() else {
            return Ok(());
        };
        let ui = ui.bind();
        let intact = self.survival_hud.shown_party.iter().all(|(frame, _)| {
            ui.frame_control(frame)
                .is_none_or(|control| control.get_node_or_null(PARTY_RINGS_NODE).is_some())
        });
        if wanted == self.survival_hud.shown_party && intact {
            return Ok(());
        }
        for (frame, _) in &self.survival_hud.shown_party {
            if !wanted.iter().any(|(name, _)| name == frame)
                && let Some(mut node) = ui
                    .frame_control(frame)
                    .and_then(|control| control.get_node_or_null(PARTY_RINGS_NODE))
            {
                node.queue_free();
                rebuild_guard::count(Rebuild::UiTree, 1);
            }
        }
        let mut shown = Vec::new();
        for (frame, fills) in wanted {
            let Some(mut control) = ui.frame_control(&frame) else {
                continue;
            };
            let mut rect = match control.get_node_or_null(PARTY_RINGS_NODE) {
                Some(node) => node
                    .try_cast::<ColorRect>()
                    .map_err(|_| format!("{frame} party rings are no ColorRect"))?,
                None => {
                    let mut shader = Shader::new_gd();
                    shader.set_code(PARTY_RINGS_SHADER);
                    let mut material = rebuild_guard::new_shader_material();
                    material.set_shader(&shader);
                    let mut rect = ColorRect::new_alloc();
                    rect.set_name(PARTY_RINGS_NODE);
                    rect.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
                    rect.set_material(&material);
                    let width = 3.0 * PARTY_RING_PX;
                    rect.set_size(Vector2::new(width, PARTY_RING_PX));
                    rect.set_position(Vector2::new(control.get_size().x - width - 4.0, 4.0));
                    control.add_child(&rect);
                    rebuild_guard::count(Rebuild::UiTree, 1);
                    rect
                }
            };
            let mut material = rect
                .get_material()
                .ok_or("Party rings material missing")?
                .try_cast::<godot::classes::ShaderMaterial>()
                .map_err(|_| "Party rings material is no ShaderMaterial")?;
            let value = Vector3::new(fills[0], fills[1], fills[2]).to_variant();
            if material.get_shader_parameter("fills") != value {
                material.set_shader_parameter("fills", &value);
                rebuild_guard::count(Rebuild::MaterialRebind, 1);
            }
            rect.set_visible(true);
            shown.push((frame, fills));
        }
        drop(ui);
        self.survival_hud.shown_party = shown;
        Ok(())
    }

    fn click_waterskin(&mut self) -> Result<(), String> {
        let Some(status) = self.survival_hud.hud.status.as_ref() else {
            return Ok(());
        };
        match waterskin_click(status, &self.merchant.session.inventory) {
            Some(WaterskinClick::Fill(guid)) => self.account.send_fill_waterskin(guid),
            Some(WaterskinClick::Drink(request)) => self.account.send_inventory_request(
                &game_engine_ui_model::bag_data::InventoryRequest::Use(request),
            ),
            None => Ok(()),
        }
        .map_err(|error| error.0)
    }

    fn boil_waterskin(&self) -> Result<(), String> {
        let status = self.survival_hud.hud.status.as_ref();
        let Some(skin) = status.and_then(|status| status.waterskin) else {
            return Ok(());
        };
        self.account
            .send_boil_waterskin(skin.item_guid)
            .map_err(|error| error.0)
    }

    fn create_screen_effect_overlay(&mut self) {
        let mut shader = Shader::new_gd();
        shader.set_code(SCREEN_EFFECTS_SHADER);
        let mut material = rebuild_guard::new_shader_material();
        material.set_shader(&shader);
        let mut rect = ColorRect::new_alloc();
        rect.set_name("SurvivalScreenEffects");
        rect.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
        rect.set_material(&material);
        self.base_mut().add_child(&rect);
        // Draw the world effect below every UI canvas.
        self.base_mut().move_child(&rect, 0);
        if let Some(viewport) = rect.get_viewport() {
            rect.set_size(viewport.get_visible_rect().size);
        }
        rebuild_guard::count(Rebuild::UiTree, 1);
        self.survival_hud.screen_effects = Some(rect);
    }

    fn resize_screen_effect_overlay(&mut self) {
        if let Some(rect) = self.survival_hud.screen_effects.as_mut()
            && let Some(viewport) = rect.get_viewport()
        {
            let size = viewport.get_visible_rect().size;
            if rect.get_size() != size {
                rect.set_size(size);
            }
        }
    }

    fn set_screen_effect_material(&mut self, effects: SurvivalScreenEffects) -> Result<(), String> {
        let rect = self
            .survival_hud
            .screen_effects
            .as_mut()
            .ok_or("Screen effects overlay is missing")?;
        let mut material = rect
            .get_material()
            .ok_or("Screen effects material is missing")?
            .try_cast::<godot::classes::ShaderMaterial>()
            .map_err(|_| "Screen effects material is not a ShaderMaterial")?;
        let (rgb, edge_strength) = effects.edge.tint().unwrap_or(([1.0, 1.0, 1.0], 0.0));
        let blur_radius = if effects.thirst_blur {
            THIRST_BLUR_RADIUS_PX
        } else {
            0.0
        };
        let blur_amount = if effects.thirst_blur {
            THIRST_BLUR_AMOUNT
        } else {
            0.0
        };
        material.set_shader_parameter("tint", &Vector3::new(rgb[0], rgb[1], rgb[2]).to_variant());
        material.set_shader_parameter("edge_strength", &edge_strength.to_variant());
        material.set_shader_parameter("blur_radius_px", &blur_radius.to_variant());
        material.set_shader_parameter("blur_amount", &blur_amount.to_variant());
        rebuild_guard::count(Rebuild::MaterialRebind, 4);
        Ok(())
    }

    /// Apply the current thirst blur and temperature edge only when their states change.
    fn sync_screen_effects(&mut self) -> Result<(), String> {
        let edge_enabled = self.client_options.hud.survival_screen_edge;
        let effects = self.survival_hud.hud.screen_effects(edge_enabled);
        if self.survival_hud.shown_effects == Some(effects) {
            self.resize_screen_effect_overlay();
            return Ok(());
        }
        if effects.visible() {
            if self.survival_hud.screen_effects.is_none() {
                self.create_screen_effect_overlay();
            }
            self.resize_screen_effect_overlay();
            self.set_screen_effect_material(effects)?;
        }
        if let Some(rect) = self.survival_hud.screen_effects.as_mut() {
            rect.set_visible(effects.visible());
        }
        self.survival_hud.shown_effects = Some(effects);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use game_engine_ui_model::bag_data::{InventorySlot, InventoryState};
    use shared::protocol::SurvivalWaterskin;

    use super::*;

    fn with_waterskin(at_open_water: bool) -> SurvivalStatus {
        SurvivalStatus {
            waterskin: Some(SurvivalWaterskin {
                item_guid: 77,
                ml: 500,
                capacity_ml: 1000,
                boiled: true,
            }),
            at_open_water,
            ..Default::default()
        }
    }

    fn member(character_id: u64, name: &str) -> shared::protocol::GroupMemberSnapshot {
        shared::protocol::GroupMemberSnapshot {
            character_id,
            name: name.into(),
            role: shared::protocol::GroupRoleSnapshot::None,
            is_leader: false,
            online: true,
            subgroup: 1,
            class: 1,
            level: 1,
            entity: None,
            portrait: Default::default(),
        }
    }

    /// Wren sees Moss and Fern: portrait frames list the others from 1, the compact frame
    /// lists Wren first; a member without ring values (standard) gets none.
    #[test]
    fn party_rings_go_on_each_group_mates_frames() {
        let members = [
            member(1, "Moss"),
            member(2, "Wren"),
            member(3, "Fern"),
            member(4, "Stormy"),
        ];
        let rings = SurvivalPartyRings::from_needs(&shared::protocol::SurvivalPartyNeeds {
            members: vec![
                shared::protocol::SurvivalPartyMemberNeeds {
                    character_id: 1,
                    hunger: 50.0,
                    thirst: 0.0,
                    body_temperature_c: 37.0,
                },
                shared::protocol::SurvivalPartyMemberNeeds {
                    character_id: 3,
                    hunger: 0.0,
                    thirst: 100.0,
                    body_temperature_c: 34.0,
                },
            ],
        });
        assert_eq!(
            party_ring_frames(&members, Some("Wren"), &rings),
            vec![
                ("PartyMemberFrame1".to_string(), [0.5, 1.0, 1.0]),
                ("CompactPartyFrameMember2".to_string(), [0.5, 1.0, 1.0]),
                ("PartyMemberFrame2".to_string(), [1.0, 0.0, 0.0]),
                ("CompactPartyFrameMember3".to_string(), [1.0, 0.0, 0.0]),
            ]
        );
    }

    /// Live kit room: a survivor logging in inside a closed room got its interior and
    /// shelter state during the loading screen, and the HUD dropped them.
    #[test]
    fn state_received_while_the_world_loads_survives_entering_and_leaving_forgets_it() {
        let mut hud = SurvivalHud::default();
        hud.follow_screen(false);
        hud.hud.indoors = true;
        hud.hud.shelter = Some(shared::protocol::SurvivalShelter {
            under_roof: true,
            ..Default::default()
        });
        hud.follow_screen(false);
        hud.follow_screen(true);
        assert!(hud.hud.indoors);
        assert!(hud.hud.shelter.is_some());
        hud.follow_screen(false);
        assert!(!hud.hud.indoors);
        assert!(hud.hud.shelter.is_none());
    }

    #[test]
    fn a_waterskin_click_fills_at_open_water_and_drinks_elsewhere() {
        let mut inventory = InventoryState::default();
        inventory.slots[0][3] = InventorySlot {
            item_guid: 77,
            item_id: 7770,
            count: 1,
            ..Default::default()
        };
        assert_eq!(
            waterskin_click(&with_waterskin(true), &inventory),
            Some(WaterskinClick::Fill(77))
        );
        assert_eq!(
            waterskin_click(&with_waterskin(false), &inventory),
            Some(WaterskinClick::Drink(UseItem {
                location: ItemLocation::Bag { bag: 0, slot: 3 },
                target: None,
            }))
        );
        assert_eq!(
            waterskin_click(&SurvivalStatus::default(), &inventory),
            None,
            "no waterskin"
        );
        assert_eq!(
            waterskin_click(&with_waterskin(false), &InventoryState::default()),
            None,
            "the bags have not shown it yet"
        );
    }
}
