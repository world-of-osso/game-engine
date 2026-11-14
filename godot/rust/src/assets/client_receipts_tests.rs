//! Receipt misses against the local WoW install: local CASC records a verified client
//! receipt, extracted-only keeps its error, and bytes that differ from the build's root
//! are rejected. Needs the active retail install (`osso_asset_resolver::wow_install_path`).
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use game_engine_core::{asset_product::AssetProduct, model_asset_index::ModelAssetIndex};
use md5::Md5;
use osso_asset_resolver::{AssetIdentity, AssetRuntimeMode};
use sha2::{Digest, Sha256};

use super::load_or_extract_receipt_in;

/// A level-90 gear texture (the Bgremain outfit closure) absent from the empty shared index.
const FDID: u32 = 7807764;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A data root whose shared index has no receipts.
fn empty_data_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("client-receipts-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("cache")).unwrap();
    fs::write(
        root.join("cache/model-asset-index.json"),
        r#"{"version": 1, "assets": []}"#,
    )
    .unwrap();
    root
}

/// The content key the active build's root/encoding resolution gives `fdid`.
fn active_root_content_key(fdid: u32) -> String {
    let install = osso_asset_resolver::wow_install_path().expect("local WoW install");
    let resolution =
        osso_asset_resolver::casc_resolver::open_resolution_cache_for_install(install).unwrap();
    hex(&resolution
        .resolve_fdid(fdid)
        .expect("FDID in the active root")
        .0)
}

fn local_casc(
    root: &Path,
    client: &Path,
) -> Result<game_engine_core::model_asset_index::ModelAssetReceipt, String> {
    load_or_extract_receipt_in(
        root,
        Some(client),
        AssetRuntimeMode::LocalCasc,
        AssetProduct::Retail,
        FDID,
        "blp",
    )
}

#[test]
fn local_casc_miss_records_a_verified_client_receipt_and_rejects_other_bytes() {
    let root = empty_data_root("local");
    let client = root.join("client");
    let receipt = local_casc(&root, &client).unwrap();

    let bytes = fs::read(root.join(&receipt.path)).unwrap();
    assert_eq!(
        receipt.path,
        format!("products/wow/{}/textures/{FDID}.blp", receipt.build_key)
    );
    assert_eq!(receipt.content_key, active_root_content_key(FDID));
    assert_eq!(hex(&Md5::digest(&bytes)), receipt.content_key);
    assert_eq!(hex(&Sha256::digest(&bytes)), receipt.sha256);
    assert_eq!(receipt.bytes, bytes.len() as u64);
    assert_eq!(&bytes[..4], b"BLP2");
    assert!(!receipt.build.is_empty());

    let fragment = fs::read_to_string(client.join("model-asset-receipts-wow.json")).unwrap();
    let recorded = ModelAssetIndex::from_json(&fragment).unwrap();
    let recorded = recorded.receipt(AssetProduct::Retail, FDID, "blp").unwrap();
    assert_eq!(recorded.path, receipt.path);
    assert_eq!(recorded.sha256, receipt.sha256);
    // The shared cache keeps only the index it started with.
    let shared: Vec<_> = fs::read_dir(root.join("cache")).unwrap().collect();
    assert_eq!(shared.len(), 1);

    // A file already at the build's path is verified, not trusted.
    let tampered = empty_data_root("tampered");
    let tampered_client = tampered.join("client");
    let path = tampered.join(&receipt.path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut forged = bytes.clone();
    forged[bytes.len() - 1] ^= 0xff;
    fs::write(&path, &forged).unwrap();
    let error = local_casc(&tampered, &tampered_client).unwrap_err();
    assert!(error.contains("content key"), "{error}");
    assert!(!tampered_client.exists());

    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(tampered).unwrap();
}

#[test]
fn extracted_only_miss_keeps_its_error_and_writes_nothing() {
    let root = empty_data_root("extracted");
    let client = root.join("client");
    let error = load_or_extract_receipt_in(
        &root,
        Some(&client),
        AssetRuntimeMode::ExtractedOnly,
        AssetProduct::Retail,
        FDID,
        "blp",
    )
    .unwrap_err();
    assert!(error.contains("No verified asset receipt"), "{error}");
    assert!(!client.exists());
    assert!(!root.join("products").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn model_reader_uses_resolved_skin_after_historical_owner_miss() {
    const MODEL_KEY: &str = "334a36cf5f3c32a5f7a167405487fa14";
    const OWNER_KEY: &str = "88d5e8ef05ec5a8446cdec93d142d7c6";
    const MODEL_FDID: u32 = 7321940;
    const SKIN_FDID: u32 = 7530107;

    if let Some(root) = std::env::var_os("M2_SKIN_SOURCE_CHILD") {
        let root = PathBuf::from(root);
        osso_asset_resolver::configure_runtime_mode_from_env().unwrap();
        let model_path = AssetIdentity::new("wow", MODEL_KEY)
            .unwrap()
            .asset_path(&root, &format!("models/{MODEL_FDID}.m2"));
        let stale_skin_path = AssetIdentity::new("wow", OWNER_KEY)
            .unwrap()
            .asset_path(&root, &format!("models/{SKIN_FDID}.skin"));
        assert!(!stale_skin_path.exists());

        let model = super::super::read_model_file(&model_path).unwrap();
        assert_eq!(model.bones.len(), 3);
        assert!(model.submeshes.iter().any(|mesh| mesh.mesh_part_id == 2702));

        let install = osso_asset_resolver::wow_install_path().expect("local WoW install");
        let active = super::read_active_build(install, AssetProduct::Retail).unwrap();
        assert_ne!(active.key, OWNER_KEY);
        let active_skin_path = AssetIdentity::new("wow", &active.key)
            .unwrap()
            .asset_path(&root, &format!("models/{SKIN_FDID}.skin"));
        assert!(active_skin_path.is_file(), "{}", active_skin_path.display());
        assert!(!stale_skin_path.exists());
        let skin = fs::read(active_skin_path).unwrap();
        assert_eq!(hex(&Md5::digest(&skin)), active_root_content_key(SKIN_FDID));
        return;
    }

    let install = osso_asset_resolver::wow_install_path()
        .expect("local WoW install")
        .to_owned();
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let source = data.join(format!("products/wow/{MODEL_KEY}/models/{MODEL_FDID}.m2"));
    let root = std::env::temp_dir().join(format!("model-reader-skin-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let model_path = AssetIdentity::new("wow", MODEL_KEY)
        .unwrap()
        .asset_path(&root, &format!("models/{MODEL_FDID}.m2"));
    fs::create_dir_all(model_path.parent().unwrap()).unwrap();
    fs::copy(source, &model_path).unwrap();
    fs::create_dir_all(root.join("cache")).unwrap();
    let skin = serde_json::json!({
        "product": "wow", "build": "70448", "build_key": OWNER_KEY,
        "fdid": SKIN_FDID, "kind": "skin",
        "path": format!("products/wow/{OWNER_KEY}/models/{SKIN_FDID}.skin"),
        "bytes": 1, "sha256": "a".repeat(64), "content_key": "b".repeat(32),
    });
    fs::write(
        root.join("cache/model-asset-index.json"),
        serde_json::json!({ "version": 1, "assets": [skin] }).to_string(),
    )
    .unwrap();
    let stale_skin_path = AssetIdentity::new("wow", OWNER_KEY)
        .unwrap()
        .asset_path(&root, &format!("models/{SKIN_FDID}.skin"));
    assert!(!stale_skin_path.exists());

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "assets::client_receipts::tests::model_reader_uses_resolved_skin_after_historical_owner_miss",
            "--nocapture",
        ])
        .env("GAME_ENGINE_ASSET_MODE", "local-casc")
        .env("WOW_INSTALL_PATH", install)
        .env("ASSET_RESOLVER_CACHE_DIR", root.join("resolver-cache"))
        .env("M2_SKIN_SOURCE_CHILD", &root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    fs::remove_dir_all(&root).unwrap();
    assert!(output.status.success(), "{stdout}{stderr}");
}

#[test]
fn model_texture_decode_and_read_use_active_blp_after_historical_owner_miss() {
    const OWNER_KEY: &str = "88d5e8ef05ec5a8446cdec93d142d7c6";
    const TEXTURE_FDID: u32 = 5165038;

    if let Some(root) = std::env::var_os("M2_TEXTURE_SOURCE_CHILD") {
        let root = PathBuf::from(root);
        osso_asset_resolver::configure_runtime_mode_from_env().unwrap();
        let asset_root = AssetIdentity::new("wow", OWNER_KEY)
            .unwrap()
            .asset_root(&root);
        let texture_dir = asset_root.join("textures");
        let stale_texture = texture_dir.join(format!("{TEXTURE_FDID}.blp"));
        assert!(!stale_texture.exists());

        let decoded = super::super::creature::decode_new_textures(
            &asset_root,
            &BTreeSet::from([TEXTURE_FDID]),
        )
        .unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].0.dir, texture_dir);
        assert_eq!(decoded[0].0.fdid, TEXTURE_FDID);
        assert!(decoded[0].1.width > 0 && decoded[0].1.height > 0);

        let mut missing = godot::builtin::PackedInt32Array::new();
        let (pixels, width, height) =
            super::super::material::load_texture(TEXTURE_FDID, &texture_dir, &mut missing)
                .unwrap()
                .expect("authored texture decoded");
        assert!(width > 0 && height > 0);
        assert!(!pixels.is_empty());
        assert!(missing.is_empty());

        let install = osso_asset_resolver::wow_install_path().expect("local WoW install");
        let active = super::read_active_build(install, AssetProduct::Retail).unwrap();
        assert_ne!(active.key, OWNER_KEY);
        let active_texture = AssetIdentity::new("wow", &active.key)
            .unwrap()
            .asset_path(&root, &format!("textures/{TEXTURE_FDID}.blp"));
        assert!(active_texture.is_file(), "{}", active_texture.display());
        assert!(!stale_texture.exists());
        let bytes = fs::read(active_texture).unwrap();
        assert_eq!(
            hex(&Md5::digest(&bytes)),
            active_root_content_key(TEXTURE_FDID)
        );
        return;
    }

    let install = osso_asset_resolver::wow_install_path()
        .expect("local WoW install")
        .to_owned();
    let root = std::env::temp_dir().join(format!("model-reader-texture-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("cache")).unwrap();
    let texture = serde_json::json!({
        "product": "wow", "build": "70448", "build_key": OWNER_KEY,
        "fdid": TEXTURE_FDID, "kind": "blp",
        "path": format!("products/wow/{OWNER_KEY}/textures/{TEXTURE_FDID}.blp"),
        "bytes": 1, "sha256": "a".repeat(64), "content_key": "b".repeat(32),
    });
    fs::write(
        root.join("cache/model-asset-index.json"),
        serde_json::json!({ "version": 1, "assets": [texture] }).to_string(),
    )
    .unwrap();
    let stale_texture = AssetIdentity::new("wow", OWNER_KEY)
        .unwrap()
        .asset_path(&root, &format!("textures/{TEXTURE_FDID}.blp"));
    assert!(!stale_texture.exists());

    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "assets::client_receipts::tests::model_texture_decode_and_read_use_active_blp_after_historical_owner_miss",
            "--nocapture",
        ])
        .env("GAME_ENGINE_ASSET_MODE", "local-casc")
        .env("WOW_INSTALL_PATH", install)
        .env("ASSET_RESOLVER_CACHE_DIR", root.join("resolver-cache"))
        .env("M2_TEXTURE_SOURCE_CHILD", &root)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    fs::remove_dir_all(&root).unwrap();
    assert!(output.status.success(), "{stdout}{stderr}");
}
