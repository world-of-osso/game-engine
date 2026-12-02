//! Physical-input routing fixture: visible combat plate, a different current target,
//! and a mesh-only miss. Observe the actual selection and interaction requests on UDP.
use super::*;
use shared::{
    components::{CombatStatus, UnitTarget},
    protocol::{AttackStart, AttackStop, AttackSwing, CombatChannel, InteractNpc, NpcFlags},
};

#[derive(Resource, Default)]
struct RightClickRequests {
    attacks: Vec<AttackSwing>,
    stops: usize,
    interactions: Vec<InteractNpc>,
}

const CLICK_DISPLAY_ID: u32 = 2079;
const UNIT_FLAG_NOT_SELECTABLE: u32 = 0x02000000;

fn stage_authored_inputs(project: &FixtureProject) -> Result<(), String> {
    let checkout = fixture_support::checkout_root_from_executable("native_npc_visual_fixture")?;
    let source = checkout.join("data");
    let data = project.root.join("data");
    let active = data.join("db2/active");
    let active_path = fs::canonicalize(&active).map_err(|error| error.to_string())?;
    let private_root = fs::canonicalize(&project.root).map_err(|error| error.to_string())?;
    if !active_path.starts_with(&private_root) {
        return Err("Click-fixture DB2 staging requires a private active directory".into());
    }
    for name in STAGED_RETAIL_CSVS {
        fs::copy(source.join("db2/active").join(name), active.join(name))
            .map_err(|error| format!("Stage authored click-fixture CSV {name}: {error}"))?;
    }
    for name in [
        "customization-v6.sqlite",
        "char_texture-v2.sqlite",
        "creature_display.sqlite",
        "npc_appearance.sqlite",
    ] {
        fixture_data::backup_database(
            &source.join("cache").join(name),
            &data.join("cache").join(name),
        )?;
    }
    stage_asset_receipts(&source.join("cache"), &data.join("cache"))
}

fn stage_asset_receipts(source: &Path, target: &Path) -> Result<(), String> {
    for entry in
        fs::read_dir(source).map_err(|error| format!("List authored asset receipts: {error}"))?
    {
        let entry = entry.map_err(|error| format!("Read authored asset receipt entry: {error}"))?;
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if text.starts_with("model-asset-index") && text.ends_with(".json") {
            fs::copy(entry.path(), target.join(name))
                .map_err(|error| format!("Stage authored asset receipt: {error}"))?;
        }
    }
    Ok(())
}

pub(super) fn seed_layout(project: &FixtureProject, address: SocketAddr) -> Result<(), String> {
    stage_authored_inputs(project)?;
    let skin = std::env::var("GODOT_NAMEPLATE_CLICK_SKIN")
        .map_err(|error| format!("Required click-fixture skin: {error}"))?;
    if skin != "Forever" {
        return Err(format!("Forever is the only tested skin, got {skin}"));
    }
    let base = project.root.join("config/world-of-osso/ui_layout.ron");
    let path = game_engine_core::ui_layout_account::account_layout_path(
        &base,
        &address.to_string(),
        "fixture",
    )?;
    let selected = game_engine_core::ui_layout_data::set_active_layout(&path, 17, &skin)?;
    if selected.name != skin {
        return Err(format!(
            "Fixture selected {}, expected {skin}",
            selected.name
        ));
    }
    println!("FIXTURE NAMEPLATE_CLICK_SKIN {skin} {}", path.display());
    Ok(())
}

pub(super) fn prepare(app: &mut App, player: Entity, npc: Entity) {
    app.init_resource::<RightClickRequests>();
    app.world_mut()
        .entity_mut(player)
        .insert(UnitFactionTemplate(1));
    app.world_mut()
        .entity_mut(npc)
        // Use an authored display in the coverage catalog with the Survival zombie faction.
        .insert((
            CombatStatus(true),
            UnitTarget(Some(player.to_bits())),
            UnitFactionTemplate(21),
            ModelDisplay {
                display_id: CLICK_DISPLAY_ID,
            },
        ));
}

pub(super) fn apply_control(
    app: &mut App,
    line: &str,
    player: Entity,
    npc: Entity,
) -> Result<bool, String> {
    if let Some(json) = line.strip_prefix("FIXTURE NAMEPLATE_CLICK_OVERLAP ") {
        let position: [f32; 3] = serde_json::from_str(json)
            .map_err(|error| format!("Read far plate fixture position: {error}"))?;
        spawn_far_plate(app, player, position);
        return Ok(true);
    }
    let (combat, flags, faction, npc_flags) = match line {
        "FIXTURE NAMEPLATE_CLICK_HIDE" => (false, 0, 21, 0),
        "FIXTURE NAMEPLATE_CLICK_NOT_SELECTABLE" => (true, UNIT_FLAG_NOT_SELECTABLE, 21, 0),
        "FIXTURE NAMEPLATE_CLICK_SHOW" => (true, 0, 21, 0),
        "FIXTURE NAMEPLATE_CLICK_FRIENDLY" => (false, 0, 35, NpcFlags::GOSSIP),
        _ => return Ok(false),
    };
    app.world_mut().entity_mut(npc).insert((
        CombatStatus(combat),
        UnitFlags(flags),
        UnitFactionTemplate(faction),
        NpcFlags(npc_flags),
        UnitTarget(combat.then_some(player.to_bits())),
    ));
    Ok(true)
}

fn spawn_far_plate(app: &mut App, player: Entity, [x, y, z]: [f32; 3]) {
    let far = spawn_named_npc(app, CLICK_DISPLAY_ID, "Fixture Far Plate");
    app.world_mut().entity_mut(far).insert((
        Position { x, y, z },
        UnitFactionTemplate(14),
        UnitFlags(0),
        Health {
            current: 10.0,
            max: 10.0,
        },
        CombatStatus(true),
        UnitTarget(Some(player.to_bits())),
    ));
}

pub(super) fn echo_targets(app: &mut App, player: Entity) -> Result<(), String> {
    let selected = app.world().resource::<Incoming>().selected_link;
    let targets = std::mem::take(&mut app.world_mut().resource_mut::<Incoming>().targets);
    for (link, request) in targets {
        if Some(link) != selected {
            return Err("Target request came from a different fixture connection".into());
        }
        println!(
            "FIXTURE NAMEPLATE_TARGET_RECEIVED {:?}",
            request.target_entity
        );
        app.world_mut()
            .entity_mut(player)
            .insert(UnitTarget(request.target_entity));
    }
    Ok(())
}

fn drain_requests<M: network::Message>(app: &mut App, link: Entity) -> Result<Vec<M>, String> {
    let mut receiver = app
        .world_mut()
        .get_mut::<MessageReceiver<M>>(link)
        .ok_or_else(|| {
            format!(
                "Missing fixture receiver for {}",
                std::any::type_name::<M>()
            )
        })?;
    Ok(receiver.receive().collect())
}

pub(super) fn record_right_clicks(app: &mut App, player: Entity) -> Result<(), String> {
    let link = app
        .world()
        .resource::<Incoming>()
        .selected_link
        .ok_or("Missing client link")?;
    // The fixture closes its client before exiting. Keep the messages already received.
    if app.world().get_entity(link).is_err() {
        return Ok(());
    }
    let attacks = drain_requests::<AttackSwing>(app, link)?;
    let stops = drain_requests::<AttackStop>(app, link)?.len();
    let interactions = drain_requests::<InteractNpc>(app, link)?;
    for attack in &attacks {
        println!("FIXTURE RIGHT_CLICK_ATTACK_RECEIVED {}", attack.target);
        send::<_, CombatChannel>(
            app,
            link,
            AttackStart {
                attacker: player.to_bits(),
                victim: attack.target,
            },
        )?;
    }
    let mut requests = app.world_mut().resource_mut::<RightClickRequests>();
    requests.attacks.extend(attacks);
    requests.stops += stops;
    requests.interactions.extend(interactions);
    Ok(())
}

pub(super) fn verify_right_clicks(app: &App, npc: Entity) -> Result<(), String> {
    let requests = app.world().resource::<RightClickRequests>();
    let target = npc.to_bits();
    if requests.attacks != [AttackSwing { target }]
        || requests.stops != 1
        || requests.interactions != [InteractNpc { npc: target }]
    {
        return Err(format!(
            "Unexpected pointer requests: attacks={:?}, stops={}, interacts={:?}",
            requests.attacks, requests.stops, requests.interactions
        ));
    }
    println!(
        "PASS: hostile nameplate receives one AttackSwing across two right-clicks, then friendly model receives one InteractNpc"
    );
    Ok(())
}
