//! Authored logout decisions driven by replicated combat and real UDP rest/input state.
use super::*;
use shared::{
    components::CombatStatus,
    protocol::{
        AchievementCriterionLine, DeathChannel, DeathSnapshot, DeathStateSnapshot,
        DeathStateUpdate, InstanceChannel, RestChannel, RestSnapshot, RestStateUpdate,
        ScenarioProgress, ScenarioStage, SurvivalChannel, SurvivalPrestigeResult,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Loading,
    World,
    Dead,
    DeathEscape,
    Combat,
    Blocked,
    ClearCombat,
    Rest,
    ClearRest,
    Countdown,
    Cancelled,
    Repeated,
    Relogin,
    Reloading,
    RestFinal,
    PrestigeRelogin,
    PrestigeReloading,
    PrestigeReset,
    Done,
}

struct Progress {
    stage: Stage,
    selected: Option<Entity>,
    remote: Option<Entity>,
    saw_cancel_input: bool,
    saw_token_login: bool,
    saved_token: Option<Vec<u8>>,
    token_path: Option<PathBuf>,
}

pub(super) fn run(
    app: &mut App,
    child: &mut Child,
    lines: ClientLines,
    readers: Vec<thread::JoinHandle<()>>,
    root: &Path,
    address: SocketAddr,
) -> Result<(), String> {
    let mut progress = Progress {
        stage: Stage::Loading,
        selected: None,
        remote: None,
        saw_cancel_input: false,
        saw_token_login: false,
        saved_token: None,
        token_path: None,
    };
    let user_data_home = std::env::var_os("GODOT_TEST_USER_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("user-data"));
    let mut readers = Some(readers);
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        app.update();
        check_login_requests(app, &mut progress)?;
        respond_to_selection(
            app,
            StartupScreen::Logout,
            &mut progress.selected,
            &mut progress.remote,
        )?;
        let status = child.try_wait().map_err(|error| error.to_string())?;
        if status.is_some() {
            for reader in readers.take().expect("join output once") {
                reader.join().map_err(|_| "Godot output reader panicked")?;
            }
        }
        for line in lines.after_selection(progress.selected.is_some()) {
            let line = line.trim();
            if let Some(path) = line.strip_prefix("FIXTURE LOGOUT_TOKEN_PATH ") {
                if progress.stage != Stage::Loading || progress.token_path.is_some() {
                    return Err("Out-of-order logout token path".into());
                }
                progress.token_path = Some(checked_token_path(path, &user_data_home, address)?);
            } else {
                advance_marker(app, &mut progress, line)?;
            }
        }
        check_inputs(app, &mut progress)?;
        if let Some(status) = status {
            if !status.success()
                || progress.stage != Stage::Done
                || !progress.saw_cancel_input
                || !progress.saw_token_login
            {
                return Err(format!(
                    "Godot exited {status} at {:?}; cancellation input={} token relogin={}",
                    progress.stage, progress.saw_cancel_input, progress.saw_token_login
                ));
            }
            let token_path = progress
                .token_path
                .as_deref()
                .ok_or("No saved token path")?;
            verify_token(token_path, progress.saved_token.as_deref())?;
            fs::remove_file(token_path)
                .map_err(|error| format!("Remove fixture-only saved token: {error}"))?;
            println!(
                "PASS: replicated combat/rest, cancelled and retained 20s countdown, token re-entry and prestige reset with detached character select over UDP"
            );
            return Ok(());
        }
        thread::sleep(TICK);
    }
    Err(format!(
        "Timed out waiting for native logout at {:?}",
        progress.stage
    ))
}

fn checked_token_path(
    path: &str,
    user_data_home: &Path,
    address: SocketAddr,
) -> Result<PathBuf, String> {
    let path = Path::new(path)
        .canonicalize()
        .map_err(|error| format!("No fixture token at {path}: {error}"))?;
    let home = user_data_home
        .canonicalize()
        .map_err(|error| format!("Read fixture user data home: {error}"))?;
    let expected = format!("auth_token.{}", address.to_string().replace(':', "_"));
    if !path.starts_with(home) || path.file_name() != Some(std::ffi::OsStr::new(&expected)) {
        return Err(format!(
            "Fixture token outside owned user data: {}",
            path.display()
        ));
    }
    Ok(path)
}

fn check_login_requests(app: &mut App, progress: &mut Progress) -> Result<(), String> {
    let requests = std::mem::take(&mut app.world_mut().resource_mut::<Incoming>().logins);
    for (connection, request) in requests {
        let credentials = request.username == "fixture"
            && request.password == "fixture"
            && request.token.is_none();
        let token = request.username.is_empty()
            && request.password.is_empty()
            && request.token.as_deref() == Some("fixture-only-token");
        if progress.stage == Stage::Loading && credentials {
            // Initial startup still uses the original fixture credentials.
        } else if matches!(
            progress.stage,
            Stage::Repeated | Stage::RestFinal | Stage::PrestigeReset
        ) && token
        {
            // This fixture broadcasts replicas to All; remove the logged-out character
            // before authenticating the replacement transport, as the real server does.
            despawn_characters(app, progress);
            progress.saw_token_login = true;
        } else {
            return Err(format!(
                "Unexpected authentication in {:?}: token={}, credentials={}",
                progress.stage, token, credentials
            ));
        }
        let mut incoming = app.world_mut().resource_mut::<Incoming>();
        incoming.logins.push((connection, request));
        respond_to_login(app, StartupScreen::Logout)?;
    }
    Ok(())
}

fn despawn_characters(app: &mut App, progress: &mut Progress) {
    for entity in [progress.selected.take(), progress.remote.take()]
        .into_iter()
        .flatten()
    {
        app.world_mut().despawn(entity);
    }
}

fn send_rest(app: &mut App, snapshot: Option<RestSnapshot>) {
    send::<_, RestChannel>(
        app,
        RestStateUpdate {
            snapshot,
            message: None,
            error: None,
        },
    );
}

fn send_death_state(app: &mut App, state: DeathStateSnapshot) {
    send::<_, DeathChannel>(
        app,
        DeathStateUpdate {
            snapshot: Some(DeathSnapshot {
                state,
                corpse: None,
                graveyard: None,
                can_resurrect_at_corpse: false,
                spirit_healer_available: false,
            }),
            message: None,
            error: None,
        },
    );
}

fn send_story_progress(app: &mut App, copy: u32, current: u64) {
    send::<_, InstanceChannel>(
        app,
        ScenarioProgress {
            map_id: 0,
            instance_id: copy,
            difficulty_id: 0,
            scenario: Some(ScenarioStage {
                scenario_id: 900001,
                name: "After the Harvest".into(),
                kind: 0,
                flags: 0,
                step_id: 101,
                stage: 1,
                num_stages: 2,
                title: "Static on the Line: Take Back Goldshire".into(),
                description: String::new(),
                completed: false,
                criteria: vec![AchievementCriterionLine {
                    tree_id: 101,
                    order_index: 0,
                    criteria_id: 101,
                    description: "Zombies killed in Goldshire".into(),
                    flags: 0,
                    current,
                    required: 30,
                    completed: false,
                    progress_supported: true,
                }],
                bonus_objectives: Vec::new(),
            }),
        },
    );
}

fn verify_token(path: &Path, expected: Option<&[u8]>) -> Result<(), String> {
    let actual = fs::read(path)
        .map_err(|error| format!("Read fixture-only saved token {}: {error}", path.display()))?;
    if expected != Some(actual.as_slice()) || actual != b"fixture-only-token" {
        return Err("Saved token changed across logout".into());
    }
    Ok(())
}

fn advance_marker(app: &mut App, progress: &mut Progress, line: &str) -> Result<(), String> {
    if line.starts_with("GODOT_STDERR: ERROR:") || line.starts_with("GODOT_STDERR: SCRIPT ERROR:") {
        return Err(format!("Godot logout runtime error: {line}"));
    }
    match (progress.stage, line) {
        (Stage::Loading, "FIXTURE LOGOUT_LOADING") => {
            send::<_, TerrainChannel>(
                app,
                LoadTerrain {
                    map_name: "azeroth".into(),
                    initial_tile_y: 32,
                    initial_tile_x: 48,
                },
            );
            send_story_progress(app, 4001, 13);
            progress.stage = Stage::World;
        }
        (Stage::World, "FIXTURE LOGOUT_DEATH_READY") => {
            send_death_state(app, DeathStateSnapshot::Dead);
            progress.stage = Stage::Dead;
        }
        (Stage::Dead, "FIXTURE LOGOUT_DEATH_ESCAPE") => {
            send_death_state(app, DeathStateSnapshot::Alive);
            progress.stage = Stage::DeathEscape;
        }
        (Stage::DeathEscape, "FIXTURE LOGOUT_COMBAT_TRUE") => {
            let player = progress
                .selected
                .ok_or("Combat update before player selection")?;
            app.world_mut()
                .entity_mut(player)
                .insert(CombatStatus(true));
            progress.stage = Stage::Combat;
        }
        (Stage::Combat, "FIXTURE LOGOUT_COMBAT_BLOCKED") => progress.stage = Stage::Blocked,
        (Stage::Blocked, "FIXTURE LOGOUT_COMBAT_FALSE") => {
            app.world_mut()
                .entity_mut(progress.selected.ok_or("Player missing")?)
                .insert(CombatStatus(false));
            progress.stage = Stage::ClearCombat;
        }
        (Stage::ClearCombat, "FIXTURE LOGOUT_REST_TRUE") => {
            send_rest(
                app,
                Some(RestSnapshot {
                    in_rest_area: true,
                    rest_area_kind: None,
                    rested_xp: 42,
                    rested_xp_max: 100,
                }),
            );
            progress.stage = Stage::Rest;
        }
        (Stage::Rest, "FIXTURE LOGOUT_REST_NONE") => {
            send_rest(app, None);
            progress.stage = Stage::ClearRest;
        }
        (Stage::ClearRest, "FIXTURE LOGOUT_COUNTDOWN") => {
            let token_path = progress
                .token_path
                .as_deref()
                .ok_or("No saved token path")?;
            let saved = fs::read(token_path).map_err(|error| {
                format!(
                    "Read fixture-only saved token {}: {error}",
                    token_path.display()
                )
            })?;
            if saved != b"fixture-only-token" {
                return Err("Unexpected fixture-only saved token".into());
            }
            progress.saved_token = Some(saved);
            progress.stage = Stage::Countdown;
        }
        (Stage::Countdown, "FIXTURE LOGOUT_CANCELLED") if progress.saw_cancel_input => {
            progress.stage = Stage::Cancelled
        }
        (Stage::Cancelled, "FIXTURE LOGOUT_REPEATED") => {
            ensure_release_reported(app, progress.stage)?;
            progress.stage = Stage::Repeated;
        }
        (Stage::Repeated, "FIXTURE LOGOUT_EXPIRED") => {
            let token_path = progress
                .token_path
                .as_deref()
                .ok_or("No saved token path")?;
            verify_token(token_path, progress.saved_token.as_deref())?;
            if !progress.saw_token_login {
                return Err("Character select was not authenticated with the saved token".into());
            }
            progress.stage = Stage::Relogin;
        }
        (Stage::Relogin, "FIXTURE LOGOUT_RELOADING") if progress.saw_token_login => {
            send::<_, TerrainChannel>(
                app,
                LoadTerrain {
                    map_name: "azeroth".into(),
                    initial_tile_y: 32,
                    initial_tile_x: 48,
                },
            );
            send_story_progress(app, 4002, 0);
            progress.stage = Stage::Reloading;
        }
        (Stage::Reloading, "FIXTURE LOGOUT_REST_TRUE_FINAL") => {
            send_rest(
                app,
                Some(RestSnapshot {
                    in_rest_area: true,
                    rest_area_kind: None,
                    rested_xp: 42,
                    rested_xp_max: 100,
                }),
            );
            progress.stage = Stage::RestFinal;
        }
        (Stage::RestFinal, "FIXTURE LOGOUT_REST_DONE") => {
            progress.saw_token_login = false;
            progress.stage = Stage::PrestigeRelogin;
        }
        (Stage::PrestigeRelogin, "FIXTURE LOGOUT_PRESTIGE_RELOADING") => {
            send::<_, TerrainChannel>(
                app,
                LoadTerrain {
                    map_name: "azeroth".into(),
                    initial_tile_y: 32,
                    initial_tile_x: 48,
                },
            );
            progress.stage = Stage::PrestigeReloading;
        }
        (Stage::PrestigeReloading, "FIXTURE LOGOUT_PRESTIGE_READY") => {
            send::<_, SurvivalChannel>(
                app,
                SurvivalPrestigeResult {
                    ok: true,
                    error: String::new(),
                },
            );
            progress.stage = Stage::PrestigeReset;
        }
        (Stage::PrestigeReset, "FIXTURE LOGOUT_DONE") if progress.saw_token_login => {
            progress.stage = Stage::Done;
        }
        (_, line) if line.starts_with("FIXTURE LOGOUT_") => {
            return Err(format!(
                "Out-of-order logout marker {:?}: {line}",
                progress.stage
            ));
        }
        _ => {}
    }
    Ok(())
}

fn check_inputs(app: &mut App, progress: &mut Progress) -> Result<(), String> {
    // Held-W packets can decode after the client's later CANCELLED marker; they stay valid
    // until the release's stop arrives, and nothing may follow that stop.
    let releasing =
        progress.stage == Stage::Cancelled && app.world().resource::<Incoming>().unreported_release;
    let stops = app.world().resource::<Incoming>().stops;
    let inputs = take_inputs(app);
    if progress.stage == Stage::Countdown {
        progress.saw_cancel_input |= assert_forward_input(inputs)?;
    } else if releasing {
        assert_forward_input(inputs)?;
        let incoming = app.world().resource::<Incoming>();
        if incoming.stops > stops && incoming.unreported_release {
            return Err("Cancelled: movement PlayerInput followed the W release stop".into());
        }
    } else if !inputs.is_empty() {
        return Err(format!(
            "Unexpected decoded PlayerInput during {:?}: {inputs:?}",
            progress.stage
        ));
    }
    Ok(())
}
