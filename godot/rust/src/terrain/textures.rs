//! Product-scoped terrain BLP caching, independent of Godot resource creation.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    sync::Arc,
};

use game_engine_core::{
    adt,
    asset_product::{AssetProduct, AssetTexture},
    blp,
};

/// One decoded image may be shared by every tile and layer referencing its product and FDID.
pub(crate) struct TerrainTexture {
    pub fdid: u32,
    pub image: Arc<blp::RgbaImage>,
}

pub(crate) struct TerrainLayerTextures {
    pub diffuse_fdid: u32,
    pub diffuse: Arc<blp::RgbaImage>,
    pub height: Option<TerrainTexture>,
}

#[derive(Default)]
pub(crate) struct TerrainTextureCache {
    decoded: HashMap<AssetTexture, Arc<blp::RgbaImage>>,
}

impl TerrainTextureCache {
    pub fn clear(&mut self) {
        self.decoded.clear();
    }

    /// Returns only indices actually referenced by MCNK layers, keyed by MCLY texture index.
    pub fn load_for_tile(
        &mut self,
        product: AssetProduct,
        data_root: &Path,
        tex: &adt::AdtTexData,
    ) -> Result<BTreeMap<u32, TerrainLayerTextures>, String> {
        let mut layers = BTreeMap::new();
        for index in tex
            .chunk_layers
            .iter()
            .flat_map(|chunk| &chunk.layers)
            .map(|layer| layer.texture_index)
        {
            if layers.contains_key(&index) {
                continue;
            }
            let authored = *tex
                .texture_fdids
                .get(index as usize)
                .ok_or_else(|| format!("MCLY texture index {index} has no MDID entry"))?;
            // WebWowViewerCpp adtObject.cpp:528: the MDID texture itself, usually the
            // `_s.blp` whose alpha is the layer's specular mask (adtShader.frag.slang).
            let diffuse_fdid = authored;
            let diffuse = self.load_diffuse(product, data_root, diffuse_fdid)?;
            let height = tex
                .height_texture_fdids
                .get(index as usize)
                .copied()
                .filter(|&fdid| fdid != 0)
                .map(|fdid| {
                    self.load_image(product, data_root, fdid)
                        .map(|image| TerrainTexture { fdid, image })
                })
                .transpose()?;
            layers.insert(
                index,
                TerrainLayerTextures {
                    diffuse_fdid,
                    diffuse,
                    height,
                },
            );
        }
        Ok(layers)
    }

    fn load_diffuse(
        &mut self,
        product: AssetProduct,
        data_root: &Path,
        fdid: u32,
    ) -> Result<Arc<blp::RgbaImage>, String> {
        if fdid != 0 {
            return self.load_image(product, data_root, fdid);
        }
        // Retail 70688 E2: an assigned but unresolved diffuse remains a layer and
        // binds the internal 1x1 0x3f3f3f texture, not an area-LOD 0x808080 fill.
        let image = self
            .decoded
            .entry(AssetTexture { product, fdid: 0 })
            .or_insert_with(|| {
                Arc::new(blp::RgbaImage {
                    width: 1,
                    height: 1,
                    pixels: vec![0x3f, 0x3f, 0x3f, 0xff],
                })
            });
        Ok(Arc::clone(image))
    }

    pub fn load_image(
        &mut self,
        product: AssetProduct,
        data_root: &Path,
        fdid: u32,
    ) -> Result<Arc<blp::RgbaImage>, String> {
        let texture = AssetTexture { product, fdid };
        if let Some(image) = self.decoded.get(&texture) {
            return Ok(Arc::clone(image));
        }
        let io = crate::profile::span(|| "phase.asset_io.terrain_texture".to_owned());
        let address = crate::assets::creature::cache_wmo_texture(data_root, texture)?;
        let path = address.dir.join(format!("{fdid}.blp"));
        let bytes =
            fs::read(&path).map_err(|error| format!("FDID {fdid} {}: {error}", path.display()))?;
        drop(io);
        let _decode = crate::profile::span(|| "phase.blp_decode.terrain".to_owned());
        let image = blp::decode_rgba(&bytes)
            .map_err(|error| format!("FDID {fdid} {}: {error}", path.display()))?;
        let image = Arc::new(image);
        self.decoded.insert(texture, Arc::clone(&image));
        Ok(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::assets::NativeTerrainAssets;
    use game_engine_core::adt;
    use serde_json::json;
    use std::{
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    };

    fn fixture() -> (PathBuf, adt::AdtTexData) {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = NativeTerrainAssets::new(data_root.clone());
        let tile = assets.read_tile("azeroth", 32, 48).expect("cached tile");
        (data_root, tile.tex.expect("texture companion"))
    }

    fn solid_palettized_blp(red: u8, green: u8) -> Vec<u8> {
        const HEADER_SIZE: usize = 148;
        const PALETTE_SIZE: usize = 256 * 4;
        const MIP_OFFSET: usize = HEADER_SIZE + PALETTE_SIZE;
        let mut bytes = vec![0; MIP_OFFSET];
        bytes[..4].copy_from_slice(b"BLP2");
        bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
        bytes[8] = 1;
        bytes[9] = 8;
        bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        bytes[20..24].copy_from_slice(&(MIP_OFFSET as u32).to_le_bytes());
        bytes[84..88].copy_from_slice(&2u32.to_le_bytes());
        bytes[HEADER_SIZE..HEADER_SIZE + 4].copy_from_slice(&[0, green, red, 255]);
        bytes.extend([0, 255]);
        bytes
    }

    fn write_scoped_texture_fixture(fdid: u32, flat: &[u8], forever: &[u8]) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let data_root = std::env::temp_dir().join(format!(
            "terrain-texture-product-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let flat_path = data_root.join(format!("textures/{fdid}.blp"));
        std::fs::create_dir_all(flat_path.parent().unwrap()).unwrap();
        std::fs::write(&flat_path, flat).unwrap();

        let build_key = "9006ba6948388dd0d4a0578e64b8a92e";
        let scoped_path = data_root.join(format!(
            "products/wow_classic_beta/{build_key}/textures/{fdid}.blp"
        ));
        std::fs::create_dir_all(scoped_path.parent().unwrap()).unwrap();
        std::fs::write(&scoped_path, forever).unwrap();

        let receipt = json!({
            "product": "wow_classic_beta",
            "build_key": build_key,
            "build": "1.60.1.70790",
            "fdid": fdid,
            "kind": "blp",
            "path": format!("products/wow_classic_beta/{build_key}/textures/{fdid}.blp"),
            "bytes": forever.len(),
            "sha256": "a".repeat(64),
            "content_key": "b".repeat(32),
        });
        let index_dir = data_root.join("cache");
        std::fs::create_dir_all(&index_dir).unwrap();
        std::fs::write(
            index_dir.join("model-asset-index.json"),
            json!({"version": 1, "assets": [receipt]}).to_string(),
        )
        .unwrap();
        data_root
    }

    #[test]
    fn loads_only_referenced_authored_diffuse_and_reuses_pixels_across_tile_loads() {
        let (data_root, mut tex) = fixture();
        // This tile's MDID starts at 186770 (aeriepeaksscrubbrushbase_s.blp); its alpha
        // is the specular mask, where the plain 186769 is opaque everywhere.
        // MHID is all zero: no authored height images.
        let mut cache = TerrainTextureCache::default();
        let all = cache
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .expect("tile textures");
        let first = all.get(&0).expect("referenced first layer");
        assert_eq!(first.diffuse_fdid, 186770);
        let alphas: Vec<u8> = first
            .diffuse
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect();
        assert!(alphas.iter().any(|&alpha| alpha < 128), "no specular mask");
        assert_eq!((first.diffuse.width, first.diffuse.height), (256, 256));
        assert_eq!(first.diffuse.pixels.len(), 256 * 256 * 4);
        assert!(first.height.is_none());
        assert_eq!(all.len(), 10);

        let again = cache
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .expect("second tile");
        assert!(Arc::ptr_eq(
            &first.diffuse,
            &again.get(&0).expect("same texture index").diffuse
        ));
        tex.chunk_layers.truncate(1);
        let subset = cache
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .expect("one chunk");
        assert_eq!(subset.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
    }

    #[test]
    fn zero_diffuse_keeps_authored_layers_and_shares_internal_dark_gray() {
        let (data_root, mut tex) = fixture();
        tex.chunk_layers.truncate(1);
        let indices_before: Vec<_> = tex.chunk_layers[0]
            .layers
            .iter()
            .map(|layer| layer.texture_index)
            .collect();
        for &index in &indices_before {
            tex.texture_fdids[index as usize] = 0;
        }
        let mut cache = TerrainTextureCache::default();
        let images = cache
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .unwrap();
        let first = &images[&indices_before[0]];
        assert_eq!(first.diffuse_fdid, 0);
        assert_eq!((first.diffuse.width, first.diffuse.height), (1, 1));
        assert_eq!(first.diffuse.pixels, [0x3f, 0x3f, 0x3f, 0xff]);
        assert_eq!(tex.chunk_layers[0].layers.len(), indices_before.len());
        for index in &indices_before {
            assert!(Arc::ptr_eq(&first.diffuse, &images[index].diffuse));
        }
        let again = cache
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .unwrap();
        assert!(Arc::ptr_eq(
            &first.diffuse,
            &again[&indices_before[0]].diffuse
        ));
    }

    #[test]
    fn dawn_infinite_13_48_keeps_all_twenty_eight_zero_base_layers() {
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let assets = NativeTerrainAssets::new(data_root);
        let tile = assets.read_tile("2579", 13, 48).expect("FDID-0 tile loads");
        let tex = tile.tex.as_ref().unwrap();
        assert_eq!(tex.texture_fdids[6], 0);
        let base_layers = tex
            .chunk_layers
            .iter()
            .filter(|chunk| {
                chunk
                    .layers
                    .first()
                    .is_some_and(|layer| layer.texture_index == 6)
            })
            .count();
        assert_eq!(base_layers, 28);
        let image = &tile.textures[&6].diffuse;
        assert_eq!((image.width, image.height), (1, 1));
        assert_eq!(image.pixels, [0x3f, 0x3f, 0x3f, 0xff]);
    }

    #[test]
    fn mdid_pointing_to_a_plain_diffuse_preserves_authored_fdid() {
        let (data_root, mut tex) = fixture();
        tex.chunk_layers.truncate(1);
        let index = tex.chunk_layers[0].layers[0].texture_index as usize;
        tex.texture_fdids[index] = 186769;
        let layers = TerrainTextureCache::default()
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .expect("direct diffuse MDID");
        assert_eq!(layers.get(&(index as u32)).unwrap().diffuse_fdid, 186769);
    }

    #[test]
    fn missing_mdid_reference_is_an_error_not_an_empty_layer() {
        let (data_root, mut tex) = fixture();
        tex.chunk_layers[0].layers[0].texture_index = tex.texture_fdids.len() as u32;
        let error = TerrainTextureCache::default()
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .err()
            .expect("invalid index");
        assert!(error.contains("texture index"), "{error}");
    }

    #[test]
    fn unresolved_mdid_fdid_does_not_guess_previous_id() {
        let (data_root, mut tex) = fixture();
        let index = tex.chunk_layers[0].layers[0].texture_index as usize;
        tex.texture_fdids[index] = 999_999_999;
        let error = TerrainTextureCache::default()
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .err()
            .expect("missing FDID");
        assert!(error.contains("999999999"), "{error}");
    }

    #[test]
    fn zero_height_is_absent_but_referenced_height_is_decoded() {
        let (data_root, mut tex) = fixture();
        tex.chunk_layers.truncate(1);
        let index = tex.chunk_layers[0].layers[0].texture_index as usize;
        tex.height_texture_fdids[index] = 878974;
        let layers = TerrainTextureCache::default()
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .expect("authored height texture");
        let height = layers
            .get(&(index as u32))
            .unwrap()
            .height
            .as_ref()
            .unwrap();
        assert_eq!(height.fdid, 878974);
        assert_eq!(
            height.image.pixels.len(),
            (height.image.width * height.image.height * 4) as usize
        );
    }

    #[test]
    fn forever_map_uses_scoped_texture_bytes_while_retail_uses_flat_bytes() {
        const FDID: u32 = 1_119_319;
        let flat = solid_palettized_blp(11, 22);
        let forever = solid_palettized_blp(33, 44);
        let data_root = write_scoped_texture_fixture(FDID, &flat, &forever);
        let mut cache = TerrainTextureCache::default();

        let forever_image = cache
            .load_image(AssetProduct::Forever, &data_root, FDID)
            .expect("Forever receipt texture");
        assert_eq!(forever_image.pixels, [33, 44, 0, 255]);

        let retail_image = cache
            .load_image(AssetProduct::Retail, &data_root, FDID)
            .expect("Retail flat texture");
        assert_eq!(retail_image.pixels, [11, 22, 0, 255]);
        assert_ne!(forever_image.pixels, retail_image.pixels);

        std::fs::remove_dir_all(data_root).expect("remove product texture fixture");
    }

    #[test]
    fn published_forever_receipt_for_1119319_differs_from_retail_flat_texture() {
        const FDID: u32 = 1_119_319;
        let data_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let mut cache = TerrainTextureCache::default();

        let forever = cache
            .load_image(AssetProduct::Forever, &data_root, FDID)
            .expect("published Forever receipt texture");
        let retail = cache
            .load_image(AssetProduct::Retail, &data_root, FDID)
            .expect("Retail flat texture");

        assert_ne!(forever.pixels, retail.pixels);
    }

    #[test]
    fn invalid_cached_blp_reports_fdid_and_decode_error() {
        let (data_root, _) = fixture();
        let isolated = data_root
            .join("cache")
            .join(format!("terrain-texture-test-{}", std::process::id()));
        let texture_dir = isolated.join("textures");
        std::fs::create_dir_all(&texture_dir).expect("isolated cache directory");
        std::fs::write(texture_dir.join("186769.blp"), b"not a BLP")
            .expect("corrupt cache fixture");
        let error = TerrainTextureCache::default()
            .load_image(AssetProduct::Retail, &isolated, 186769)
            .err()
            .expect("invalid cached BLP");
        std::fs::remove_dir_all(&isolated).expect("remove isolated cache fixture");
        assert!(error.contains("186769"), "{error}");
        assert!(error.contains("Failed to load BLP"), "{error}");
    }

    #[test]
    fn missing_referenced_height_is_not_treated_as_zero_height() {
        let (data_root, mut tex) = fixture();
        tex.chunk_layers.truncate(1);
        let index = tex.chunk_layers[0].layers[0].texture_index as usize;
        tex.height_texture_fdids[index] = 999_999_999;
        let error = TerrainTextureCache::default()
            .load_for_tile(AssetProduct::Retail, &data_root, &tex)
            .err()
            .expect("missing height texture");
        assert!(error.contains("999999999"), "{error}");
    }
}
