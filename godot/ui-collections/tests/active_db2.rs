//! Separate processes isolate the host's once-only data-root and scene-flags state.
#[path = "../../core/tests/support/routed_db2_fixture.rs"]
mod routed_db2_fixture;

use game_engine_ui_collections::trading_post::load_scene_autodress;
use std::{fs, os::unix::fs::symlink, path::Path, process::Command};

const ROOT_ENV: &str = "TRADING_POST_ROUTED_TEST_ROOT";
const CONTROL_ENV: &str = "TRADING_POST_ROUTED_TEST_CONTROL";

#[test]
fn trading_post_checks_active_scene_route_before_caching_flags() {
    if let Some(root) = std::env::var_os(ROOT_ENV) {
        game_engine_ui_model::paths::set_data_root(root.into()).unwrap();
        match std::env::var(CONTROL_ENV).unwrap().as_str() {
            "routed" => {
                assert!(!load_scene_autodress(430).unwrap());
                assert!(load_scene_autodress(418).unwrap());
                assert!(
                    load_scene_autodress(999)
                        .unwrap_err()
                        .contains("999 unavailable")
                );
            }
            "missing" => {
                let error = load_scene_autodress(418).unwrap_err();
                assert!(
                    error.contains("no tables route for UiModelScene.csv"),
                    "{error}"
                );
            }
            "tampered" => {
                let error = load_scene_autodress(418).unwrap_err();
                assert!(
                    error.contains("UiModelScene.csv") && error.contains("SHA-256"),
                    "{error}"
                );
            }
            control => panic!("unknown control {control}"),
        }
        return;
    }

    let root =
        std::env::temp_dir().join(format!("osso-trading-post-routes-{}", std::process::id()));
    let snapshot = root.join("db2/installed-next");
    fs::create_dir_all(&snapshot).unwrap();
    let forever = root.join("db2/1.60.1.70938");
    fs::create_dir_all(&forever).unwrap();
    for directory in [&snapshot, &forever] {
        write_atlases(directory);
    }
    let scenes = snapshot.join("UiModelScene.csv");
    fs::write(&scenes, "ID,Flags\n430,0\n418,4\n").unwrap();
    symlink("installed-next", root.join("db2/active")).unwrap();
    routed_db2_fixture::write_routes(&root, &snapshot, "wow", "12.1.5.70448");
    routed_db2_fixture::write_routes(&root, &forever, "wowf", "1.60.1.70938");
    run_control(&root, "routed");

    let index = snapshot.join("receipt-routes.json");
    let routes = fs::read(&index).unwrap();
    let mut omitted: serde_json::Value = serde_json::from_slice(&routes).unwrap();
    omitted["tables"]
        .as_object_mut()
        .unwrap()
        .remove("UiModelScene.csv")
        .unwrap();
    fs::write(&index, omitted.to_string()).unwrap();
    run_control(&root, "missing");

    fs::write(index, routes).unwrap();
    fs::write(scenes, "ID,Flags\n430,0\n418,0\n").unwrap();
    run_control(&root, "tampered");
    fs::remove_dir_all(root).unwrap();
}

fn write_atlases(dir: &Path) {
    for (table, header) in [
        (
            "UiTextureAtlas",
            "ID,FileDataID,AtlasWidth,AtlasHeight,UiCanvasID",
        ),
        ("UiTextureAtlasElement", "ID,Name"),
        (
            "UiTextureAtlasMember",
            "UiTextureAtlasElementID,UiTextureAtlasID,ID,Width,Height,CommittedLeft,CommittedRight,CommittedTop,CommittedBottom,OverrideWidth,OverrideHeight",
        ),
    ] {
        fs::write(dir.join(format!("{table}.csv")), format!("{header}\n")).unwrap();
    }
}

fn run_control(root: &Path, control: &str) {
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "trading_post_checks_active_scene_route_before_caching_flags",
        ])
        .env(ROOT_ENV, root)
        .env(CONTROL_ENV, control)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{control}: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
