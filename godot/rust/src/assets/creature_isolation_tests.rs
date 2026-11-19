//! Real file acquisition/parsing and BLP decode boundaries; no GPU allocation.
use super::*;
use game_engine_core::asset_product::AssetProduct;
use osso_asset_resolver::AssetIdentity;
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};

const MODEL_FDID: u32 = 126278;
const RETAIL_KEY: &str = "dcfc90fffd79ba00406ae46f5f657592";
const FOREVER_KEY: &str = "e8dd824cf6c3d96cd01f804ca2ea5a63";

/// A data root whose seeded files carry verified receipts in `cache/model-asset-index.json`.
/// The engine caches a root's index on first load, so tests record every receipt first.
struct Fixture(PathBuf, std::cell::RefCell<Vec<serde_json::Value>>);
impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "native-model-identity-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        Self(root, Default::default())
    }
    fn resolver(&self, identity: &AssetIdentity) -> CascListfileResolver {
        CascListfileResolver::new(
            AssetResolverConfig::new()
                .with_data_root(&self.0)
                .with_shared_data_root(&self.0)
                .with_cache_root(self.0.join("cache"))
                .with_identity(identity.clone()),
        )
    }
    fn seed(&self, identity: &AssetIdentity, relative: &str, bytes: &[u8]) -> PathBuf {
        self.record(identity, relative, bytes.len());
        let path = identity.asset_path(&self.0, relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        path
    }
    /// A verified receipt for `relative` in `identity`'s namespace, whether or not the
    /// file exists.
    fn record(&self, identity: &AssetIdentity, relative: &str, bytes: usize) {
        let (stem, kind) = Path::new(relative)
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.split_once('.'))
            .unwrap();
        let build = match identity.product() {
            "wow" => "12.1.0.69933",
            _ => "1.60.1.70291",
        };
        let mut receipts = self.1.borrow_mut();
        receipts.push(
            json!({"product": identity.product(), "build_key": identity.build_key(),
            "build": build, "fdid": stem.parse::<u32>().unwrap(), "kind": kind,
            "path": format!("products/{}/{}/{relative}", identity.product(), identity.build_key()),
            "bytes": bytes, "sha256": "a".repeat(64), "content_key": "b".repeat(32)}),
        );
        fs::create_dir_all(self.0.join("cache")).unwrap();
        fs::write(
            self.0.join("cache/model-asset-index.json"),
            json!({"version": 1, "assets": *receipts}).to_string(),
        )
        .unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn chunk(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut bytes = tag.to_vec();
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend(body);
    bytes
}

fn model_with_vertex(x: f32) -> Vec<u8> {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models/126278.m2");
    let bytes = fs::read(source).unwrap();
    let mut model = Vec::new();
    let mut offset = 0;
    while offset + 8 <= bytes.len() {
        let tag: [u8; 4] = bytes[offset..offset + 4].try_into().unwrap();
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let mut body = bytes[offset + 8..offset + 8 + size].to_vec();
        if &tag == b"MD21" {
            let vertex = u32::from_le_bytes(body[64..68].try_into().unwrap()) as usize;
            body[vertex..vertex + 4].copy_from_slice(&x.to_le_bytes());
        }
        // Animation acquisition has its own concrete chain fixture below.
        if &tag != b"AFID" {
            model.extend(chunk(&tag, &body));
        }
        offset += size + 8;
    }
    model
}

#[test]
fn model_asset_parsed_same_fdid_models_keep_both_product_namespaces() {
    let fixture = Fixture::new();
    let skin =
        fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models/12627800.skin"))
            .unwrap();
    let retail = AssetIdentity::new("wow", RETAIL_KEY).unwrap();
    let forever = AssetIdentity::new("wow_classic_beta", FOREVER_KEY).unwrap();
    for (identity, x) in [(&retail, 1.25), (&forever, 7.5)] {
        let model = model_with_vertex(x);
        let skin_fdid = m2::parse_asset_references(&model).unwrap().skin_fdids[0];
        fixture.seed(identity, "models/126278.m2", &model);
        fixture.seed(identity, &format!("models/{skin_fdid}.skin"), &skin);
    }
    for (identity, x) in [(&retail, 1.25), (&forever, 7.5), (&retail, 1.25)] {
        let cached = load_model_files(&fixture.resolver(identity), &fixture.0, MODEL_FDID).unwrap();
        assert_eq!(cached.model.vertices[0].position[0], x);
        assert_eq!(
            cached.path,
            identity.asset_path(&fixture.0, "models/126278.m2")
        );
    }
}

#[test]
fn model_asset_sfid_skid_and_external_animation_acquisition_inherit_the_model_identity() {
    let fixture = Fixture::new();
    let retail = AssetIdentity::new("wow", RETAIL_KEY).unwrap();
    let forever = AssetIdentity::new("wow_classic_beta", FOREVER_KEY).unwrap();
    let mut references = chunk(b"MD21", b"MD20");
    references.extend(chunk(b"SFID", &1001u32.to_le_bytes()));
    references.extend(chunk(b"SKID", &1002u32.to_le_bytes()));
    let mut afid = 0u16.to_le_bytes().to_vec();
    afid.extend(0u16.to_le_bytes());
    afid.extend(1003u32.to_le_bytes());
    let skeleton = chunk(b"AFID", &afid);
    let products = [
        (&retail, b"retail".as_slice()),
        (&forever, b"forever".as_slice()),
    ];
    for (identity, receipt) in products {
        fixture.seed(identity, "models/126278.m2", &references);
        fixture.seed(identity, "models/1001.skin", receipt);
        fixture.seed(identity, "models/1002.skel", &skeleton);
        fixture.seed(identity, "models/1003.anim", receipt);
    }
    for (identity, receipt) in products {
        let path = cache_model_files(&fixture.resolver(identity), &fixture.0, MODEL_FDID).unwrap();
        assert_eq!(path, identity.asset_path(&fixture.0, "models/126278.m2"));
        let dir = path.parent().unwrap();
        assert_eq!(fs::read(dir.join("1001.skin")).unwrap(), receipt);
        assert_eq!(fs::read(dir.join("1002.skel")).unwrap(), skeleton);
        assert!(!dir.join("12627800.skin").exists());
        assert!(!dir.join("126278.skel").exists());
        assert_eq!(fs::read(dir.join("1003.anim")).unwrap(), receipt);
    }
}

#[test]
fn model_asset_runtime_receipts_select_pinned_namespaces_without_casc() {
    if let Some(root) = std::env::var_os("MODEL_ASSET_CHILD_ROOT") {
        let root = PathBuf::from(root);
        osso_asset_resolver::set_casc_access_hook(|error| panic!("{error}")).unwrap();
        osso_asset_resolver::configure_runtime_mode_from_env().unwrap();
        for (product, x) in [
            (AssetProduct::Retail, 1.25),
            (AssetProduct::Forever, 7.5),
            (AssetProduct::Retail, 1.25),
        ] {
            let resolver = authored_model_resolver(&root, product, MODEL_FDID).unwrap();
            assert_eq!(
                resolver.runtime_mode(),
                osso_asset_resolver::AssetRuntimeMode::ExtractedOnly
            );
            let parsed = load_model_files(&resolver, &root, MODEL_FDID).unwrap();
            assert_eq!(parsed.model.vertices[0].position[0], x);
            assert!(
                parsed
                    .path
                    .starts_with(root.join("products").join(product.as_str()))
            );
        }
        let display = CreatureDisplay {
            source_product: AssetProduct::Forever,
            model_fdid: MODEL_FDID,
            uses_display_geosets: false,
            skin_fdids: [0; 4],
            scale_milli: 1000,
            model_alpha: 255,
            model_box_height: Some(2.0),
            pet_instance_scale_milli: 1000,
        };
        let parsed = load_display_model_files(&root, &display).unwrap();
        assert_eq!(
            parsed.model.vertices[0].position[0], 7.5,
            "display worker borrowed Retail pixels/model"
        );
        let resolver =
            authored_model_resolver(&root, AssetProduct::Forever, MODEL_FDID + 1).unwrap();
        let error = load_model_files(&resolver, &root, MODEL_FDID + 1)
            .err()
            .expect("missing qualified model borrowed legacy bytes");
        assert!(error.contains("wow_classic_beta"));
        assert_eq!(osso_asset_resolver::forbidden_casc_access_count(), 0);
        assert!(!root.join("home/.cache").exists());
        return;
    }
    let fixture = Fixture::new();
    let skin =
        fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/models/12627800.skin"))
            .unwrap();
    for (product, key, x) in [
        (AssetProduct::Retail, RETAIL_KEY, 1.25),
        (AssetProduct::Forever, FOREVER_KEY, 7.5),
    ] {
        let identity = AssetIdentity::new(product.as_str(), key).unwrap();
        let bytes = model_with_vertex(x);
        let skin_fdid = m2::parse_asset_references(&bytes).unwrap().skin_fdids[0];
        fixture.seed(&identity, "models/126278.m2", &bytes);
        fixture.seed(&identity, &format!("models/{skin_fdid}.skin"), &skin);
    }
    // A receipted Forever model whose file is absent must not borrow the legacy bytes.
    let forever = AssetIdentity::new("wow_classic_beta", FOREVER_KEY).unwrap();
    fixture.record(&forever, "models/126279.m2", 1);
    // Valid legacy models deliberately tempt an unqualified resolver in a fresh process.
    fs::create_dir_all(fixture.0.join("models")).unwrap();
    let legacy_model = model_with_vertex(1.25);
    let legacy_skin_fdid = m2::parse_asset_references(&legacy_model)
        .unwrap()
        .skin_fdids[0];
    for fdid in [MODEL_FDID, MODEL_FDID + 1] {
        fs::write(fixture.0.join(format!("models/{fdid}.m2")), &legacy_model).unwrap();
    }
    fs::write(
        fixture.0.join(format!("models/{legacy_skin_fdid}.skin")),
        &skin,
    )
    .unwrap();
    fs::create_dir_all(fixture.0.join("home")).unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "assets::creature::isolation_tests::model_asset_runtime_receipts_select_pinned_namespaces_without_casc", "--nocapture"])
        .env_clear().env("HOME", fixture.0.join("home"))
        .env("WOW_INSTALL_PATH", fixture.0.join("no-install"))
        .env("WOW_DATA_PATH", fixture.0.join("no-install/Data"))
        .env("GAME_ENGINE_ASSET_MODE", "extracted-only")
        .env("MODEL_ASSET_CHILD_ROOT", &fixture.0).output().unwrap();
    assert!(
        result.status.success(),
        "qualified runtime failed: {}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}

fn solid_palettized_blp(red: u8, green: u8) -> Vec<u8> {
    const HEADER_SIZE: usize = 148;
    const PALETTE_SIZE: usize = 256 * 4;
    const MIP_OFFSET: usize = HEADER_SIZE + PALETTE_SIZE;
    let mut bytes = vec![0; MIP_OFFSET];
    bytes[..4].copy_from_slice(b"BLP2");
    bytes[4..8].copy_from_slice(&1u32.to_le_bytes());
    bytes[8] = 1; // Palettized encoding, supported by the GPU decoder.
    bytes[9] = 8; // Eight-bit alpha.
    bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
    bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
    bytes[20..24].copy_from_slice(&(MIP_OFFSET as u32).to_le_bytes());
    bytes[84..88].copy_from_slice(&2u32.to_le_bytes());
    // BLP palette entries are BGRA (core/src/blp.rs); this one decodes to RGBA [red, green, 0, 255].
    bytes[HEADER_SIZE..HEADER_SIZE + 4].copy_from_slice(&[0, green, red, 255]);
    bytes.extend([0, 255]); // Palette index zero, opaque alpha.
    bytes
}

#[test]
fn model_asset_decoding_same_texture_fdid_preserves_both_products_pixels() {
    let fixture = Fixture::new();
    let retail = AssetIdentity::new("wow", RETAIL_KEY).unwrap();
    let forever = AssetIdentity::new("wow_classic_beta", FOREVER_KEY).unwrap();
    let fdid = 2_000_000_101;
    let products = [(&retail, 11, 22), (&forever, 33, 44)];
    for (identity, red, green) in products {
        fixture.seed(
            identity,
            &format!("textures/{fdid}.blp"),
            &solid_palettized_blp(red, green),
        );
    }
    for (identity, red, green) in products {
        let decoded =
            decode_new_textures(&identity.asset_root(&fixture.0), &BTreeSet::from([fdid])).unwrap();
        assert_eq!(
            decoded.len(),
            1,
            "{} lost its decoded texture",
            identity.product()
        );
        assert_eq!(decoded[0].1.data, [red, green, 0, 255]);
        assert_eq!(
            decoded[0].0.dir,
            identity.asset_root(&fixture.0).join("textures")
        );
        assert_eq!(decoded[0].0.fdid, fdid);
    }
}

#[test]
fn model_asset_missing_matching_texture_errors_and_does_not_poison_a_later_decode() {
    let fixture = Fixture::new();
    let retail = AssetIdentity::new("wow", RETAIL_KEY).unwrap();
    let fdid = 2_000_000_102;
    let root = retail.asset_root(&fixture.0);
    let requested = BTreeSet::from([fdid]);
    let blp = solid_palettized_blp(55, 66);
    fixture.record(&retail, &format!("textures/{fdid}.blp"), blp.len());
    assert!(decode_new_textures(&root, &requested).is_err());
    let path = retail.asset_path(&fixture.0, &format!("textures/{fdid}.blp"));
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, &blp).unwrap();
    let decoded = decode_new_textures(&root, &requested).unwrap();
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].1.data, [55, 66, 0, 255]);
}
