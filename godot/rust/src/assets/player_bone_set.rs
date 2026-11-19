use std::{fs, path::Path};

use game_engine_core::{
    asset::m2_bone_set::BoneSet, asset_product::AssetProduct, customization_data::ChoiceBoneSet, m2,
};
use godot::{
    classes::{Node3D, Skeleton3D},
    prelude::*,
};

use super::creature::{authored_asset_resolver, cache_required};
use crate::animation::WowAnimationPlayer;

/// Load only the selected override authorized by the displayed model's BFID table.
pub(super) fn load_player_bone_set(
    data_root: &Path,
    product: AssetProduct,
    model: &m2::Model,
    selected: Option<ChoiceBoneSet>,
) -> Result<Option<BoneSet>, String> {
    let Some(set) = selected.filter(|set| model.bone_file_ids.contains(&set.bone_fdid)) else {
        return Ok(None);
    };
    let fdid = set.bone_fdid;
    let resolver = authored_asset_resolver(data_root, product, fdid, "bone")?;
    let destination = data_root.join("models").join(format!("{fdid}.bone"));
    let path = cache_required(&resolver, fdid, &destination)?;
    let bytes = fs::read(&path).map_err(|error| format!("read {}: {error}", path.display()))?;
    BoneSet::parse(&bytes, model.bones.len())
        .map(Some)
        .map_err(|error| {
            format!(
                "ChrCustomizationBoneSet {} at {}: {error}",
                set.id,
                path.display()
            )
        })
}

/// Apply to this instance only; the parsed model and bind transforms stay shared.
pub(super) fn install_bone_set(
    node: &Gd<Node3D>,
    model: &m2::Model,
    set: BoneSet,
) -> Result<(), String> {
    if let Some(player) = node.get_node_or_null("M2Animation") {
        let mut player = player.cast::<WowAnimationPlayer>();
        player.bind_mut().install_bone_set(model, set);
        return Ok(());
    }
    let mut skeleton = node
        .get_node_or_null("Skeleton3D")
        .ok_or("Bone set has no skeleton")?
        .cast::<Skeleton3D>();
    crate::animation::apply_rest_bone_set(model, set, &mut skeleton);
    Ok(())
}
