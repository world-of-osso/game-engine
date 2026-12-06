//! Complete root/group WMO payload acquisition through the shared local CASC resolver.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use game_engine_core::{
    adt, asset::wmo_format::fog::WmoFogVolume, asset_product::AssetProduct, wmo,
};
use osso_asset_resolver::CascListfileResolver;
use shared::{ground::WmoGroupCollision, protocol::WmoPartFit};

use super::doodad_light::{DoodadLight, doodad_light};

/// A MODD doodad a WMO placement draws, and its light.
pub(crate) type LitDoodad = (wmo::WmoDoodad, DoodadLight);

pub(crate) struct NativeWmoAsset {
    pub root_fdid: u32,
    pub root: wmo::WmoRootData,
    pub groups: Vec<NativeWmoGroup>,
}

impl NativeWmoAsset {
    /// Put the housing theme texture `texture` into every MapObjDFShader material whose
    /// first texture is the empty theme slot.
    pub fn fill_theme_slot(&mut self, texture: u32) {
        for material in &mut self.root.materials {
            if material.shader == MAP_OBJ_DF_SHADER && material.texture_fdid == 0 {
                material.texture_fdid = texture;
            }
        }
    }

    /// Fit drawn vertices in engine axes, preserving indices, materials and UVs.
    pub fn fit_drawn_batches(&mut self, fit: WmoPartFit) {
        if fit == WmoPartFit::Native {
            return;
        }
        for batch in self.groups.iter_mut().flat_map(|group| &mut group.batches) {
            for (point, normal) in batch.positions.iter_mut().zip(&mut batch.normals) {
                let fitted_normal = fit.normal(*point, *normal);
                *normal = glam::Vec3::from_array(fitted_normal)
                    .normalize_or_zero()
                    .to_array();
                *point = fit.point(*point);
            }
        }
    }

    /// The MODD doodads a placement with active `doodad_sets` draws, with their light.
    pub fn doodads(&self, doodad_sets: &[u16]) -> Vec<LitDoodad> {
        wmo::placed_doodads(
            &self.root,
            self.groups.iter().map(|group| {
                (
                    group.index as u16,
                    group.group.geometry.doodad_refs.as_slice(),
                )
            }),
            doodad_sets,
        )
        .into_iter()
        .map(|doodad| {
            let light = doodad_light(self, &doodad, doodad_sets);
            (doodad, light)
        })
        .collect()
    }

    pub fn shadow_groups(&self) -> ShadowGroups {
        ShadowGroups(
            self.groups
                .iter()
                .filter(|group| group_casts_shadow(group.group.header.flags))
                .map(|group| group.index as u16)
                .collect(),
        )
    }
}

/// MOMT shader 23, MapObjDFShader: the housing room kit leaves its first texture empty
/// for the room's theme (`RoomComponentTexture`).
const MAP_OBJ_DF_SHADER: u32 = 23;

/// Whether a group with MOGP `flags` casts directional shadows: EXTERIOR (0x8) or
/// EXTERIOR_LIT (0x40). Retail collects only those groups, and the MODR doodads they
/// reference, into its shadow maps (solarityclient
/// `terrain_frame/world_model/shadow.rs` `prepare_shadow_draws`, `group.flags() & 0x48`).
pub(crate) fn group_casts_shadow(flags: u32) -> bool {
    flags & 0x48 != 0
}

/// The groups of one WMO that cast directional shadows.
#[derive(Default)]
pub(crate) struct ShadowGroups(HashSet<u16>);

impl ShadowGroups {
    /// Whether a doodad referenced by `groups` (their MODR) casts: one of them does.
    pub fn casts(&self, groups: &[u16]) -> bool {
        groups.iter().any(|group| self.0.contains(group))
    }
}

pub(crate) struct NativeWmoGroup {
    pub index: u32,
    pub group: wmo::Group,
    pub batches: Vec<wmo::WmoMeshBatch>,
    pub collision: Arc<WmoGroupCollision>,
}

/// The asset's MFOG records with each loaded group's MOGP fog references and portals.
pub(crate) fn wmo_fog_volume(asset: &NativeWmoAsset) -> WmoFogVolume {
    WmoFogVolume::new(
        &asset.root,
        asset
            .groups
            .iter()
            .map(|group| (group.index as usize, &group.group.header)),
    )
}

pub(crate) fn read_placement(
    resolver: &CascListfileResolver,
    data_root: &Path,
    placement: &adt::WmoPlacement,
    product: AssetProduct,
) -> Result<NativeWmoAsset, String> {
    read_wmo_with_product(
        resolver,
        data_root,
        resolve_placement_fdid(resolver, placement)?,
        Some(product),
    )
}

/// WMO root `root_fdid` and its groups, extracted from local CASC and parsed; no engine
/// calls, so a worker can read it.
pub(crate) fn read_wmo(
    resolver: &CascListfileResolver,
    data_root: &Path,
    root_fdid: u32,
) -> Result<NativeWmoAsset, String> {
    read_wmo_with_product(resolver, data_root, root_fdid, None)
}

pub(crate) fn read_wmo_with_product(
    resolver: &CascListfileResolver,
    data_root: &Path,
    root_fdid: u32,
    product: Option<game_engine_core::asset_product::AssetProduct>,
) -> Result<NativeWmoAsset, String> {
    let root_resolver = product
        .map(|product| crate::assets::creature::wmo_resolver(data_root, product, root_fdid))
        .transpose()?;
    let root_resolver = root_resolver.as_deref().unwrap_or(resolver);
    let root = read_root(root_resolver, data_root, root_fdid)?;
    let group_fdids = resolve_group_fdids(root_resolver, root_fdid, &root)?;
    let mut groups = Vec::with_capacity(group_fdids.len());
    for (index, fdid) in group_fdids.into_iter().enumerate() {
        let group_resolver = product
            .map(|product| crate::assets::creature::wmo_resolver(data_root, product, fdid))
            .transpose()?;
        groups.push(read_group(
            group_resolver.as_deref().unwrap_or(resolver),
            data_root,
            root_fdid,
            &root,
            index,
            fdid,
        )?);
    }
    Ok(NativeWmoAsset {
        root_fdid,
        root,
        groups,
    })
}

pub(crate) fn resolve_placement_fdid(
    resolver: &CascListfileResolver,
    placement: &adt::WmoPlacement,
) -> Result<u32, String> {
    match placement.fdid {
        Some(fdid) => Ok(fdid),
        None => {
            let path = placement
                .path
                .as_deref()
                .ok_or("WMO placement has no FDID or path")?;
            resolver
                .lookup_path(path)
                .ok_or_else(|| format!("WMO root {path} not in listfile"))
        }
    }
}

fn read_root(
    resolver: &CascListfileResolver,
    data_root: &Path,
    root_fdid: u32,
) -> Result<wmo::WmoRootData, String> {
    let io = crate::profile::span(|| "phase.asset_io.wmo_root".to_owned());
    let root_path = read_required_wmo(resolver, data_root, root_fdid, "root")?;
    let root_bytes = fs::read(&root_path)
        .map_err(|error| format!("WMO root {}: {error}", root_path.display()))?;
    crate::assets::model_kind::ModelKind::Wmo.validate_header(root_fdid, &root_bytes)?;
    drop(io);
    let _parse = crate::profile::span(|| "phase.wmo_parse.root".to_owned());
    wmo::parse_root(&root_bytes)
        .map_err(|error| format!("WMO root {}: {error}", root_path.display()))
}

fn read_group(
    resolver: &CascListfileResolver,
    data_root: &Path,
    root_fdid: u32,
    root: &wmo::WmoRootData,
    index: usize,
    fdid: u32,
) -> Result<NativeWmoGroup, String> {
    let context = format!("group {index} of root FDID {root_fdid}");
    let io = crate::profile::span(|| "phase.asset_io.wmo_group".to_owned());
    let path = read_required_wmo(resolver, data_root, fdid, &context)?;
    let bytes =
        fs::read(&path).map_err(|error| format!("WMO {context} {}: {error}", path.display()))?;
    drop(io);
    let parse = crate::profile::span(|| "phase.wmo_parse.group".to_owned());
    let group = wmo::parse_group(&bytes)
        .map_err(|error| format!("WMO {context} {}: {error}", path.display()))?;
    let collision = Arc::new(
        WmoGroupCollision::parse(&bytes)
            .map_err(|error| format!("WMO {context} {} collision: {error}", path.display()))?,
    );
    drop(parse);
    let _mesh = crate::profile::span(|| "phase.mesh_build.wmo_worker".to_owned());
    let batches = group.batches(Some(root));
    Ok(NativeWmoGroup {
        index: index as u32,
        group,
        batches,
        collision,
    })
}

fn resolve_group_fdids(
    resolver: &CascListfileResolver,
    root_fdid: u32,
    root: &wmo::WmoRootData,
) -> Result<Vec<u32>, String> {
    if root.group_file_data_ids.len() >= root.n_groups as usize {
        return root.group_file_data_ids[..root.n_groups as usize]
            .iter()
            .enumerate()
            .map(|(index, &fdid)| {
                (fdid != 0)
                    .then_some(fdid)
                    .ok_or_else(|| format!("WMO root FDID {root_fdid} group {index}: GFID is zero"))
            })
            .collect();
    }
    let root_path = resolver.resolve_path(root_fdid).ok_or_else(|| {
        format!("WMO root FDID {root_fdid}: no complete GFID and not in listfile")
    })?;
    let base = root_path.trim_end_matches(".wmo");
    (0..root.n_groups)
        .map(|index| {
            let group_path = format!("{base}_{index:03}.wmo");
            resolver.lookup_path(&group_path).ok_or_else(|| {
                format!("WMO root FDID {root_fdid} group {index}: {group_path} not in listfile")
            })
        })
        .collect()
}

fn read_required_wmo(
    resolver: &CascListfileResolver,
    data_root: &Path,
    fdid: u32,
    context: &str,
) -> Result<PathBuf, String> {
    let cache_path = data_root.join("models").join(format!("{fdid}.wmo"));
    crate::assets::creature::cache_required(resolver, fdid, &cache_path)
        .map_err(|error| format!("WMO {context}: {error}"))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use game_engine_core::{adt::WmoPlacement, asset_product::AssetProduct};
    use md5::Md5;
    use osso_asset_resolver::{AssetResolverConfig, CascListfileResolver};
    use serde_json::json;
    use sha2::{Digest, Sha256};

    use super::{read_placement, resolve_group_fdids};

    fn placement(fdid: Option<u32>, path: Option<&str>) -> WmoPlacement {
        WmoPlacement {
            name_id: 0,
            unique_id: 0,
            position: [0.0; 3],
            rotation: [0.0; 3],
            extents_min: [0.0; 3],
            extents_max: [0.0; 3],
            flags: 0,
            doodad_set: 0,
            name_set: 0,
            scale: 1.0,
            fdid,
            path: path.map(str::to_owned),
        }
    }

    fn cached_data_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
    }

    fn resolver(data_root: &Path) -> CascListfileResolver {
        CascListfileResolver::new(
            AssetResolverConfig::new()
                .with_data_root(data_root)
                .with_shared_data_root(data_root),
        )
    }

    fn append_chunk(data: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        data.extend_from_slice(tag);
        data.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        data.extend_from_slice(payload);
    }

    fn synthetic_root(group_fdid: u32) -> Vec<u8> {
        let mut root = Vec::new();
        let mut mohd = vec![0; 64];
        mohd[4..8].copy_from_slice(&1_u32.to_le_bytes());
        append_chunk(&mut root, b"DHOM", &mohd);
        append_chunk(&mut root, b"DIFG", &group_fdid.to_le_bytes());
        root
    }

    fn synthetic_group(flags: u32) -> Vec<u8> {
        let mut mogp = vec![0; 0x44];
        mogp[8..12].copy_from_slice(&flags.to_le_bytes());
        let vertices = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let vertices = vertices
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>();
        append_chunk(&mut mogp, b"TVOM", &vertices);
        let indices = [0_u16, 1, 2]
            .into_iter()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        append_chunk(&mut mogp, b"IVOM", &indices);
        append_chunk(&mut mogp, b"YPOM", &[0x08, 0]);

        let mut group = Vec::new();
        append_chunk(&mut group, b"PGOM", &mogp);
        group
    }

    fn receipt(product: &str, build_key: &str, fdid: u32, bytes: &[u8]) -> serde_json::Value {
        let path = format!("products/{product}/{build_key}/models/{fdid}.wmo");
        json!({
            "product": product,
            "build": "synthetic",
            "build_key": build_key,
            "fdid": fdid,
            "kind": "wmo",
            "path": path,
            "bytes": bytes.len(),
            "sha256": format!("{:x}", Sha256::digest(bytes)),
            "content_key": format!("{:x}", Md5::digest(bytes)),
        })
    }

    fn temporary_data_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "native-wmo-assets-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn forever_map_uses_scoped_wmo_root_and_group_while_retail_uses_flat_bytes() {
        const ROOT_FDID: u32 = 108_658;
        const RETAIL_GROUP_FDID: u32 = 108_659;
        const FOREVER_GROUP_FDID: u32 = 108_660;
        const RETAIL_GROUP_FLAGS: u32 = 0;
        const FOREVER_GROUP_FLAGS: u32 = 0x8;
        let forever_root_key = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let forever_group_key = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let temp = temporary_data_root();
        let flat_models = temp.join("models");
        let forever_root_path = temp.join(format!(
            "products/{}/{}/models/{ROOT_FDID}.wmo",
            AssetProduct::Forever.as_str(),
            forever_root_key,
        ));
        let forever_group_path = temp.join(format!(
            "products/{}/{}/models/{FOREVER_GROUP_FDID}.wmo",
            AssetProduct::Forever.as_str(),
            forever_group_key,
        ));
        fs::create_dir_all(&flat_models).unwrap();
        fs::create_dir_all(forever_root_path.parent().unwrap()).unwrap();
        fs::create_dir_all(forever_group_path.parent().unwrap()).unwrap();

        let flat_root = synthetic_root(RETAIL_GROUP_FDID);
        let scoped_root = synthetic_root(FOREVER_GROUP_FDID);
        let flat_group = synthetic_group(RETAIL_GROUP_FLAGS);
        let scoped_group = synthetic_group(FOREVER_GROUP_FLAGS);
        fs::write(flat_models.join(format!("{ROOT_FDID}.wmo")), &flat_root).unwrap();
        fs::write(
            flat_models.join(format!("{RETAIL_GROUP_FDID}.wmo")),
            &flat_group,
        )
        .unwrap();
        fs::write(&forever_root_path, &scoped_root).unwrap();
        fs::write(&forever_group_path, &scoped_group).unwrap();

        let receipts = json!({
            "version": 1,
            "assets": [
                receipt(AssetProduct::Forever.as_str(), forever_root_key, ROOT_FDID, &scoped_root),
                receipt(AssetProduct::Forever.as_str(), forever_group_key, FOREVER_GROUP_FDID, &scoped_group),
            ],
        });
        fs::create_dir_all(temp.join("cache")).unwrap();
        fs::write(
            temp.join("cache/model-asset-index.json"),
            receipts.to_string(),
        )
        .unwrap();

        let resolver = resolver(&temp);
        let placement = placement(Some(ROOT_FDID), None);
        let retail = read_placement(&resolver, &temp, &placement, AssetProduct::Retail)
            .expect("Retail map WMO");
        let forever = read_placement(&resolver, &temp, &placement, AssetProduct::Forever)
            .expect("Forever map WMO");

        assert_eq!(retail.root.group_file_data_ids, [RETAIL_GROUP_FDID]);
        assert_eq!(retail.groups[0].group.header.flags, RETAIL_GROUP_FLAGS);
        assert_eq!(forever.root.group_file_data_ids, [FOREVER_GROUP_FDID]);
        assert_eq!(forever.groups[0].group.header.flags, FOREVER_GROUP_FLAGS);
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn loads_all_abbey_groups_from_path_placement() {
        let data_root = cached_data_root();
        let asset = read_placement(
            &resolver(&data_root),
            &data_root,
            &placement(
                None,
                Some("world/wmo/azeroth/buildings/nsabbey/nsabbey.wmo"),
            ),
            AssetProduct::Retail,
        )
        .expect("authored Abbey WMO");
        assert_eq!(asset.root_fdid, 107_074);
        assert_eq!(asset.root.n_groups, 13);
        assert_eq!(asset.groups.len(), 13);
        for (index, group) in asset.groups.iter().enumerate() {
            assert_eq!(group.index as usize, index);
            assert!(!group.group.geometry.vertices.is_empty());
            assert!(!group.batches.is_empty());
            assert!(group.batches.iter().any(|batch| !batch.indices.is_empty()));
        }
    }

    #[test]
    fn loads_stockade_gfid_groups_from_fdid_placement() {
        let data_root = cached_data_root();
        let asset = read_placement(
            &resolver(&data_root),
            &data_root,
            &placement(Some(108_631), None),
            AssetProduct::Retail,
        )
        .expect("authored Stockade WMO");
        assert_eq!(asset.root_fdid, 108_631);
        assert_eq!(asset.root.n_groups, 27);
        assert_eq!(asset.root.group_file_data_ids.len(), 81);
        assert_eq!(asset.groups.len(), 27);
        for (index, group) in asset.groups.iter().enumerate() {
            assert_eq!(group.index as usize, index);
            assert!(!group.group.geometry.vertices.is_empty());
            assert!(!group.batches.is_empty());
        }
        assert_eq!(asset.root.group_file_data_ids[26], 2_058_163);
    }

    #[test]
    fn legacy_root_without_gfid_loads_all_named_groups() {
        let data_root = cached_data_root();
        let temp = temporary_data_root();
        let models = temp.join("models");
        fs::create_dir_all(&models).unwrap();
        let mut root = fs::read(data_root.join("models/107074.wmo")).unwrap();
        let tag = root.windows(4).position(|bytes| bytes == b"DIFG").unwrap();
        root[tag..tag + 4].copy_from_slice(b"XXXX");
        fs::write(models.join("107074.wmo"), root).unwrap();
        let stem = "world/wmo/azeroth/buildings/nsabbey/nsabbey";
        let mut listfile = format!("107074;{stem}.wmo\n");
        for index in 0..13 {
            let fdid = 107_075 + index;
            listfile.push_str(&format!("{fdid};{stem}_{index:03}.wmo\n"));
            fs::copy(
                data_root.join(format!("models/{fdid}.wmo")),
                models.join(format!("{fdid}.wmo")),
            )
            .unwrap();
        }
        fs::write(temp.join("community-listfile.csv"), listfile).unwrap();
        let asset = read_placement(
            &resolver(&temp),
            &temp,
            &placement(Some(107_074), None),
            AssetProduct::Retail,
        )
        .expect("legacy authored group names");
        assert_eq!(asset.groups.len(), 13);
        assert_eq!(
            resolve_group_fdids(&resolver(&temp), 107_074, &asset.root).unwrap(),
            (107_075..=107_087).collect::<Vec<_>>()
        );
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn missing_gfid_slot_rejects_incomplete_root() {
        let temp = temporary_data_root();
        let models = temp.join("models");
        fs::create_dir_all(&models).unwrap();
        let mut root = fs::read(cached_data_root().join("models/107074.wmo")).unwrap();
        let tag = root.windows(4).position(|bytes| bytes == b"DIFG").unwrap();
        root[tag + 8..tag + 12].copy_from_slice(&0_u32.to_le_bytes());
        fs::write(models.join("107074.wmo"), root).unwrap();
        let error = read_placement(
            &resolver(&temp),
            &temp,
            &placement(Some(107_074), None),
            AssetProduct::Retail,
        )
        .err()
        .expect("missing group FDID");
        assert!(error.contains("group 0"), "{error}");
        assert!(error.contains("GFID is zero"), "{error}");
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn unresolved_root_path_is_an_error() {
        let data_root = cached_data_root();
        let error = read_placement(
            &resolver(&data_root),
            &data_root,
            &placement(None, Some("world/wmo/nonexistent/missing.wmo")),
            AssetProduct::Retail,
        )
        .err()
        .expect("unresolved root");
        assert!(
            error.contains("world/wmo/nonexistent/missing.wmo"),
            "{error}"
        );
    }

    #[test]
    fn corrupt_root_and_required_group_are_contextual_errors() {
        let temp = temporary_data_root();
        let models = temp.join("models");
        fs::create_dir_all(&models).unwrap();
        let root_path = models.join("107074.wmo");
        fs::write(&root_path, b"broken").unwrap();
        let resolver = resolver(&temp);
        let abbey = placement(Some(107_074), None);
        let error = read_placement(&resolver, &temp, &abbey, AssetProduct::Retail)
            .err()
            .expect("corrupt root");
        assert!(error.contains("107074.wmo"), "{error}");

        fs::copy(cached_data_root().join("models/107074.wmo"), &root_path).unwrap();
        fs::write(models.join("107075.wmo"), b"broken").unwrap();
        let error = read_placement(&resolver, &temp, &abbey, AssetProduct::Retail)
            .err()
            .expect("corrupt required group");
        assert!(error.contains("group 0"), "{error}");
        assert!(error.contains("107075.wmo"), "{error}");
        fs::remove_dir_all(&temp).unwrap();
    }
}
