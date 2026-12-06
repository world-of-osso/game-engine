//! Owned UDP peer for actual authored GO and aura model-kind regression rows.
use super::*;
use shared::{
    components::{AuraView, UnitAuras},
    protocol::{GameObjectCollision, GameObjectInfo},
};

fn spawn_object(app: &mut App, entry: u32, kind: u8, display: u32, offset: f32, collision: bool) {
    app.world_mut().spawn((
        GameObjectInfo {
            entry,
            go_type: kind,
            display_id: display,
            name: format!("Authored fixture {entry}"),
            scale: 1.0,
        },
        GameObjectCollision(collision),
        Position {
            x: FIRST[0] + offset,
            y: FIRST[1],
            z: FIRST[2] + 15.0,
        },
        shared::components::Rotation {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
        Replicate::to_clients(NetworkTarget::All),
    ));
}

fn spawn_controls(app: &mut App) {
    spawn_object(app, 20816, 5, 628, -40.0, false);
    spawn_object(app, 20808, 15, 3015, 80.0, true);
    spawn_object(app, 202588, 5, 2690, 10.0, false);
    spawn_object(app, 190790, 33, 7541, -40.0, false);
}

fn attach_aura(app: &mut App, player: Entity) {
    app.world_mut().entity_mut(player).insert(UnitAuras {
        auras: [(1, 470239), (2, 433)]
            .into_iter()
            .map(|(instance_id, spell_id)| AuraView {
                overrides: vec![],
                instance_id,
                spell_id,
                caster: Some(player.to_bits()),
                stacks: 1,
                charges: 0,
                duration_ms: 0,
                remaining_ms: 0,
                harmful: false,
                dispel_type: 0,
                flags: 0,
            })
            .collect(),
    });
}

pub(super) fn run(
    app: &mut App,
    child: &mut Child,
    lines: ClientLines,
    readers: Vec<thread::JoinHandle<()>>,
) -> Result<(), String> {
    let mut selected = None;
    let mut remote = None;
    let mut stage = 0;
    let mut readers = Some(readers);
    let deadline = Instant::now() + Duration::from_secs(300);
    while Instant::now() < deadline {
        app.update();
        respond_to_login(app, StartupScreen::WmoKind)?;
        respond_to_selection(app, StartupScreen::WmoKind, &mut selected, &mut remote)?;
        let status = child.try_wait().map_err(|error| error.to_string())?;
        if status.is_some() {
            for reader in readers.take().expect("join once") {
                reader.join().map_err(|_| "Godot output reader panicked")?;
            }
        }
        for line in lines.after_selection(selected.is_some()) {
            match (stage, line.trim()) {
                (0, "FIXTURE WMO_LOADING") => {
                    spawn_controls(app);
                    send::<_, TerrainChannel>(
                        app,
                        LoadTerrain {
                            map_name: "azeroth".into(),
                            initial_tile_y: 32,
                            initial_tile_x: 48,
                        },
                    );
                    stage = 1;
                }
                (1, "FIXTURE WMO_GO_DONE") => {
                    attach_aura(app, selected.ok_or("no fixture player")?);
                    stage = 2;
                }
                (2, "FIXTURE WMO_AURA_SHOWN") => {
                    app.world_mut()
                        .entity_mut(selected.ok_or("no fixture player")?)
                        .insert(UnitAuras::default());
                    stage = 3;
                }
                (3, "FIXTURE WMO_DONE") => stage = 4,
                (_, marker) if marker.starts_with("FIXTURE WMO_") => {
                    return Err(format!("unexpected marker at {stage}: {marker}"));
                }
                _ => {}
            }
        }
        if let Some(status) = status {
            if status.success() && stage == 4 {
                println!("PASS: authored model kind GO and aura lifetime");
                return Ok(());
            }
            return Err(format!("WMO fixture exited {status} at stage {stage}"));
        }
        thread::sleep(TICK);
    }
    Err(format!("WMO fixture timed out at stage {stage}"))
}
