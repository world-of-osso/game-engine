//! Selected-player body appearance from authored customization and local CASC.

#[cfg(test)]
#[path = "player_tabard_tests.rs"]
mod tabard_tests;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex, OnceLock},
};

use crate::{
    equipment_appearance_data::{
        ResolvedEquipmentAppearance, RuntimeModelAppearance, resolve_equipment_appearance,
    },
    outfit_data::OutfitData,
};
use game_engine_core::{
    asset::{m2_bone_set::BoneSet, m2_texture},
    asset_product::{AssetProduct, AssetTexture},
    char_texture_data::CharTextureData,
    customization_data::{
        ChoiceBoneSet, ChoiceSkinnedModel, CustomizationChoice, CustomizationDb, selected_bone_set,
    },
    npc_appearance_assets::{load_compositor, load_customization_db},
    player_model_data::player_model_fdids,
};
use godot::{classes::Node3D, prelude::*};
use shared::components::{CharacterAppearance, CharacterVisual, EquipmentAppearance, Player};

use super::{
    appearance::{AppearanceParts, PreparedAppearance, load_authored_appearance_texture},
    build_model,
    creature::{
        CachedModel, DecodedTextures, authored_model_resolver, cache_model_textures,
        decode_new_textures, insert_decoded_textures, load_model_files, model_asset_root,
    },
    equipment::{attach_equipment, attach_skinned_models, prepare_equipment_model},
    player_bone_set::{install_bone_set, load_player_bone_set},
};

#[cfg(test)]
use super::appearance::load_appearance_texture;

type TexturePixels = (Vec<u8>, u32, u32);

struct PlayerChoices<'a> {
    choices: Vec<&'a CustomizationChoice>,
    #[cfg(test)]
    choice_ids: HashSet<u32>,
    materials: Vec<(u16, u32)>,
    geosets: Vec<(u16, u16)>,
    skinned_models: Vec<ChoiceSkinnedModel>,
}

fn select_player_choices<'a>(
    db: &'a CustomizationDb,
    race: u8,
    sex: u8,
    class: u8,
    appearance: &CharacterAppearance,
) -> Result<PlayerChoices<'a>, String> {
    db.options_for(race, sex)
        .ok_or_else(|| format!("missing player customization for race {race} sex {sex}"))?;
    let choices = crate::appearance_options::selected_choices(db, race, sex, class, appearance);
    let choice_ids: HashSet<_> = choices.iter().map(|choice| choice.id).collect();
    let materials = project_player_materials(&choices, &choice_ids);
    let geosets = project_player_geosets(&choices, &choice_ids);
    let skinned_models = project_player_skinned_models(&choices, &choice_ids);
    Ok(PlayerChoices {
        choices,
        #[cfg(test)]
        choice_ids,
        materials,
        geosets,
        skinned_models,
    })
}

/// Skinned models of the selected choices whose related choice, if any, is selected.
fn project_player_skinned_models(
    choices: &[&CustomizationChoice],
    choice_ids: &HashSet<u32>,
) -> Vec<ChoiceSkinnedModel> {
    choices
        .iter()
        .flat_map(|choice| &choice.skinned_models)
        .filter(|model| {
            model.related_choice_id == 0 || choice_ids.contains(&model.related_choice_id)
        })
        .copied()
        .collect()
}

fn project_player_materials(
    choices: &[&CustomizationChoice],
    choice_ids: &HashSet<u32>,
) -> Vec<(u16, u32)> {
    choices
        .iter()
        .flat_map(|choice| {
            choice.materials.iter().copied().chain(
                choice
                    .related_materials
                    .iter()
                    .filter(|related| choice_ids.contains(&related.related_choice_id))
                    .map(|related| (related.target_id, related.fdid)),
            )
        })
        .collect()
}

fn project_player_geosets(
    choices: &[&CustomizationChoice],
    choice_ids: &HashSet<u32>,
) -> Vec<(u16, u16)> {
    choices
        .iter()
        .flat_map(|choice| {
            choice.geosets.iter().copied().chain(
                choice
                    .related_geosets
                    .iter()
                    .filter(|related| choice_ids.contains(&related.related_choice_id))
                    .map(|related| (related.geoset_type, related.geoset_id)),
            )
        })
        .collect()
}

#[cfg(test)]
fn compose_player_pixels(
    compositor: &CharTextureData,
    choices: &PlayerChoices,
    item_textures: &[(u8, u32)],
    layout_id: u32,
    mut load: impl FnMut(u32) -> Result<TexturePixels, String>,
) -> Result<HashMap<u32, TexturePixels>, String> {
    let items: Vec<_> = item_textures
        .iter()
        .map(|&(section, fdid)| {
            (
                section,
                AssetTexture {
                    product: AssetProduct::Retail,
                    fdid,
                },
            )
        })
        .collect();
    compose_product_player_pixels(
        compositor,
        choices,
        AssetProduct::Retail,
        &items,
        layout_id,
        |texture| load(texture.fdid),
    )
}

fn compose_product_player_pixels(
    compositor: &CharTextureData,
    choices: &PlayerChoices,
    product: AssetProduct,
    item_textures: &[(u8, AssetTexture)],
    layout_id: u32,
    load: impl FnMut(AssetTexture) -> Result<TexturePixels, String>,
) -> Result<HashMap<u32, TexturePixels>, String> {
    let default_fdid = default_player_body_fdid(compositor, layout_id)?;
    let decoded = load_required_player_pixels(
        &choices.materials,
        product,
        item_textures,
        default_fdid,
        load,
    )?;
    let composed = compositor
        .composite_model_textures_with_item_loader(
            &choices.materials,
            item_textures,
            layout_id,
            default_fdid,
            |fdid| decoded.get(&AssetTexture { product, fdid }).cloned(),
            |texture| decoded.get(&texture).cloned(),
        )
        .ok_or_else(|| format!("cannot composite player texture layout {layout_id}"))?;
    let mut textures = HashMap::from([(1, composed.body)]);
    let type6 = select_player_head_pixels(
        compositor,
        &choices.materials,
        layout_id,
        composed.hair,
        composed.head,
    )?;
    if let Some(pixels) = type6 {
        textures.insert(6, pixels);
    }
    Ok(textures)
}

fn default_player_body_fdid(compositor: &CharTextureData, layout_id: u32) -> Result<u32, String> {
    let layout = compositor
        .layout(layout_id)
        .ok_or_else(|| format!("missing player texture layout {layout_id}"))?;
    m2_texture::default_fdid_for_type(1, layout.width == 2048 && layout.height == 1024, &[0, 0, 0])
        .ok_or_else(|| format!("missing default player body texture for layout {layout_id}"))
}

fn load_required_player_pixels(
    materials: &[(u16, u32)],
    product: AssetProduct,
    item_textures: &[(u8, AssetTexture)],
    default_fdid: u32,
    mut load: impl FnMut(AssetTexture) -> Result<TexturePixels, String>,
) -> Result<HashMap<AssetTexture, TexturePixels>, String> {
    let required: HashSet<AssetTexture> = materials
        .iter()
        .map(|&(_, fdid)| AssetTexture { product, fdid })
        .chain(item_textures.iter().map(|(_, texture)| *texture))
        .chain(std::iter::once(AssetTexture {
            product,
            fdid: default_fdid,
        }))
        .collect();
    required
        .into_iter()
        .map(|fdid| load(fdid).map(|pixels| (fdid, pixels)))
        .collect()
}

fn select_player_head_pixels(
    compositor: &CharTextureData,
    materials: &[(u16, u32)],
    layout_id: u32,
    hair: Option<TexturePixels>,
    head: Option<TexturePixels>,
) -> Result<Option<TexturePixels>, String> {
    if compositor.declares_hair(materials, layout_id) {
        Ok(Some(hair.ok_or(
            "declared player hair target 10 did not produce a texture",
        )?))
    } else {
        Ok(head)
    }
}

/// A player's body model parsed, its customization composed and equipment resolved,
/// and their textures decoded, off the main thread.
pub(crate) struct PlayerParts {
    model: Arc<CachedModel>,
    appearance: PlayerAppearanceParts,
    equipment: ResolvedEquipmentAppearance,
    textures: DecodedTextures,
    bone_set: Option<BoneSet>,
}

impl PlayerParts {
    /// The parsed body model the parts build.
    pub(crate) fn model(&self) -> Arc<CachedModel> {
        self.model.clone()
    }

    pub(crate) fn into_textures(self) -> DecodedTextures {
        self.textures
    }

    /// The equipment's attached item models.
    pub(crate) fn runtime_models(&self) -> &[RuntimeModelAppearance] {
        &self.equipment.runtime_models
    }
}

fn share_player_outfit_catalog(data_root: &Path) -> Arc<OutfitData> {
    static CATALOGS: LazyLock<Mutex<HashMap<PathBuf, Arc<OutfitData>>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut catalogs = CATALOGS.lock().expect("player outfit catalogs");
    Arc::clone(
        catalogs
            .entry(data_root.to_owned())
            .or_insert_with(|| Arc::new(OutfitData::load(data_root))),
    )
}

/// Read the default Retail item namespace from client start, before selection needs it.
pub(crate) fn warm_player_outfits(data_root: &Path) -> Result<(), String> {
    let _span = crate::profile::span(|| "player.outfits.prewarm".to_owned());
    share_player_outfit_catalog(data_root).load_owned_retail()?;
    Ok(())
}

/// Worker: everything `build_player_model` needs from files.
pub(crate) fn prepare_player_parts(
    data_root: &Path,
    player: &CharacterVisual,
    equipment: &EquipmentAppearance,
    tabard: Option<shared::guild_creation::GuildTabardDesign>,
) -> Result<PlayerParts, String> {
    let sex = player.appearance.sex;
    let fdid = player_model_fdid(data_root, player.race, sex)?
        .ok_or_else(|| format!("no player model for race {} sex {sex}", player.race))?;
    let product = game_engine_core::player_model_data::player_asset_product(player.race);
    let resolver = authored_model_resolver(data_root, product, fdid)?;
    let model = load_model_files(&resolver, data_root, fdid)?;
    let outfit = share_player_outfit_catalog(data_root);
    let equipment = if let Some(design) = tabard.filter(|_| {
        equipment
            .entries
            .iter()
            .any(|entry| crate::equipment_appearance_data::guild_tabard_tier(entry).is_some())
    }) {
        let catalog =
            game_engine_ui_model::guild_tabards::load_catalog_from(&data_root.join("db2/active"))?;
        crate::equipment_appearance_data::resolve_equipment_with_guild_tabard(
            equipment,
            &outfit,
            player.race,
            player.appearance.sex,
            (design, &catalog),
        )?
    } else {
        resolve_equipment_appearance(equipment, &outfit, player.race, player.appearance.sex)?
    };
    let appearance = prepare_player_appearance(data_root, player, &equipment, fdid)?;
    let bone_set = load_player_bone_set(data_root, product, &model.model, appearance.bone_set)?;
    let fdids = cache_model_textures(&resolver, data_root, &[0; 3], &model.model)?;
    let mut textures = decode_new_textures(model_asset_root(&model)?, &fdids)?;
    for item in &equipment.runtime_models {
        textures.extend(prepare_equipment_model(data_root, item)?);
    }
    for fdid in appearance
        .skinned_models
        .iter()
        .map(|model| model.collection_fdid)
    {
        let resolver = authored_model_resolver(data_root, product, fdid)?;
        let skin_fdids = [0; 3];
        // A model that cannot load is reported when it is attached.
        if let Ok(parts) = load_model_files(&resolver, data_root, fdid)
            && let Ok(item_fdids) =
                cache_model_textures(&resolver, data_root, &skin_fdids, &parts.model)
        {
            let decoded = decode_new_textures(model_asset_root(&parts)?, &item_fdids)?;
            textures.extend(decoded);
        }
    }
    Ok(PlayerParts {
        model,
        appearance,
        equipment,
        textures,
        bone_set,
    })
}

/// Main thread: the player model nodes of `parts` with its equipment and skinned models.
pub(crate) fn build_player_model(
    data_root: &Path,
    parts: PlayerParts,
) -> Result<Gd<Node3D>, String> {
    let product = parts.appearance.product;
    let span = crate::profile::span(|| "player.insert_textures".to_owned());
    insert_decoded_textures(parts.textures)?;
    drop(span);
    let span = crate::profile::span(|| "player.appearance_textures".to_owned());
    let prepared = parts.appearance.into_prepared()?;
    drop(span);
    let parsed = &parts.model.model;
    let path = GString::from(parts.model.path.to_string_lossy().as_ref());
    let span = crate::profile::span(|| "player.build_body".to_owned());
    let (mut model, missing) = build_model(parsed, &path, &[0; 3], Some(&prepared.body))?;
    drop(span);
    let _span = crate::profile::span(|| "player.attachments".to_owned());
    if !missing.is_empty() {
        godot_warn!("Character missing authored texture FDIDs: {missing:?}");
    }
    let installed = parts
        .bone_set
        .map_or(Ok(()), |set| install_bone_set(&model, parsed, set));
    let attached = installed
        .and_then(|()| {
            attach_equipment(
                &mut model,
                parsed,
                data_root,
                &parts.equipment.runtime_models,
            )
        })
        .and_then(|()| {
            attach_skinned_models(
                &mut model,
                parsed,
                data_root,
                &prepared.skinned_appearance,
                &prepared.skinned_models,
                product,
            )
        });
    if let Err(error) = attached {
        model.free();
        return Err(error);
    }
    Ok(model)
}

pub(crate) fn load_player_model(
    data_root: &Path,
    player: &Player,
    equipment: &EquipmentAppearance,
) -> Result<Gd<Node3D>, String> {
    let parts = prepare_player_parts(data_root, &CharacterVisual::from(player), equipment, None)?;
    build_player_model(data_root, parts)
}

/// The race/sex body model FDID (`player_model_data`); the table is read once.
fn player_model_fdid(data_root: &Path, race: u8, sex: u8) -> Result<Option<u32>, String> {
    static MODELS: OnceLock<Result<HashMap<(u8, u8), u32>, String>> = OnceLock::new();
    let models = MODELS
        .get_or_init(|| player_model_fdids(&data_root.join("db2/active")))
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(models.get(&(race, sex)).copied())
}

/// The body appearance and the choices' skinned models with the textures they bind.
struct PreparedPlayer {
    body: PreparedAppearance,
    skinned_appearance: PreparedAppearance,
    skinned_models: Vec<ChoiceSkinnedModel>,
}

/// A `PreparedPlayer` with its textures still pixels, so a worker can prepare it.
struct PlayerAppearanceParts {
    product: AssetProduct,
    bone_set: Option<ChoiceBoneSet>,
    body: AppearanceParts,
    /// The skinned models' geosets: each model's (type, ID).
    skinned_geosets: Vec<(u16, u16)>,
    skinned_models: Vec<ChoiceSkinnedModel>,
}

impl PlayerAppearanceParts {
    /// Main thread: the textures, shared by the body and its skinned models.
    fn into_prepared(self) -> Result<PreparedPlayer, String> {
        let body = self.body.into_prepared()?;
        let mut skinned_textures = body.textures.clone();
        // Skin extra falls back to the body skin (wow.export `apply_skinned_model_textures`).
        if let Some(skin) = skinned_textures.get(&1).cloned() {
            skinned_textures.entry(8).or_insert(skin);
        }
        Ok(PreparedPlayer {
            skinned_appearance: PreparedAppearance {
                source: "player skinned model",
                textures: skinned_textures,
                inactive_npc_texture_types: None,
                selected_geosets: self.skinned_geosets,
                authored_geosets: Vec::new(),
                equipment_geosets: Vec::new(),
                hidden_geoset_ids: HashSet::new(),
            },
            body,
            skinned_models: self.skinned_models,
        })
    }
}

fn prepare_player_appearance(
    data_root: &Path,
    player: &CharacterVisual,
    equipment: &ResolvedEquipmentAppearance,
    model_fdid: u32,
) -> Result<PlayerAppearanceParts, String> {
    let race = player.race;
    let sex = player.appearance.sex;
    let db = load_customization_db(data_root)?;
    let mut selected = select_player_choices(&db, race, sex, player.class, &player.appearance)?;
    for group in &equipment.hidden_character_geoset_groups {
        selected.geosets.retain(|(active, _)| active != group);
        let variant = if *group == 0 {
            db.scalp_fallback_hair_geoset(race, sex).unwrap_or(1)
        } else {
            1
        };
        selected.geosets.push((*group, variant));
    }
    let layout_id = db
        .layout_id(race, sex)
        .ok_or_else(|| format!("missing player texture layout for race {race} sex {sex}"))?;
    let compositor = load_compositor(data_root)?;
    let product = game_engine_core::player_model_data::player_asset_product(race);
    let mut pixels = compose_product_player_pixels(
        &compositor,
        &selected,
        product,
        &equipment.body_texture_assets,
        layout_id,
        |texture| load_authored_appearance_texture(data_root, texture, "player"),
    )?;
    if let Some(texture) = equipment.merged_cape_texture {
        pixels.insert(
            2,
            load_authored_appearance_texture(data_root, texture, "player cape")?,
        );
    }
    compose_separate_texture_types(
        &compositor,
        &selected.materials,
        layout_id,
        &mut pixels,
        |fdid| {
            load_authored_appearance_texture(data_root, AssetTexture { product, fdid }, "player")
        },
    )?;
    Ok(PlayerAppearanceParts {
        product,
        bone_set: selected_bone_set(&selected.choices, model_fdid),
        body: AppearanceParts {
            source: "player",
            textures: super::appearance::mip_chains(pixels),
            inactive_npc_texture_types: None,
            selected_geosets: selected.geosets,
            authored_geosets: Vec::new(),
            equipment_geosets: equipment.outfit.geoset_overrides.clone(),
            hidden_geoset_ids: equipment.hidden_character_geoset_ids.clone(),
        },
        skinned_geosets: selected
            .skinned_models
            .iter()
            .map(|model| (model.geoset_type, model.geoset_id))
            .collect(),
        skinned_models: selected.skinned_models,
    })
}

/// Composite each texture type the layout keeps on its own canvas and the body
/// pipeline has not produced (hair 6 and eyes 19 are): for example the Dracthyr
/// scales (7), wing membranes (10) and horns (9), or the Demon Hunter blindfold's
/// type 9. The character and its skinned models bind them by type.
fn compose_separate_texture_types(
    compositor: &CharTextureData,
    materials: &[(u16, u32)],
    layout_id: u32,
    pixels: &mut HashMap<u32, TexturePixels>,
    mut load: impl FnMut(u32) -> Result<TexturePixels, String>,
) -> Result<(), String> {
    for kind in compositor.separate_texture_types(layout_id) {
        if pixels.contains_key(&kind) {
            continue;
        }
        let mut error = None;
        let composed = compositor.composite_texture_type(materials, layout_id, kind, |fdid| {
            load(fdid).map_err(|failed| error = Some(failed)).ok()
        });
        if let Some(error) = error {
            return Err(error);
        }
        if let Some(composed) = composed {
            pixels.insert(kind, composed);
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
mod catalog_lifetime_tests {
    use super::*;
    use shared::components::{EquipmentVisualSlot, EquippedAppearanceEntry};

    #[test]
    #[ignore = "requires WINDOWS_FLOW_PUBLISHED_DATA with the complete published assets"]
    fn prepared_player_reuses_outfit_rows_after_source_csv_leaves() {
        let source =
            std::path::PathBuf::from(std::env::var("WINDOWS_FLOW_PUBLISHED_DATA").unwrap());
        let retail_dir = Path::new(game_engine_core::player_model_data::RETAIL_DB2_DIR);
        let root =
            std::env::temp_dir().join(format!("player-outfit-lifetime-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for entry in std::fs::read_dir(&source).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() != "db2" {
                std::os::unix::fs::symlink(entry.path(), root.join(entry.file_name())).unwrap();
            }
        }
        std::fs::create_dir_all(root.join(retail_dir)).unwrap();
        for entry in std::fs::read_dir(source.join("db2")).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() != retail_dir.file_name().unwrap() {
                std::os::unix::fs::symlink(entry.path(), root.join("db2").join(entry.file_name()))
                    .unwrap();
            }
        }
        for entry in std::fs::read_dir(source.join(retail_dir)).unwrap() {
            let entry = entry.unwrap();
            std::os::unix::fs::symlink(entry.path(), root.join(retail_dir).join(entry.file_name()))
                .unwrap();
        }
        let player = Player {
            name: "CatalogLifetime".into(),
            race: 1,
            class: 1,
            appearance: CharacterAppearance::default(),
        };
        let equipment = EquipmentAppearance {
            entries: vec![EquippedAppearanceEntry {
                slot: EquipmentVisualSlot::Chest,
                item_id: Some(40),
                definition_source: Some(shared::item_data::ItemDefinitionSource::Retail),
                display_info_id: None,
                inventory_type: 5,
                hidden: false,
            }],
        };
        let initial =
            prepare_player_parts(&root, &CharacterVisual::from(&player), &equipment, None).unwrap();
        assert!(!initial.equipment.outfit.item_textures.is_empty());
        std::fs::remove_file(root.join(retail_dir).join("ItemDisplayInfo.csv")).unwrap();
        let next = prepare_player_parts(&root, &CharacterVisual::from(&player), &equipment, None)
            .expect("prepared outfit rows must survive in the player catalog");
        assert_eq!(
            next.equipment.outfit.item_textures,
            initial.equipment.outfit.item_textures
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_engine_core::{
        customization_data::OptionType, npc_appearance_assets::load_customization_db,
    };
    use shared::components::CharacterAppearance;

    fn data_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    #[test]
    fn selected_body_uses_roster_sex_class_and_core_choices() {
        let db = load_customization_db(&data_root()).unwrap();
        let mut appearance = CharacterAppearance::default();
        appearance.skin_color = 1;
        appearance.hair_style = 2;
        let chosen = select_player_choices(&db, 1, 0, 2, &appearance).unwrap();
        let expected_skin = db
            .get_choice_for_class(1, 0, 2, OptionType::SkinColor, 1)
            .unwrap();
        let expected_hair = db
            .get_choice_for_class(1, 0, 2, OptionType::HairStyle, 2)
            .unwrap();
        assert!(chosen.choice_ids.contains(&expected_skin.id));
        assert!(chosen.choice_ids.contains(&expected_hair.id));
        assert!(
            chosen
                .materials
                .iter()
                .any(|material| expected_skin.materials.contains(material))
        );
        assert!(
            chosen
                .geosets
                .iter()
                .any(|geoset| expected_hair.geosets.contains(geoset))
        );
        let female = select_player_choices(&db, 1, 1, 2, &appearance).unwrap();
        assert_ne!(chosen.choice_ids, female.choice_ids);
    }

    /// Night Elf male Demon Hunter Blindfold (option 48) "Fel" 790: ChrCustomizationElement
    /// 2006 → ChrCustomizationSkinnedModel 7 → submesh 2501 of collection 7760205.
    #[test]
    fn demon_hunter_blindfold_selects_its_collection_submesh() {
        let db = load_customization_db(&data_root()).unwrap();
        let mut appearance = CharacterAppearance::default();
        appearance
            .customization_choices
            .push(shared::components::CustomizationChoiceSelection {
                option_id: 48,
                choice_id: 790,
            });
        let chosen = select_player_choices(&db, 4, 0, 12, &appearance).unwrap();
        let parts: Vec<_> = chosen
            .skinned_models
            .iter()
            .map(|model| (model.collection_fdid, model.mesh_part_id()))
            .collect();
        assert!(parts.contains(&(7_760_205, 2501)), "{parts:?}");
    }

    /// Night Elf male Demon Hunter Tattoo Color 775 with tattoo 770: MaterialResourcesID
    /// 237560, whose TextureFileData rows are FDID 1284994 (UsageType 0, the tattoo)
    /// and 1305213 (UsageType 2, opaque near-black). The body must use the first.
    #[test]
    fn demon_hunter_tattoo_uses_the_usage_type_0_texture() {
        let db = load_customization_db(&data_root()).unwrap();
        let color = db.choice_by_id(4, 0, 775).unwrap();
        let fdids: Vec<u32> = color
            .related_materials
            .iter()
            .filter(|material| material.related_choice_id == 770)
            .map(|material| material.fdid)
            .collect();
        assert_eq!(fdids, [1_284_994]);
    }

    #[test]
    fn additional_option_retains_direct_and_related_choice_effects() {
        let db = load_customization_db(&data_root()).unwrap();
        let race = 1;
        let sex = 0;
        let class = 2;
        let option = db
            .options_for(race, sex)
            .unwrap()
            .iter()
            .filter(|option| !crate::appearance_options::is_core_option(&db, race, sex, option))
            .find(|option| {
                db.choices_for_option(race, sex, class, option.id)
                    .iter()
                    .any(|choice| !choice.materials.is_empty() || !choice.geosets.is_empty())
            })
            .unwrap();
        let choice = db
            .choices_for_option(race, sex, class, option.id)
            .into_iter()
            .find(|choice| !choice.materials.is_empty() || !choice.geosets.is_empty())
            .unwrap();
        let mut appearance = CharacterAppearance::default();
        appearance
            .customization_choices
            .push(shared::components::CustomizationChoiceSelection {
                option_id: option.id,
                choice_id: choice.id,
            });
        let selected = select_player_choices(&db, race, sex, class, &appearance).unwrap();
        assert!(selected.choice_ids.contains(&choice.id));
        for material in &choice.materials {
            assert!(selected.materials.contains(material));
        }
        for geoset in &choice.geosets {
            assert!(selected.geosets.contains(geoset));
        }
        for related in &choice.related_materials {
            if selected.choice_ids.contains(&related.related_choice_id) {
                assert!(
                    selected
                        .materials
                        .contains(&(related.target_id, related.fdid))
                );
            }
        }
        for related in &choice.related_geosets {
            if selected.choice_ids.contains(&related.related_choice_id) {
                assert!(
                    selected
                        .geosets
                        .contains(&(related.geoset_type, related.geoset_id))
                );
            }
        }
    }

    #[test]
    fn selected_texture_pixels_replace_body_and_eye_without_white_placeholder() {
        let compositor =
            game_engine_core::npc_appearance_assets::load_compositor(&data_root()).unwrap();
        let db = load_customization_db(&data_root()).unwrap();
        let selected =
            select_player_choices(&db, 1, 0, 2, &CharacterAppearance::default()).unwrap();
        let layout = db.layout_id(1, 0).unwrap();
        let composed = compose_player_pixels(&compositor, &selected, &[], layout, |_fdid| {
            Ok((vec![120, 80, 40, 255], 1, 1))
        })
        .unwrap();
        let body = &composed[&1];
        assert_eq!((body.1, body.2), (2048, 1024));
        assert!(
            body.0
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| *pixel == [120, 80, 40, 255])
        );
    }

    fn clothing_compositor() -> CharTextureData {
        use game_engine_core::char_texture_data::{TextureLayout, TextureSection};
        CharTextureData::from_parts(
            Vec::new(),
            HashMap::from([(
                (7, 3),
                TextureSection {
                    x: 1,
                    y: 0,
                    width: 1,
                    height: 2,
                },
            )]),
            HashMap::from([(
                7,
                TextureLayout {
                    width: 2,
                    height: 2,
                },
            )]),
        )
    }

    fn empty_choices() -> PlayerChoices<'static> {
        PlayerChoices {
            choices: Vec::new(),
            choice_ids: HashSet::new(),
            materials: Vec::new(),
            geosets: Vec::new(),
            skinned_models: Vec::new(),
        }
    }

    #[test]
    fn model_asset_body_overlays_do_not_merge_same_fdid_from_different_products() {
        use game_engine_core::asset_product::{AssetProduct, AssetTexture};
        let mut choices = empty_choices();
        choices.materials.push((1, 777));
        let textures = compose_product_player_pixels(
            &clothing_compositor(),
            &choices,
            AssetProduct::Retail,
            &[(
                3,
                AssetTexture {
                    product: AssetProduct::Forever,
                    fdid: 777,
                },
            )],
            7,
            |texture| {
                Ok((
                    match texture.product {
                        AssetProduct::Retail => vec![120, 80, 40, 255],
                        AssetProduct::Forever => vec![10, 200, 30, 255],
                    },
                    1,
                    1,
                ))
            },
        )
        .unwrap();
        assert_eq!(
            textures[&1].0,
            [
                120, 80, 40, 255, 10, 200, 30, 255, 120, 80, 40, 255, 10, 200, 30, 255
            ]
        );
    }

    #[test]
    fn equipped_clothing_replaces_its_section_and_preserves_uncovered_skin() {
        let textures = compose_player_pixels(
            &clothing_compositor(),
            &empty_choices(),
            &[(3, 777)],
            7,
            |fdid| {
                Ok((
                    if fdid == 777 {
                        vec![10, 200, 30, 255]
                    } else {
                        vec![120, 80, 40, 255]
                    },
                    1,
                    1,
                ))
            },
        )
        .unwrap();
        assert_eq!(
            textures[&1].0,
            [
                120, 80, 40, 255, 10, 200, 30, 255, 120, 80, 40, 255, 10, 200, 30, 255
            ]
        );
    }

    #[test]
    fn missing_equipped_clothing_texture_fails_explicitly() {
        let result = compose_player_pixels(
            &clothing_compositor(),
            &empty_choices(),
            &[(3, 777)],
            7,
            |fdid| {
                if fdid == 777 {
                    Err("missing equipped texture FDID 777".into())
                } else {
                    Ok((vec![120, 80, 40, 255], 1, 1))
                }
            },
        );
        assert_eq!(result.unwrap_err(), "missing equipped texture FDID 777");
    }

    #[test]
    fn missing_selected_texture_fails_before_compositing() {
        let compositor =
            game_engine_core::npc_appearance_assets::load_compositor(&data_root()).unwrap();
        let db = load_customization_db(&data_root()).unwrap();
        let selected =
            select_player_choices(&db, 1, 0, 2, &CharacterAppearance::default()).unwrap();
        let layout = db.layout_id(1, 0).unwrap();
        let missing = selected.materials.first().unwrap().1;
        let result = compose_player_pixels(&compositor, &selected, &[], layout, |fdid| {
            if fdid == missing {
                Err(format!("missing player texture FDID {fdid}"))
            } else {
                Ok((vec![200, 100, 50, 255], 1, 1))
            }
        });
        assert!(result.unwrap_err().contains(&format!("FDID {missing}")));
    }
}

/// Rendered skin against the Customize swatch on the real catalog and local textures.
#[cfg(test)]
mod swatch_tests {
    use super::*;
    use crate::char_create::{CharCreateState, appearance::select_choice};
    use game_engine_core::{
        customization_data::OptionType, npc_appearance_assets::load_customization_db,
    };

    fn data_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    fn rgb(raw: i32) -> [f64; 3] {
        let argb = raw as u32;
        [(argb >> 16) as u8, (argb >> 8) as u8, argb as u8].map(f64::from)
    }

    /// Mean opaque colour of the body atlas' left half (arms, torso and legs).
    fn body_mean((pixels, width, height): &TexturePixels) -> [f64; 3] {
        let (mut sum, mut count) = ([0.0; 3], 0.0);
        for y in 0..*height {
            for x in 0..width / 2 {
                let pixel = &pixels[((y * width + x) * 4) as usize..][..4];
                if pixel[3] == 255 {
                    (0..3).for_each(|channel| sum[channel] += f64::from(pixel[channel]));
                    count += 1.0;
                }
            }
        }
        sum.map(|channel| channel / count)
    }

    /// Chromaticity distance (x100): lighting shades the body darker than its swatch,
    /// so hue/saturation are compared rather than brightness.
    fn chroma_distance(a: [f64; 3], b: [f64; 3]) -> f64 {
        let (sum_a, sum_b) = (a.iter().sum::<f64>(), b.iter().sum::<f64>());
        (0..3)
            .map(|channel| (a[channel] / sum_a - b[channel] / sum_b).powi(2))
            .sum::<f64>()
            .sqrt()
            * 100.0
    }

    /// Select `skin_id` through the shared creation rules and composite the player body.
    fn rendered_body(
        db: &CustomizationDb,
        state: &mut CharCreateState,
        skin_option: u32,
        skin_id: u32,
    ) -> TexturePixels {
        select_choice(state, skin_option, skin_id, db);
        let (race, sex, class) = (
            state.selected_race,
            state.selected_sex,
            state.selected_class,
        );
        let chosen = select_player_choices(db, race, sex, class, &state.appearance).unwrap();
        let compositor =
            game_engine_core::npc_appearance_assets::load_compositor(&data_root()).unwrap();
        let resolver = super::super::creature::local_resolver(&data_root());
        let layout = db.layout_id(race, sex).unwrap();
        let mut textures = compose_player_pixels(&compositor, &chosen, &[], layout, |fdid| {
            load_appearance_texture(&resolver, &data_root(), fdid, "swatch test")
        })
        .unwrap_or_else(|error| panic!("race {race} sex {sex} skin {skin_id}: {error}"));
        textures.remove(&1).unwrap()
    }

    fn creation_state(race: u8, sex: u8, class: u8, db: &CustomizationDb) -> CharCreateState {
        let mut state = CharCreateState {
            selected_race: race,
            selected_sex: sex,
            selected_class: class,
            ..CharCreateState::default()
        };
        crate::char_create::randomize_appearance_with_seed(&mut state, db, 11);
        state
    }

    /// Reported: tan swatch 4978 with face 27 rendered a flat teal body because the
    /// authored target-30 overlay layer replaced the skin instead of tinting it.
    #[test]
    fn reported_tan_skin_renders_its_swatch_color() {
        let db = load_customization_db(&data_root()).unwrap();
        let mut state = creation_state(1, 0, 1, &db);
        select_choice(&mut state, 10, 15430, &db);
        let body = rendered_body(&db, &mut state, 9, 4978);
        let swatch = rgb(db.choice_by_id(1, 0, 4978).unwrap().swatch_colors[0]);
        let distance = chroma_distance(body_mean(&body), swatch);
        assert!(
            distance < 14.0,
            "body {:?} vs swatch {swatch:?}: {distance:.1}",
            body_mean(&body)
        );
    }

    #[test]
    fn every_offered_skin_renders_close_to_its_swatch() {
        let db = load_customization_db(&data_root()).unwrap();
        for (race, class) in [(1, 1), (2, 1), (3, 1), (4, 1), (10, 2)] {
            for sex in [0, 1] {
                let mut state = creation_state(race, sex, class, &db);
                let skin_option = db
                    .options_for(race, sex)
                    .unwrap()
                    .iter()
                    .filter(|option| option.option_type == OptionType::SkinColor)
                    .map(|option| option.id)
                    .min()
                    .unwrap();
                for skin in db.offered_choices(race, sex, class, skin_option) {
                    if skin.swatch_colors[0] == 0 {
                        continue;
                    }
                    let body = rendered_body(&db, &mut state, skin_option, skin.id);
                    let swatch = rgb(skin.swatch_colors[0]);
                    let distance = chroma_distance(body_mean(&body), swatch);
                    assert!(
                        distance < 14.0,
                        "race {race} sex {sex} skin {}: body {:?} vs swatch {swatch:?}: {distance:.1}",
                        skin.id,
                        body_mean(&body)
                    );
                }
            }
        }
    }

    /// Eyesight (ChrCustomizationOption Requirement 0) is every class's option: a Night
    /// Elf rogue's default "Both" (choice 45114, req 141) hides eye geoset group 51.
    #[test]
    fn night_elf_rogue_wears_the_eyesight_default() {
        let db = load_customization_db(&data_root()).unwrap();
        let chosen = select_player_choices(&db, 4, 1, 4, &CharacterAppearance::default()).unwrap();
        assert!(chosen.choice_ids.contains(&45114));
        assert!(chosen.geosets.contains(&(51, 0)));
    }
}
