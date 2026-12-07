//! Map-object transports (TrinityCore `GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT`, SharedDefines.h):
//! their GameObjectDisplayInfo file is a WMO root, drawn with the ADT WMO renderer and
//! made solid with its authored MOPY-collidable faces under the object's own node, so
//! game-object floor and wall rays follow the node wherever it is placed.
use std::{path::Path, sync::Arc};

use game_engine_core::{
    asset_product::AssetProduct,
    wmo::{WmoDoodad, WmoDoodadModel},
};
use glam::Vec3;
use godot::{classes::ConcavePolygonShape3D, prelude::*};
use osso_asset_resolver::CascListfileResolver;
use shared::protocol::{GameObjectModelPart, WmoPartFit};

use crate::{
    assets::{M2_BOUNDS_META, build_model, creature::CachedModel},
    lighting::TerrainLight,
    terrain::objects::{affine, disable_shadows},
    wmo::{
        assets::{NativeWmoAsset, read_wmo_with_product},
        doodad_light::{DoodadLight, bind_doodad_light},
        scene::build_wmo_node,
    },
    world_models::bind_visual_light,
};

pub(crate) const GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT: u8 = 15;

/// MODD set 0 is the WMO's default global set, active in every placement
/// (`wmo/global.rs` adds the placement's own set on top; a game object has none).
const DEFAULT_DOODAD_SETS: [u16; 1] = [0];

/// Read a selected WMO root and its groups. The WMO parser validates the root header.
fn read_transport_wmo(
    data_root: &Path,
    fdid: u32,
) -> Result<(NativeWmoAsset, Arc<CascListfileResolver>), String> {
    let resolver = crate::assets::creature::wmo_resolver(data_root, AssetProduct::Retail, fdid)?;
    let asset = read_wmo_with_product(&resolver, data_root, fdid, Some(AssetProduct::Retail))?;
    Ok((asset, resolver))
}

/// Every MOPY-collidable triangle of the WMO, flattened, in WMO-local engine axes.
fn collision_faces(asset: &NativeWmoAsset) -> Vec<Vec3> {
    asset
        .groups
        .iter()
        .flat_map(|group| group.collision.collidable_triangles())
        .flatten()
        .collect()
}

/// A WMO game-object model: the drawn node, its MOPY-collidable faces and its bounds,
/// both in WMO-local engine axes.
pub(super) struct ObjectWmo {
    pub node: Gd<Node3D>,
    pub faces: Vec<Vec3>,
    pub bounds: Aabb,
}

/// Draw the model part with its housing theme and any pre-placement fit.
pub(super) fn load_object_wmo(
    data_root: &Path,
    part: GameObjectModelPart,
    light: Option<&TerrainLight>,
) -> Result<ObjectWmo, String> {
    let fdid = part.file_data_id;
    let (mut asset, resolver) = read_transport_wmo(data_root, fdid)?;
    if part.theme_texture != 0 {
        asset.fill_theme_slot(part.theme_texture);
    }
    asset.fit_drawn_batches(part.fit);
    draw_wmo(&asset, &resolver, data_root, part.fit, light)
}

/// A normal display WMO shares the root/group renderer, not transport-only semantics.
pub(super) fn load_display_wmo(
    data_root: &Path,
    fdid: u32,
    light: Option<&TerrainLight>,
) -> Result<Gd<Node3D>, String> {
    let (asset, resolver) = read_transport_wmo(data_root, fdid)?;
    let ObjectWmo {
        mut node, bounds, ..
    } = draw_wmo(&asset, &resolver, data_root, WmoPartFit::Native, light)?;
    node.set_name("GameObjectModel");
    node.set_meta(crate::assets::M2_BOUNDS_META, &bounds.to_variant());
    node.set_meta("model_file_data_id", &(fdid as i64).to_variant());
    node.set_rotation(Vector3::new(0.0, super::MODEL_YAW, 0.0));
    Ok(node)
}

fn draw_wmo(
    asset: &NativeWmoAsset,
    resolver: &CascListfileResolver,
    data_root: &Path,
    fit: WmoPartFit,
    light: Option<&TerrainLight>,
) -> Result<ObjectWmo, String> {
    let built = build_wmo_node(
        asset,
        resolver,
        data_root,
        Some(AssetProduct::Retail),
        &DEFAULT_DOODAD_SETS,
        light,
    )?;
    if !built.batch_errors.is_empty() {
        built.node.free();
        return Err(format!(
            "WMO {}: {}",
            asset.root_fdid,
            built.batch_errors.join("; ")
        ));
    }
    let faces = collision_faces(asset)
        .into_iter()
        .map(|point| Vec3::from_array(fit.point(point.to_array())))
        .collect();
    let bounds = crate::assets::wow_aabb(asset.root.bbox_min, asset.root.bbox_max);
    let min = Vector3::from_array(fit.point(bounds.position.to_array()));
    let max = Vector3::from_array(fit.point((bounds.position + bounds.size).to_array()));
    Ok(ObjectWmo {
        node: built.node,
        faces,
        bounds: Aabb::new(min, max - min),
    })
}

/// A collision shape of `faces` hit from either side, as WMO terrain collision is.
pub(super) fn collision_shape(faces: &[Vec3]) -> Gd<ConcavePolygonShape3D> {
    let faces: PackedVector3Array = faces
        .iter()
        .map(|corner| Vector3::from_array(corner.to_array()))
        .collect();
    let mut shape = ConcavePolygonShape3D::new_gd();
    shape.set_backface_collision_enabled(true);
    shape.set_faces(&faces);
    shape
}

/// One visual MODD placement selected by MODS and referenced by a group's MODR.
pub(super) struct TransportDoodad {
    pub fdid: u32,
    placement: WmoDoodad,
    light: DoodadLight,
    casts_shadow: bool,
}

impl TransportDoodad {
    pub fn index(&self) -> u16 {
        self.placement.index
    }

    pub fn attach(
        &self,
        hull: &mut Gd<Node3D>,
        cached: &CachedModel,
        scene_light: Option<&TerrainLight>,
    ) -> Result<(), String> {
        let path = GString::from(cached.path.to_string_lossy().as_ref());
        let (mut model, missing) = build_model(&cached.model, &path, &[0; 3], None)?;
        if !missing.is_empty() {
            model.free();
            return Err(format!("missing texture FDIDs {missing:?}"));
        }
        self.place(&mut model);
        bind_visual_light(&model, scene_light);
        hull.add_child(&model);
        self.bind_light(hull, &model);
        Ok(())
    }

    fn place(&self, model: &mut Gd<Node3D>) {
        let doodad = &self.placement;
        let [x, y, z, w] = doodad.rotation.to_array();
        model.set_name(&format!("WmoDoodad{}", doodad.index));
        model.set_meta("model_file_data_id", &(self.fdid as i64).to_variant());
        model.set_position(Vector3::from_array(doodad.translation.to_array()));
        model.set_quaternion(Quaternion::new(x, y, z, w));
        model.set_scale(Vector3::ONE * doodad.scale);
        if !self.casts_shadow {
            disable_shadows(model);
        }
    }

    fn bind_light(&self, hull: &Gd<Node3D>, model: &Gd<Node3D>) {
        let bounds = model.get_meta(M2_BOUNDS_META).to::<Aabb>();
        let local_center = bounds.position + bounds.size * 0.5;
        let world_from_model = affine(model.get_global_transform());
        let center = world_from_model.transform_point3(Vec3::from_array(local_center.to_array()));
        bind_doodad_light(
            model,
            &self.light,
            affine(hull.get_global_transform()),
            center,
        );
    }
}

fn transport_doodads(
    asset: &NativeWmoAsset,
    resolver: &CascListfileResolver,
) -> Result<Vec<TransportDoodad>, String> {
    let shadow_groups = asset.shadow_groups();
    asset
        .doodads(&DEFAULT_DOODAD_SETS)
        .into_iter()
        .map(|(placement, light)| {
            let fdid = match &placement.model {
                WmoDoodadModel::FileId(fdid) => *fdid,
                WmoDoodadModel::Path(path) => resolver.lookup_path(path).ok_or_else(|| {
                    format!(
                        "WMO {} doodad {}: {path} not in listfile",
                        asset.root_fdid, placement.index
                    )
                })?,
            };
            let casts_shadow = shadow_groups.casts(&placement.groups);
            Ok(TransportDoodad {
                fdid,
                placement,
                light,
                casts_shadow,
            })
        })
        .collect()
}

/// The solid hull builds immediately for riders. Survival-only MODD visuals enter the
/// same background M2 loader as other game objects, without adding collision bodies.
pub(super) fn load_transport_wmo(
    data_root: &Path,
    fdid: u32,
    light: Option<&TerrainLight>,
    draw_doodads: bool,
) -> Result<(Gd<Node3D>, Vec<TransportDoodad>), String> {
    let (asset, resolver) = read_transport_wmo(data_root, fdid)?;
    let doodads = if draw_doodads {
        transport_doodads(&asset, &resolver)?
    } else {
        Vec::new()
    };
    let ObjectWmo {
        node: mut model,
        faces,
        ..
    } = draw_wmo(&asset, &resolver, data_root, WmoPartFit::Native, light)?;
    if faces.is_empty() {
        model.free();
        return Err(format!("Transport WMO {fdid} has no collidable faces"));
    }
    crate::terrain::doodad_collision::attach_collision(&mut model, &collision_shape(&faces));
    Ok((model, doodads))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::game_objects::parse_displays;
    use std::path::PathBuf;

    fn data_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    /// Two-sided ray/triangle test returning the hit height of a downward ray.
    fn floor_below(faces: &[Vec3], from: Vec3) -> Option<f32> {
        faces
            .as_chunks::<3>()
            .0
            .iter()
            .filter_map(|tri| {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let normal = (b - a).cross(c - a).normalize_or_zero();
                if normal.y.abs() < shared::ground::min_walkable_normal_y() {
                    return None;
                }
                let t = normal.dot(a - from) / -normal.y;
                let point = from - Vec3::Y * t;
                let inside = [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(p, q)| (q - p).cross(point - p).dot(normal) >= -1e-4);
                (t >= 0.0 && inside).then_some(point.y)
            })
            .reduce(f32::max)
    }

    pub(crate) fn receipt_only_fixture() -> PathBuf {
        receipt_only_fixture_as(
            307812,
            "world/wmo/northrend/buildings/human/nd_alliancegunship_bg.wmo",
        )
    }

    fn receipt_only_fixture_as(root_fdid: u32, root_name: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let data = std::env::temp_dir().join(format!(
            "wmo-receipt-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let key = "d718abcc42604d8efbd35aecfa5bb75b";
        std::fs::create_dir_all(data.join(format!("products/wow/{key}/models"))).unwrap();
        std::fs::create_dir_all(data.join(format!("products/wow/{key}/textures"))).unwrap();
        std::fs::create_dir_all(data.join("cache")).unwrap();
        std::fs::create_dir_all(data.join("db2/active")).unwrap();
        std::fs::write(
            data.join("community-listfile.csv"),
            format!("{root_fdid};{root_name}\n"),
        )
        .unwrap();
        std::fs::write(
            data.join("db2/active/GameObjectDisplayInfo.csv"),
            format!("ID,FileDataID\n9002,{root_fdid}\n"),
        )
        .unwrap();
        crate::routed_db2_fixture::write_routes(
            &data,
            &data.join("db2/active"),
            "wow",
            "12.1.5.70448",
        );
        let source = data_root();
        let resolver = crate::assets::creature::local_resolver(&source);
        let original = crate::wmo::assets::read_wmo(&resolver, &source, 307812).unwrap();
        let mut assets = Vec::new();
        let mut flat_texture_written = false;
        for (fdid, kind, directory) in [307812, 318242, 318243, 318244, 318245, 318246]
            .into_iter()
            .map(|fdid| (fdid, "wmo", "models"))
            .chain(
                crate::wmo::scene::texture_fdids(&original)
                    .into_iter()
                    .map(|fdid| (fdid, "blp", "textures")),
            )
        {
            let key = if fdid == 318242 || kind == "blp" {
                "11111111111111111111111111111111"
            } else {
                key
            };
            let bytes = std::fs::read(source.join(format!("{directory}/{fdid}.{kind}"))).unwrap();
            if kind == "blp" && !flat_texture_written {
                let path = data.join(format!("textures/{fdid}.blp"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, &bytes).unwrap();
                flat_texture_written = true;
                continue;
            }
            let fdid = if fdid == 307812 && kind == "wmo" {
                root_fdid
            } else {
                fdid
            };
            let path = format!("products/wow/{key}/{directory}/{fdid}.{kind}");
            std::fs::create_dir_all(data.join(&path).parent().unwrap()).unwrap();
            std::fs::write(data.join(&path), &bytes).unwrap();
            assets.push(serde_json::json!({"product":"wow", "build_key":key, "build":"fixture", "fdid":fdid, "kind":kind, "path":path, "bytes":bytes.len(), "sha256":"a".repeat(64), "content_key":"b".repeat(32)}));
        }
        std::fs::write(
            data.join("cache/model-asset-index.json"),
            serde_json::json!({"version":1,"assets":assets}).to_string(),
        )
        .unwrap();
        data
    }

    #[test]
    fn game_object_display_loads_receipt_only_wmo() {
        let data = receipt_only_fixture();
        let displays = parse_displays(
            &std::fs::read_to_string(data.join("db2/active/GameObjectDisplayInfo.csv")).unwrap(),
        )
        .unwrap();
        let (asset, _) = read_transport_wmo(&data, displays[&9002]).unwrap();
        assert_eq!(asset.groups.len(), 5);
        assert!(!collision_faces(&asset).is_empty());
        assert!(!data.join("models/307812.wmo").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn survival_boat_default_set_carries_the_retail_sails_and_lit_cabin_doodads() {
        let data = data_root();
        let (asset, resolver) = read_transport_wmo(&data, 116317).unwrap();
        let doodads = transport_doodads(&asset, &resolver).unwrap();
        assert_eq!(doodads.len(), 134);
        let sails = doodads.iter().find(|doodad| doodad.fdid == 200049).unwrap();
        assert_eq!(sails.index(), 133);
        assert_eq!(sails.placement.groups, [0, 1, 2, 3]);
        assert!(
            sails
                .placement
                .translation
                .abs_diff_eq(Vec3::new(-11.11111, 27.77778, 0.0), 0.0001)
        );
        assert_eq!(sails.light.exterior_blend, 1.0);
        let lamp = doodads.iter().find(|doodad| doodad.index() == 82).unwrap();
        assert_eq!(lamp.fdid, 198329);
        assert!(lamp.placement.groups.contains(&2));
        assert_eq!(lamp.light.exterior_blend, 0.0);
        assert!(lamp.light.ambient[0].max_element() > 0.0);
    }

    #[test]
    fn battleground_gunship_displays_name_their_authored_wmo_roots() {
        let text =
            std::fs::read_to_string(data_root().join("db2/active/GameObjectDisplayInfo.csv"))
                .unwrap();
        let displays = parse_displays(&text).unwrap();
        // nd_alliancegunship_bg.wmo and nd_hordegunship_bg.wmo (community listfile).
        assert_eq!(displays.get(&9002), Some(&307812));
        assert_eq!(displays.get(&9001), Some(&307818));
    }

    #[test]
    fn alliance_gunship_draws_its_wmo_groups_and_carries_its_authored_deck() {
        let data = data_root();
        let (asset, _) = read_transport_wmo(&data, 307812).unwrap();
        // nd_alliancegunship_bg_000..004.wmo, FDIDs 318242..318246.
        assert_eq!(asset.groups.len(), 5);
        assert!(
            asset
                .groups
                .iter()
                .filter(|group| group.batches.iter().any(|batch| !batch.indices.is_empty()))
                .count()
                >= 1
        );
        assert!(!crate::wmo::scene::texture_fdids(&asset).is_empty());
        let local = collision_faces(&asset);
        assert_eq!(local.len() % 3, 0);
        // Authored MOPY-collidable deck faces of group 002 (318244): file (0, 0) at
        // z 21.0096 and file (-30, 0) at z 20.6032; local engine axes are [x, z, -y].
        let above = |x: f32| Vec3::new(x, 30.0, 0.0);
        assert!((floor_below(&local, above(0.0)).unwrap() - 21.0096).abs() < 0.01);
        assert!((floor_below(&local, above(-30.0)).unwrap() - 20.6032).abs() < 0.01);
    }

    #[test]
    fn dawnbreaker_transport_loads_all_ten_hull_groups() {
        const ROOT: u32 = 6_080_695;
        const GROUPS: [u32; 10] = [
            6_081_377, 6_081_380, 6_081_384, 6_081_388, 6_081_392, 6_081_396, 6_081_400, 6_081_404,
            6_081_408, 6_081_412,
        ];
        let data = std::env::var_os("GAME_ENGINE_DAWNBREAKER_TEST_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(data_root);
        let (asset, _) = read_transport_wmo(&data, ROOT).unwrap();
        assert_eq!(asset.root_fdid, ROOT);
        assert_eq!(asset.groups.len(), GROUPS.len());
        let loaded_fdids: Vec<_> = asset
            .groups
            .iter()
            .map(|group| asset.root.group_file_data_ids[group.index as usize])
            .collect();
        assert_eq!(loaded_fdids, GROUPS);
        assert!(asset.groups.iter().all(|group| !group.batches.is_empty()));
        let faces = collision_faces(&asset);
        assert!(!faces.is_empty());
        assert_eq!(faces.len() % 3, 0);
        assert!(faces.iter().all(|point| point.is_finite()));
    }

    #[test]
    fn selected_wmo_receipt_loads_game_object_without_listfile_kind() {
        use crate::assets::model_kind::{ModelKind, resolve_model_kind};
        // Use the real gunship bytes and GFID chain at a fixture-only FDID so
        // the shared local listfile cache cannot supply the original WMO name.
        let fdid = 4_000_000_000;
        let data = receipt_only_fixture_as(fdid, "world/gunship");
        let resolver =
            crate::assets::creature::wmo_resolver(&data, AssetProduct::Retail, fdid).unwrap();
        assert_eq!(
            resolver.resolve_path(fdid).as_deref(),
            Some("world/gunship")
        );
        let kind = resolve_model_kind(&data, AssetProduct::Retail, fdid, &resolver).unwrap();
        assert_eq!(kind, ModelKind::Wmo);
        let (asset, _) = read_transport_wmo(&data, fdid).unwrap();
        assert_eq!(asset.root_fdid, fdid);
        assert_eq!(asset.groups.len(), 5);
        assert!(!collision_faces(&asset).is_empty());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn map_object_transports_render_without_an_interaction_cursor() {
        assert!(crate::game_objects::game_object_is_renderable(
            GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT
        ));
        assert!(
            crate::game_objects::game_object_cursor(GAMEOBJECT_TYPE_MAP_OBJ_TRANSPORT).is_none()
        );
    }
}
