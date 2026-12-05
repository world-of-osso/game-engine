//! Authored player and creature visual children for replicated units.
type UnitModelParts = (
    Option<Arc<crate::assets::creature::CachedModel>>,
    Vec<(EquipmentSlot, Arc<crate::assets::creature::CachedModel>)>,
);
type PlayerDisplayCache = Option<Result<HashMap<(u8, u8), u32>, String>>;

use std::{
    cell::RefCell,
    collections::HashMap,
    f32::consts::FRAC_PI_2,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

use game_engine_core::{
    asset_loader::{AssetLoader, Priority},
    creature_display_data::{
        CreatureDisplay, NpcNameplateAnchor, query_display, query_display_for_form,
    },
};
use godot::{
    classes::{MeshInstance3D, Node3D, ShaderMaterial},
    prelude::*,
};
use rusqlite::{Connection, OpenFlags};
use shared::components::{CharacterVisual, EquipmentAppearance, EquipmentVisualSlot, SheathState};

use crate::{
    animation::WowAnimationPlayer,
    assets::{
        M2_ABOVE_CHARACTER_META, NAMEPLATE_ANCHOR_META,
        appearance::{NpcAppearances, PreparedNpc},
        creature::{
            CachedModel, CreatureBuild, CreatureGear, CreatureModelParts, FormCustomizationKey,
            build_creature_model, insert_decoded_textures, prepare_creature_model,
        },
        creature_template::{CreatureTemplate, TemplateSource},
        equipment::place_equipment,
        player::{PlayerParts, build_player_model, prepare_player_parts},
    },
    equipment_appearance_data::{
        EquipmentSlot, load_baked_equipment_appearance, resolve_equipment_appearance,
        visual_slot_to_runtime_slots,
    },
    lighting::TerrainLight,
    npc_gear_data::NpcGearData,
    outfit_data::OutfitData,
};

#[track_caller]
pub(crate) fn bind_visual_light(visual: &Gd<Node3D>, light: Option<&TerrainLight>) {
    let meshes = visual
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    // Batches of one model with equal merge keys share their material: bind it once.
    let mut bound = std::collections::HashSet::new();
    for node in meshes.iter_shared() {
        let mesh = node.cast::<MeshInstance3D>();
        if mesh.get_name().to_string().starts_with("M2RibbonStrip") {
            continue;
        }
        // M2 batches and WMO groups each have one surface and one ShaderMaterial.
        let mut material = mesh
            .get_active_material(0)
            .expect("M2 or WMO batch has an authored material")
            .cast::<ShaderMaterial>();
        if !bound.insert(material.instance_id()) {
            continue;
        }
        // A creature template's units share their materials: the first binds them.
        let lit = material.get_shader_parameter("scene_light").booleanize();
        match light {
            Some(light) if !lit => light.bind_model(&mut material),
            Some(_) => {}
            None => TerrainLight::clear_model(&mut material),
        }
    }
}

/// Union of the model's batch mesh bounds, in model space.
/// Model-space bounds of a model's batch meshes, for the NPC animation LOD frustum test.
pub(crate) fn mesh_bounds(model: &Gd<Node3D>) -> Aabb {
    model
        .get_children()
        .iter_shared()
        .filter_map(|child| child.try_cast::<MeshInstance3D>().ok())
        .filter(|mesh| !mesh.get_name().to_string().starts_with("M2RibbonStrip"))
        .map(|mesh| mesh.get_aabb())
        .reduce(|bounds, next| bounds.merge(next))
        .unwrap_or_default()
}

#[derive(Debug, PartialEq, Clone)]
pub(crate) enum UnitAppearance {
    /// A creature display and its virtual items (`creature_equip_template`).
    Creature {
        display_id: u32,
        items: EquipmentAppearance,
    },
    ShapeshiftForm {
        display_id: u32,
        race: u8,
        class: u8,
        items: EquipmentAppearance,
    },
    Player(
        CharacterVisual,
        EquipmentAppearance,
        Option<shared::guild_creation::GuildTabardDesign>,
    ),
}

impl UnitAppearance {
    pub fn describe_unit(&self, server_id: u64) -> String {
        match self {
            Self::Creature { display_id, .. } => format!("NPC {server_id} display {display_id}"),
            Self::ShapeshiftForm {
                display_id, race, ..
            } => format!("Character {server_id} (race {race}) form display {display_id}"),
            Self::Player(player, _, _) => format!("Character {server_id} (race {})", player.race),
        }
    }

    /// A player's body model: its race and sex.
    pub fn player_model(&self) -> Option<(u8, u8)> {
        match self {
            Self::Player(player, _, _) => Some((player.race, player.appearance.sex)),
            Self::Creature { .. } | Self::ShapeshiftForm { .. } => None,
        }
    }
}

fn transfer_player_playback(previous: &Gd<Node3D>, replacement: &Gd<Node3D>) -> Result<(), String> {
    let mut old_animation = previous
        .try_get_node_as::<WowAnimationPlayer>("M2Animation")
        .ok_or("Previous player visual has no bone animation")?;
    let mut new_animation = replacement
        .try_get_node_as::<WowAnimationPlayer>("M2Animation")
        .ok_or("Replacement player visual has no bone animation")?;
    new_animation.set_process(old_animation.is_processing());
    new_animation
        .bind_mut()
        .transfer_playback_from(&mut old_animation.bind_mut())
}

/// Two workers: one unit's cold extraction does not hold up the next.
const WORKERS: usize = 2;

/// What a worker loads for one unit visual.
enum VisualRequest {
    Creature {
        display_id: u32,
        items: EquipmentAppearance,
        sheath: SheathState,
        form_customization: Option<FormCustomizationKey>,
    },
    Player(
        CharacterVisual,
        EquipmentAppearance,
        Option<shared::guild_creation::GuildTabardDesign>,
    ),
}

/// A unit visual with its file work done: `WorldModels::build_visual` makes its nodes.
pub(crate) enum VisualParts {
    Creature {
        display_id: u32,
        /// The replicated virtual items the gear was resolved from (a template's key).
        items: EquipmentAppearance,
        display: CreatureDisplay,
        form_customization: Option<FormCustomizationKey>,
        npc: Option<PreparedNpc>,
        gear: CreatureGear,
        model: CreatureModelParts,
    },
    Player(PlayerParts),
}

impl VisualParts {
    pub fn ribbon_models(&self, data_root: &std::path::Path) -> UnitModelParts {
        let creature = match self {
            Self::Creature { model, .. } if !model.model.model.ribbon_emitters.is_empty() => {
                Some(model.model.clone())
            }
            _ => None,
        };
        let models: Vec<_> = match self {
            Self::Creature { gear, .. } => gear
                .items
                .iter()
                .map(|(model, _)| model)
                .chain(&gear.armor_models)
                .collect(),
            Self::Player(parts) => parts.runtime_models().iter().collect(),
        };
        let items = models
            .into_iter()
            .filter_map(|model| {
                match crate::assets::creature::cached_model(data_root, model.product, model.fdid) {
                    Ok(Some(cached)) if !cached.model.ribbon_emitters.is_empty() => {
                        Some((model.slot, cached))
                    }
                    Ok(_) => None,
                    Err(error) => {
                        godot_error!("Equipment ribbon model: {error}");
                        None
                    }
                }
            })
            .collect();
        (creature, items)
    }

    /// The particle emitters of a creature's display model (the model `build_visual`
    /// names `NpcModel`); `None` for players and emitterless models.
    pub fn particles(&self) -> Option<std::rc::Rc<crate::particles::ModelParticles>> {
        match self {
            Self::Creature { display, model, .. } => {
                crate::particles::ModelParticles::from_cached(display.model_fdid, &model.model)
                    .unwrap_or_else(|error| {
                        godot_error!("Creature particle model: {error}");
                        None
                    })
            }
            Self::Player(_) => None,
        }
    }

    /// The particle emitters of the item models the visual attaches (a creature's virtual
    /// items and armor models, a player's equipment), by the slot their node is named for.
    pub fn item_particles(
        &self,
        data_root: &std::path::Path,
    ) -> Vec<(EquipmentSlot, std::rc::Rc<crate::particles::ModelParticles>)> {
        let models: Vec<_> = match self {
            Self::Creature { gear, .. } => gear
                .items
                .iter()
                .map(|(model, _)| model)
                .chain(&gear.armor_models)
                .collect(),
            Self::Player(parts) => parts.runtime_models().iter().collect(),
        };
        models
            .into_iter()
            .filter_map(|model| {
                let cached = match crate::assets::creature::cached_model(
                    data_root,
                    model.product,
                    model.fdid,
                ) {
                    Ok(cached) => cached?,
                    Err(error) => {
                        godot_error!("Equipment particle model: {error}");
                        return None;
                    }
                };
                let particles =
                    match crate::particles::ModelParticles::from_cached(model.fdid, &cached) {
                        Ok(particles) => particles?,
                        Err(error) => {
                            godot_error!("Equipment particle model: {error}");
                            return None;
                        }
                    };
                Some((model.slot, particles))
            })
            .collect()
    }
}

/// The catalogs unit visuals read, shared by the main thread and the workers; each
/// loads once, on a worker at startup, so no frame waits for it.
const CREATURE_DISPLAY_CACHE_OVERRIDE: &str = "GAME_ENGINE_CREATURE_DISPLAY_CACHE_PATH";

struct VisualCatalogs {
    data_root: PathBuf,
    display_cache_path: PathBuf,
    /// The creature display cache, opened on first use.
    displays: Mutex<Option<Connection>>,
    appearances: Mutex<NpcAppearances>,
    /// Creature pose and gear rows; an error stays.
    gear: OnceLock<Result<NpcGearData, String>>,
    outfit: OutfitData,
}

impl VisualCatalogs {
    fn gear(&self) -> Result<&NpcGearData, String> {
        self.gear
            .get_or_init(|| {
                let dir = self.data_root.join("db2/active");
                NpcGearData::load(&dir).map_err(|error| format!("NPC pose and gear: {error}"))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn query_display(
        &self,
        display_id: u32,
        form_customization: Option<FormCustomizationKey>,
    ) -> Result<CreatureDisplay, String> {
        let path = &self.display_cache_path;
        let mut displays = self.displays.lock().expect("creature display catalog");
        if displays.is_none() {
            let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                .map_err(|error| format!("Cannot open {}: {error}", path.display()))?;
            *displays = Some(connection);
        }
        let connection = displays.as_ref().expect("Catalog opened above");
        let queried = match form_customization {
            Some(form) => query_display_for_form(connection, display_id, form.race, form.class),
            None => query_display(connection, display_id),
        };
        queried
            .map_err(|error| {
                format!(
                    "Cannot query display {display_id} in {}: {error}",
                    path.display()
                )
            })?
            .ok_or_else(|| {
                format!(
                    "Creature display {display_id} absent from {}",
                    path.display()
                )
            })
    }

    fn load(&self, request: VisualRequest) -> Result<VisualParts, String> {
        match request {
            VisualRequest::Creature {
                display_id,
                items,
                sheath,
                form_customization,
            } => self.load_creature(display_id, &items, sheath, form_customization),
            VisualRequest::Player(player, equipment, tabard) => {
                // The main thread places an arrived visual's weapons from these rows.
                self.gear()?;
                Ok(VisualParts::Player(prepare_player_parts(
                    &self.data_root,
                    &player,
                    &equipment,
                    tabard,
                )?))
            }
        }
    }

    fn load_creature(
        &self,
        display_id: u32,
        items: &EquipmentAppearance,
        sheath: SheathState,
        form_customization: Option<FormCustomizationKey>,
    ) -> Result<VisualParts, String> {
        let display = self.query_display(display_id, form_customization)?;
        let armor = self.gear()?.display_armor(display_id)?;
        let mut appearances = self.appearances.lock().expect("NPC appearances");
        let npc = appearances.prepare(
            &self.data_root,
            display_id,
            display.source_product,
            |appearance| {
                if appearance.baked_texture_fdid.is_some() {
                    load_baked_equipment_appearance(
                        &armor,
                        &self.outfit,
                        appearance.race,
                        appearance.sex,
                    )
                } else {
                    resolve_equipment_appearance(
                        &armor,
                        &self.outfit,
                        appearance.race,
                        appearance.sex,
                    )
                }
            },
        )?;
        let extra_geosets = if display.uses_display_geosets && npc.is_none() {
            Some(appearances.display_geosets(&self.data_root, display_id)?)
        } else {
            None
        };
        drop(appearances);
        let (race, sex) = npc.as_ref().map_or((0, 0), |npc| (npc.race, npc.sex));
        let gear = CreatureGear {
            extra_geosets,
            armor_models: npc
                .as_ref()
                .map_or_else(Vec::new, |npc| npc.armor.runtime_models.clone()),
            items: self.virtual_item_models(display_id, items, sheath, race, sex)?,
        };
        let model = prepare_creature_model(&self.data_root, &display, &gear)?;
        Ok(VisualParts::Creature {
            display_id,
            items: items.clone(),
            display,
            form_customization,
            npc,
            gear,
            model,
        })
    }

    /// Each virtual item's models with the attachment `sheath` places it on; an item
    /// that does not resolve is reported and left out.
    fn virtual_item_models(
        &self,
        display_id: u32,
        items: &EquipmentAppearance,
        sheath: SheathState,
        race: u8,
        sex: u8,
    ) -> Result<
        Vec<(
            crate::equipment_appearance_data::RuntimeModelAppearance,
            Option<u32>,
        )>,
        String,
    > {
        let gear = self.gear()?;
        let mut models = Vec::new();
        for entry in &items.entries {
            let attachment = gear.virtual_item_placement(entry, sheath);
            let single = EquipmentAppearance {
                entries: vec![entry.clone()],
            };
            match resolve_equipment_appearance(&single, &self.outfit, race, sex) {
                Ok(resolved) => models.extend(
                    resolved
                        .runtime_models
                        .into_iter()
                        .map(|model| (model, attachment)),
                ),
                Err(error) => {
                    godot_error!(
                        "Creature display {display_id} virtual item {:?}: {error}",
                        entry.item_id
                    );
                }
            }
        }
        Ok(models)
    }
}

/// Unit visuals: workers do the file work of each requested appearance (extraction,
/// parsing, texture composition and decoding) and the main thread makes its nodes.
pub(crate) struct WorldModels {
    catalogs: Arc<VisualCatalogs>,
    player_displays: PlayerDisplayCache,
    loader: AssetLoader<u64, VisualParts>,
    /// Requests the workers have not taken yet, by request ID.
    requests: Arc<Mutex<HashMap<u64, VisualRequest>>>,
    next_request: u64,
    /// World creature visuals by display and gear (`build_world_visual`).
    templates: RefCell<Vec<CreatureTemplate>>,
    /// Requests a template answered without a worker load, for the next `poll`.
    template_hits: Vec<(u64, VisualParts)>,
}

impl WorldModels {
    pub fn data_root(&self) -> &std::path::Path {
        &self.catalogs.data_root
    }

    pub fn new(data_root: PathBuf) -> Self {
        let display_cache_path = std::env::var_os(CREATURE_DISPLAY_CACHE_OVERRIDE)
            .map(PathBuf::from)
            .unwrap_or_else(|| data_root.join("cache/creature_display.sqlite"));
        let catalogs = Arc::new(VisualCatalogs {
            outfit: OutfitData::load(&data_root),
            data_root,
            display_cache_path,
            displays: Mutex::new(None),
            appearances: Mutex::new(NpcAppearances::default()),
            gear: OnceLock::new(),
        });
        let requests: Arc<Mutex<HashMap<u64, VisualRequest>>> = Arc::default();
        let loader = {
            let catalogs = Arc::clone(&catalogs);
            let requests = Arc::clone(&requests);
            AssetLoader::new("unit-visuals", WORKERS, move |id: &u64| {
                let request = requests
                    .lock()
                    .expect("unit visual requests")
                    .remove(id)
                    .expect("each request is loaded once");
                catalogs.load(request)
            })
        };
        let warm = Arc::clone(&catalogs);
        loader.run(
            move || {
                if let Err(error) = warm.gear() {
                    godot_error!("{error}");
                }
            },
            Priority::Now,
        );
        Self {
            catalogs,
            player_displays: None,
            loader,
            requests,
            next_request: 0,
            templates: RefCell::default(),
            template_hits: Vec::new(),
        }
    }

    /// Offline native preview follows the same source-selected worker/build path as world units.
    pub(crate) fn load_display_preview(&self, display_id: u32) -> Result<Gd<Node3D>, String> {
        let parts = self.catalogs.load_creature(
            display_id,
            &EquipmentAppearance::default(),
            SheathState::Unarmed,
            None,
        )?;
        self.build_visual(parts, None)
    }

    /// `display_id` holding `items` placed for `sheath`, as a world unit shows it
    /// (`build_world_visual`).
    pub(crate) fn load_world_display(
        &self,
        display_id: u32,
        items: &EquipmentAppearance,
        sheath: SheathState,
    ) -> Result<Gd<Node3D>, String> {
        let parts = self
            .catalogs
            .load_creature(display_id, items, sheath, None)?;
        self.build_world_visual(parts, None, None)
    }

    /// Native player display from the same build-pinned ChrModel rows as unit voices.
    pub fn player_native_display(&mut self, player: &CharacterVisual) -> Result<u32, String> {
        let dir = self.catalogs.data_root.join("db2/active");
        let displays = self
            .player_displays
            .get_or_insert_with(|| game_engine_core::spell_visual::player_displays(&dir))
            .as_ref()
            .map_err(Clone::clone)?;
        displays
            .get(&(player.race, player.appearance.sex))
            .copied()
            .ok_or_else(|| {
                format!(
                    "Missing ChrModel display for race {} sex {}",
                    player.race, player.appearance.sex
                )
            })
    }

    /// The build-pinned DB2 pose and gear rows (`NpcGearData`) once the startup worker
    /// has loaded them; `None` until then, so no frame waits for the load.
    pub fn loaded_gear(&self) -> Result<Option<&NpcGearData>, String> {
        let loaded = self.catalogs.gear.get();
        loaded
            .map(|gear| gear.as_ref().map_err(Clone::clone))
            .transpose()
    }

    /// The gear rows for a unit whose visual has arrived: every visual load reads them.
    pub fn visual_gear(&self) -> Result<&NpcGearData, String> {
        self.loaded_gear()?
            .ok_or_else(|| "NPC pose and gear rows not loaded before a unit visual".into())
    }

    #[cfg(test)]
    fn outfit(&self) -> &OutfitData {
        &self.catalogs.outfit
    }

    /// Where each of a creature's virtual item models goes under `sheath`.
    pub fn virtual_item_placements(
        &mut self,
        items: &EquipmentAppearance,
        sheath: SheathState,
    ) -> Result<Vec<(EquipmentSlot, Option<u32>)>, String> {
        Ok(virtual_item_placements(self.visual_gear()?, items, sheath))
    }

    /// Where a player's weapons sit under `sheath` (see [`player_weapon_placements`]).
    pub fn player_weapon_placements(
        &mut self,
        equipment: &EquipmentAppearance,
        sheath: SheathState,
    ) -> Result<Vec<(EquipmentSlot, Option<u32>)>, String> {
        Ok(player_weapon_placements(
            self.visual_gear()?,
            equipment,
            sheath,
        ))
    }

    /// A world visual may reuse parts whose prepared appearance lives in its template.
    /// Only `build_world_visual` can consume those parts without rebuilding the body.
    pub fn request_world(&mut self, appearance: &UnitAppearance, sheath: SheathState) -> u64 {
        let template_parts = match appearance {
            UnitAppearance::Creature { display_id, items } => {
                self.template_parts(*display_id, items, sheath, None)
            }
            UnitAppearance::ShapeshiftForm {
                display_id,
                race,
                class,
                items,
            } => {
                let customization = FormCustomizationKey {
                    race: *race,
                    class: *class,
                };
                self.template_parts(*display_id, items, sheath, Some(customization))
            }
            UnitAppearance::Player(..) => None,
        };
        let Some(parts) = template_parts else {
            return self.request(appearance, sheath);
        };
        let id = self.next_request;
        self.next_request += 1;
        self.template_hits.push((id, parts));
        id
    }

    /// Load complete visual parts, including prepared NPC textures, for `build_visual`.
    /// Detached portraits cannot borrow a world's template materials or appearance.
    /// Players load ahead of creatures: world entry waits for the local player.
    pub fn request(&mut self, appearance: &UnitAppearance, sheath: SheathState) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        let (request, priority) = match appearance {
            UnitAppearance::Creature { display_id, items } => (
                VisualRequest::Creature {
                    display_id: *display_id,
                    items: items.clone(),
                    sheath,
                    form_customization: None,
                },
                Priority::Later,
            ),
            UnitAppearance::ShapeshiftForm {
                display_id,
                race,
                class,
                items,
            } => (
                VisualRequest::Creature {
                    display_id: *display_id,
                    items: items.clone(),
                    sheath,
                    form_customization: Some(FormCustomizationKey {
                        race: *race,
                        class: *class,
                    }),
                },
                Priority::Later,
            ),
            UnitAppearance::Player(player, equipment, tabard) => (
                VisualRequest::Player(player.clone(), equipment.clone(), *tabard),
                Priority::Now,
            ),
        };
        self.requests
            .lock()
            .expect("unit visual requests")
            .insert(id, request);
        self.loader.request(id, priority);
        id
    }

    /// Requested visuals whose file work finished since the last call, and those a
    /// template answered.
    pub fn poll(&mut self) -> Vec<(u64, Result<VisualParts, String>)> {
        let mut ready = self.loader.poll();
        ready.extend(
            self.template_hits
                .drain(..)
                .map(|(id, parts)| (id, Ok(parts))),
        );
        ready
    }

    /// Main thread: the parts of a creature visual an earlier unit with `display_id` and
    /// the replicated virtual items `items` made a template of, its items placed for
    /// `sheath`. Its load needs no worker: the worker's file work, NPC texture compositing
    /// and decoding would all be discarded for the template's instance.
    fn template_parts(
        &self,
        display_id: u32,
        items: &EquipmentAppearance,
        sheath: SheathState,
        form_customization: Option<FormCustomizationKey>,
    ) -> Option<VisualParts> {
        let templates = self.templates.borrow();
        let source = templates
            .iter()
            .find(|template| template.made_for(display_id, items, form_customization))?
            .source();
        let placements = virtual_item_placements(
            self.visual_gear()
                .expect("a template's visual loaded the gear rows"),
            items,
            sheath,
        );
        let mut gear = source.gear.clone();
        for (item, attachment) in &mut gear.items {
            if let Some((_, placed)) = placements.iter().find(|(slot, _)| *slot == item.slot) {
                *attachment = *placed;
            }
        }
        Some(VisualParts::Creature {
            display_id,
            items: items.clone(),
            display: source.display,
            form_customization,
            npc: None,
            gear,
            model: CreatureModelParts {
                model: Arc::clone(&source.model),
                textures: Vec::new(),
            },
        })
    }

    /// Main thread: the nodes of `parts`; a player visual replacing `previous_player`
    /// continues its playback.
    pub fn build_visual(
        &self,
        parts: VisualParts,
        previous_player: Option<&Gd<Node3D>>,
    ) -> Result<Gd<Node3D>, String> {
        match parts {
            VisualParts::Creature {
                display_id,
                display,
                npc,
                gear,
                model,
                ..
            } => self.build_creature_visual(display_id, &display, npc, &gear, model),
            VisualParts::Player(parts) => self.build_player_visual(parts, previous_player),
        }
    }

    /// Main thread: a world unit's visual. A creature whose display and gear an earlier
    /// world unit had instantiates that unit's template; its first visual is built and
    /// becomes the template. Its materials are shared with the other units of the
    /// template, so only the world, which binds them all alike, takes these visuals.
    /// `built` is the visual a staged build made of `parts`, whose template is made
    /// (`make_template`).
    pub fn build_world_visual(
        &self,
        parts: VisualParts,
        previous_player: Option<&Gd<Node3D>>,
        built: Option<Gd<Node3D>>,
    ) -> Result<Gd<Node3D>, String> {
        let VisualParts::Creature {
            display_id,
            items,
            form_customization,
            gear,
            ..
        } = &parts
        else {
            return self.build_visual(parts, previous_player);
        };
        let (display_id, gear) = (*display_id, gear.clone());
        if let Some(visual) = built {
            self.discard(parts);
            return Ok(visual);
        }
        if let Some(template) = self
            .templates
            .borrow_mut()
            .iter_mut()
            .find(|template| template.matches(display_id, &gear, *form_customization))
        {
            let _span = crate::profile::span(|| "creature.template_instance".to_owned());
            template.add_key(items);
            self.discard(parts);
            return template.instance(&gear);
        }
        let (source, items) = template_source(&parts).expect("a creature visual's parts");
        let visual = self.build_visual(parts, None)?;
        if let Err(error) = self.add_template(source, items, &visual) {
            visual.free();
            return Err(error);
        }
        Ok(visual)
    }

    /// Main thread: makes the template of `visual`, the first visual built of the
    /// creature `parts`, before it enters the scene tree.
    pub fn make_template(&self, parts: &VisualParts, visual: &Gd<Node3D>) -> Result<(), String> {
        let (source, items) =
            template_source(parts).ok_or("Only creature visuals have templates")?;
        self.add_template(source, items, visual)
    }

    fn add_template(
        &self,
        source: TemplateSource,
        items: EquipmentAppearance,
        visual: &Gd<Node3D>,
    ) -> Result<(), String> {
        let _span = crate::profile::span(|| "creature.template".to_owned());
        let display_id = source.display_id;
        let template = CreatureTemplate::of(source, items, visual)
            .map_err(|error| format!("Creature display {display_id} template: {error}"))?;
        self.templates.borrow_mut().push(template);
        Ok(())
    }

    /// Drop every creature template (`assets::release_map_resource_caches`).
    pub fn release_templates(&mut self) {
        self.templates.get_mut().clear();
    }

    /// Whether `parts` is a creature visual no template makes yet: its first visual
    /// is built in parts (`start_build`) before it becomes the template.
    pub fn needs_build(&self, parts: &VisualParts) -> bool {
        let VisualParts::Creature {
            display_id,
            form_customization,
            gear,
            ..
        } = parts
        else {
            return false;
        };
        !self
            .templates
            .borrow()
            .iter()
            .any(|template| template.matches(*display_id, gear, *form_customization))
    }

    /// Whether the creature visuals `a` and `b` instantiate one template.
    pub fn shares_template(a: &VisualParts, b: &VisualParts) -> bool {
        match (a, b) {
            (
                VisualParts::Creature {
                    display_id,
                    form_customization,
                    gear,
                    ..
                },
                VisualParts::Creature {
                    display_id: other_id,
                    form_customization: other_form_customization,
                    gear: other_gear,
                    ..
                },
            ) => {
                display_id == other_id
                    && form_customization == other_form_customization
                    && CreatureTemplate::same_models(gear, other_gear)
            }
            _ => false,
        }
    }

    /// Main thread: inserts the decoded textures of the creature visual `parts` and builds
    /// its body, the first part of its build (`CreatureBuild`); `parts` keeps what the
    /// later parts and the attach read.
    pub fn start_build(&self, parts: &mut VisualParts) -> Result<CreatureBuild, String> {
        let VisualParts::Creature {
            display,
            npc,
            gear,
            model,
            ..
        } = parts
        else {
            return Err("Only creature visuals are built in parts".to_owned());
        };
        insert_decoded_textures(std::mem::take(&mut model.textures))?;
        let appearance = npc
            .take()
            .map(|npc| npc.appearance.into_prepared())
            .transpose()?;
        let _span = crate::profile::span(|| "creature.build_model".to_owned());
        CreatureBuild::body(
            &self.catalogs.data_root,
            display,
            &model.model,
            appearance.as_ref(),
            gear,
        )
    }

    /// Main thread: the next part of the build of the creature visual `parts`, an item,
    /// or once every item is attached, the visual.
    pub fn continue_build(
        &self,
        parts: &VisualParts,
        mut build: CreatureBuild,
    ) -> Result<BuildStep, String> {
        let VisualParts::Creature {
            display_id,
            display,
            model,
            ..
        } = parts
        else {
            build.free();
            return Err("Only creature visuals are built in parts".to_owned());
        };
        match build.attach_next(&self.catalogs.data_root, &model.model) {
            Ok(true) => Ok(BuildStep::Building(build)),
            Ok(false) => {
                let (built, missing) = build.finish();
                creature_visual(*display_id, display, &model.model, built, missing)
                    .map(BuildStep::Built)
            }
            Err(error) => {
                build.free();
                Err(error)
            }
        }
    }

    /// Main thread: keep the textures a discarded visual's worker decoded, as no other
    /// worker decodes them again.
    pub fn discard(&self, parts: VisualParts) {
        let textures = match parts {
            VisualParts::Creature { model, .. } => model.textures,
            VisualParts::Player(parts) => parts.into_textures(),
        };
        if let Err(error) = insert_decoded_textures(textures) {
            godot_error!("{error}");
        }
    }

    fn build_player_visual(
        &self,
        parts: PlayerParts,
        previous_player: Option<&Gd<Node3D>>,
    ) -> Result<Gd<Node3D>, String> {
        let catalogs = &self.catalogs;
        let body = parts.model();
        let mut model = build_player_model(&catalogs.data_root, parts)?;
        if model.has_meta(M2_ABOVE_CHARACTER_META) {
            let anchor = model.get_meta(M2_ABOVE_CHARACTER_META);
            model.set_meta(NAMEPLATE_ANCHOR_META, &anchor);
        }
        if let Err(error) = merge_shown_batches(&model, &body) {
            model.free();
            return Err(error);
        }
        model.set_name("PlayerModel");
        // Its weapons are placed for the sheath state by the sync that follows the attach.
        if let Some(previous) = previous_player
            && let Err(error) = transfer_player_playback(previous, &model)
        {
            model.free();
            return Err(error);
        }
        Ok(model)
    }

    fn build_creature_visual(
        &self,
        display_id: u32,
        display: &CreatureDisplay,
        npc: Option<PreparedNpc>,
        gear: &CreatureGear,
        parts: CreatureModelParts,
    ) -> Result<Gd<Node3D>, String> {
        insert_decoded_textures(parts.textures)?;
        let appearance = npc.map(|npc| npc.appearance.into_prepared()).transpose()?;
        let span = crate::profile::span(|| "creature.build_model".to_owned());
        let (model, missing) = build_creature_model(
            &self.catalogs.data_root,
            display,
            &parts.model,
            appearance.as_ref(),
            gear,
        )?;
        drop(span);
        creature_visual(display_id, display, &parts.model, model, missing)
    }
}

/// What the template of a creature visual built of `parts` keeps, and the replicated
/// virtual items it is first made for.
fn template_source(parts: &VisualParts) -> Option<(TemplateSource, EquipmentAppearance)> {
    let VisualParts::Creature {
        display_id,
        items,
        display,
        form_customization,
        gear,
        model,
        ..
    } = parts
    else {
        return None;
    };
    let source = TemplateSource {
        display_id: *display_id,
        form_customization: *form_customization,
        display: *display,
        model: Arc::clone(&model.model),
        gear: gear.clone(),
    };
    Some((source, items.clone()))
}

/// What `WorldModels::continue_build` made: the build with an item more, or its visual.
pub enum BuildStep {
    Building(CreatureBuild),
    Built(Gd<Node3D>),
}

/// The visual root of the creature model `model` built of display `display_id`, its
/// shown batches merged; `missing` is the texture FDIDs the build did not find.
fn creature_visual(
    display_id: u32,
    display: &CreatureDisplay,
    parsed: &CachedModel,
    mut model: Gd<Node3D>,
    missing: PackedInt32Array,
) -> Result<Gd<Node3D>, String> {
    if !missing.is_empty() {
        godot_warn!("Creature display {display_id} missing texture FDIDs: {missing:?}");
    }
    let span = crate::profile::span(|| "creature.merge".to_owned());
    if let Err(error) = merge_shown_batches(&model, parsed) {
        model.free();
        return Err(error);
    }
    drop(span);
    model.set_name("NpcModel");
    let scale = if display.scale_milli == 0 {
        1.0
    } else {
        display.scale_milli as f32 / 1000.0
    };
    let mut visual = Node3D::new_alloc();
    visual.set_name("NpcVisualRoot");
    visual.set_meta("creature_display_id", &Variant::from(display_id));
    let visual_scale = scale.max(0.01);
    let fallback_height = match display.nameplate_anchor(&parsed.model) {
        NpcNameplateAnchor::PlayerName => None,
        NpcNameplateAnchor::ModelHeight(height) => Some(height),
        // This offset is in the actor's space; cancel the visual root's extra scale.
        NpcNameplateAnchor::ObjectHeight(height) => Some(height / visual_scale),
    };
    if let Some(height) = fallback_height {
        visual.set_meta(NAMEPLATE_ANCHOR_META, &(Vector3::UP * height).to_variant());
    }
    visual.set_scale(Vector3::ONE * visual_scale);
    visual.set_meta(
        "pet_instance_scale",
        &Variant::from(display.pet_instance_scale_milli as f32 / 1000.0),
    );
    visual.set_rotation(Vector3::new(0.0, -FRAC_PI_2, 0.0));
    visual.add_child(&model);
    Ok(visual)
}

/// A world unit's geosets are settled once its model is built: its opaque batches that
/// bind identical materials draw as one (`batch_merge`).
fn merge_shown_batches(model: &Gd<Node3D>, parsed: &CachedModel) -> Result<(), String> {
    crate::assets::batch_merge::merge_shown_batches(
        model,
        &parsed.model,
        &parsed.path.to_string_lossy(),
    )
}

/// Where each of a creature's virtual item models goes under `sheath`.
pub(crate) fn virtual_item_placements(
    gear: &NpcGearData,
    items: &EquipmentAppearance,
    sheath: SheathState,
) -> Vec<(EquipmentSlot, Option<u32>)> {
    items
        .entries
        .iter()
        .flat_map(|entry| {
            let attachment = gear.virtual_item_placement(entry, sheath);
            visual_slot_to_runtime_slots(entry.slot)
                .into_iter()
                .map(move |slot| (slot, attachment))
        })
        .collect()
}

/// Where a player's weapons sit under `sheath`: drawn in the hands or at their
/// `Item.SheatheType` place, as a creature's virtual items. Armor stays where it is.
pub(crate) fn player_weapon_placements(
    gear: &NpcGearData,
    equipment: &EquipmentAppearance,
    sheath: SheathState,
) -> Vec<(EquipmentSlot, Option<u32>)> {
    equipment
        .entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.slot,
                EquipmentVisualSlot::MainHand
                    | EquipmentVisualSlot::OffHand
                    | EquipmentVisualSlot::Ranged
            )
        })
        .flat_map(|entry| {
            let attachment = gear.player_weapon_placement(entry, sheath);
            visual_slot_to_runtime_slots(entry.slot)
                .into_iter()
                .map(move |slot| (slot, attachment))
        })
        .collect()
}

/// Move a creature visual's virtual item models to their `placements`.
pub(crate) fn place_virtual_items(
    visual: &Gd<Node3D>,
    placements: &[(EquipmentSlot, Option<u32>)],
) -> Result<(), String> {
    let model = visual
        .try_get_node_as::<Node3D>("NpcModel")
        .ok_or("Creature visual has no NpcModel")?;
    place_items(&model, placements)
}

/// Move a model's item models to their `placements`.
pub(crate) fn place_items(
    model: &Gd<Node3D>,
    placements: &[(EquipmentSlot, Option<u32>)],
) -> Result<(), String> {
    for &(slot, attachment) in placements {
        place_equipment(model, slot, attachment)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The main thread reads the gear rows without waiting for their startup load; the
    /// first replicated unit at world entry used to wait for the whole 28 MB parse.
    #[test]
    fn gear_rows_are_read_without_waiting_for_their_load() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let models = WorldModels::new(data_root);
        let started = std::time::Instant::now();
        let first = models.loaded_gear().map(|gear| gear.is_some());
        let waited = started.elapsed();
        assert!(
            waited < std::time::Duration::from_millis(50),
            "waited {waited:?}"
        );
        assert_eq!(first, Ok(false), "the startup load is still parsing");
        models.catalogs.gear().expect("gear rows");
        assert!(models.loaded_gear().expect("gear rows").is_some());
    }

    #[test]
    fn player_model_display_native_identity_uses_authored_chrmodel_rows() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut models = WorldModels::new(data_root.clone());
        let mut player = CharacterVisual {
            race: 1,
            class: 11,
            appearance: Default::default(),
        };
        assert_eq!(models.player_native_display(&player).unwrap(), 57899);
        player.appearance.sex = 1;
        assert_eq!(models.player_native_display(&player).unwrap(), 56658);
        player.race = 0;
        assert!(
            models
                .player_native_display(&player)
                .unwrap_err()
                .contains("race 0 sex 1")
        );
    }

    /// Stockade Guard display 2989 → CreatureDisplayInfoExtra 1274: its gloves, boots and
    /// tabard switch body geoset groups 4, 5/20 and 12 to their item variants; the shirt,
    /// belt and pants textures are in the display's bake, not item models.
    #[test]
    fn stockade_guard_display_armor_resolves_to_body_geosets() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let models = WorldModels::new(data_root.clone());
        let armor = models.catalogs.gear().unwrap().display_armor(2989).unwrap();
        let resolved = resolve_equipment_appearance(&armor, models.outfit(), 1, 0).unwrap();
        for geoset in [(4, 2), (5, 2), (20, 2), (12, 2)] {
            assert!(
                resolved.outfit.geoset_overrides.contains(&geoset),
                "{geoset:?} in {:?}",
                resolved.outfit.geoset_overrides
            );
        }
        assert!(resolved.hidden_character_geoset_groups.is_empty());
    }

    #[test]
    fn survival_weapon_visual_swaps_the_gun_and_club_without_reequipping() {
        use shared::components::EquippedAppearanceEntry;
        use shared::item_data::ItemDefinitionSource;
        let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut models = WorldModels::new(data);
        models.catalogs.gear().expect("a loaded visual's gear rows");
        let entry = |slot, item_id, inventory_type| EquippedAppearanceEntry {
            slot,
            item_id: Some(item_id),
            inventory_type,
            definition_source: Some(ItemDefinitionSource::Retail),
            display_info_id: None,
            hidden: false,
        };
        let equipment = EquipmentAppearance {
            entries: vec![
                entry(EquipmentVisualSlot::MainHand, 2130, 13), // Club (hip).
                entry(EquipmentVisualSlot::Ranged, 156940, 26), // Snubnose Blunderbuss (back).
            ],
        };
        let mut place = |sheath| models.player_weapon_placements(&equipment, sheath).unwrap();
        assert_eq!(
            place(SheathState::Ranged),
            [
                (EquipmentSlot::MainHand, Some(32)),
                (EquipmentSlot::Ranged, Some(1))
            ]
        );
        assert_eq!(
            place(SheathState::Melee),
            [
                (EquipmentSlot::MainHand, Some(1)),
                (EquipmentSlot::Ranged, Some(26))
            ]
        );
        assert_eq!(
            place(SheathState::Unarmed),
            [
                (EquipmentSlot::MainHand, Some(32)),
                (EquipmentSlot::Ranged, Some(26))
            ]
        );
    }

    /// The mage starter set (showcase gear.json): Bent Staff 35 (InventoryType 17,
    /// SheatheType 2) sits on the back (30) while sheathed and in the right hand (1)
    /// when drawn; the robe and the rest of the armor are not moved.
    #[test]
    fn a_player_staff_is_sheathed_on_the_back() {
        use shared::components::{EquipmentVisualSlot, EquippedAppearanceEntry};
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut models = WorldModels::new(data_root.clone());
        // Placements read the gear rows; wait for the startup load, as a visual load does.
        models.catalogs.gear().expect("gear rows");
        let item = |slot, item_id, inventory_type| EquippedAppearanceEntry {
            slot,
            item_id: Some(item_id),
            display_info_id: None,
            inventory_type,
            hidden: false,
            definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
        };
        let mage = EquipmentAppearance {
            entries: vec![
                item(EquipmentVisualSlot::MainHand, 35, 17),
                item(EquipmentVisualSlot::Feet, 55, 8),
                item(EquipmentVisualSlot::Chest, 56, 20),
                item(EquipmentVisualSlot::Legs, 1395, 7),
                item(EquipmentVisualSlot::Shirt, 6096, 4),
            ],
        };
        let mut placements = |sheath| models.player_weapon_placements(&mage, sheath).unwrap();
        assert_eq!(
            placements(SheathState::Unarmed),
            [(EquipmentSlot::MainHand, Some(30))]
        );
        assert_eq!(
            placements(SheathState::Melee),
            [(EquipmentSlot::MainHand, Some(1))]
        );
    }

    #[test]
    fn survival_chop_moves_the_equipped_axe_to_the_right_palm_and_back() {
        use game_engine_network::replica::Replica;
        use shared::components::{EquippedAppearanceEntry, Player};
        use shared::item_data::ItemDefinitionSource;
        use shared::protocol::SurvivalChop;

        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut models = WorldModels::new(data_root);
        let gear = models.catalogs.gear().unwrap();
        assert_eq!(
            gear.pose_anim_id(&crate::world::chop_pose()).unwrap(),
            Some(136)
        );
        for (item_id, inventory_type, model, sheath) in
            [(853, 13, 144424, 32), (3189, 17, 144910, 26)]
        {
            let mut replica = Replica::for_tests();
            replica.insert(
                5,
                Player {
                    name: "Woodcutter".into(),
                    race: 1,
                    class: 1,
                    appearance: Default::default(),
                },
            );
            replica.insert(
                5,
                EquipmentAppearance {
                    entries: vec![EquippedAppearanceEntry {
                        slot: EquipmentVisualSlot::MainHand,
                        item_id: Some(item_id),
                        definition_source: Some(ItemDefinitionSource::Retail),
                        display_info_id: None,
                        inventory_type,
                        hidden: false,
                    }],
                },
            );
            fn placement(
                replica: &Replica,
                models: &mut WorldModels,
            ) -> Vec<(EquipmentSlot, Option<u32>)> {
                let player = replica.unit(5).unwrap();
                models
                    .player_weapon_placements(
                        player.get().unwrap(),
                        crate::world::unit_sheath(player),
                    )
                    .unwrap()
            }
            let equipment = replica.unit(5).unwrap().get().unwrap();
            let resolved = resolve_equipment_appearance(equipment, models.outfit(), 1, 0).unwrap();
            assert_eq!(resolved.runtime_models[0].slot, EquipmentSlot::MainHand);
            assert_eq!(resolved.runtime_models[0].fdid, model);
            assert_eq!(
                placement(&replica, &mut models),
                [(EquipmentSlot::MainHand, Some(sheath))]
            );
            replica.insert(5, SurvivalChop { period_ms: 1500 });
            assert_eq!(
                placement(&replica, &mut models),
                [(EquipmentSlot::MainHand, Some(1))]
            );
            replica.remove::<SurvivalChop>(5);
            assert_eq!(
                placement(&replica, &mut models),
                [(EquipmentSlot::MainHand, Some(sheath))]
            );
        }
    }

    /// Stockade Guard 46405's sword and shield leave the hands for the hip and back when
    /// sheathed; the rifleman's ranged copy of its rifle is not shown.
    #[test]
    fn virtual_item_placements_follow_the_sheath_state() {
        use shared::components::{EquipmentVisualSlot, EquippedAppearanceEntry};
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut models = WorldModels::new(data_root.clone());
        // Placements read the gear rows; wait for the startup load, as a visual load does.
        models.catalogs.gear().expect("gear rows");
        let item = |slot, item_id, inventory_type| EquippedAppearanceEntry {
            slot,
            item_id: Some(item_id),
            display_info_id: None,
            inventory_type,
            hidden: false,
            definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
        };
        let guard = EquipmentAppearance {
            entries: vec![
                item(EquipmentVisualSlot::MainHand, 5305, 13),
                item(EquipmentVisualSlot::OffHand, 1984, 14),
                item(EquipmentVisualSlot::Ranged, 12523, 26),
            ],
        };
        let placements = |models: &mut WorldModels, sheath| {
            models.virtual_item_placements(&guard, sheath).unwrap()
        };
        use EquipmentSlot::{MainHand, OffHand, Ranged};
        assert_eq!(
            placements(&mut models, SheathState::Melee),
            [(MainHand, Some(1)), (OffHand, Some(0)), (Ranged, None)]
        );
        assert_eq!(
            placements(&mut models, SheathState::Unarmed),
            [(MainHand, Some(32)), (OffHand, Some(28)), (Ranged, None)]
        );
        assert_eq!(
            placements(&mut models, SheathState::Ranged),
            [(MainHand, Some(32)), (OffHand, Some(28)), (Ranged, Some(1))]
        );
    }
}
