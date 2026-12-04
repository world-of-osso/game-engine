//! Two fresh native processes authenticate against the same owned loopback endpoint.
use super::*;

const SEED_TOKEN: &str = "fixture-only-auth-storage-seed";
const REPLACEMENT_TOKEN: &str = "fixture-only-auth-storage-replacement";
const EXPIRED: &str = "Saved session expired. Please log in again.";

#[derive(Clone, Copy)]
enum Phase {
    Seed,
    Stale,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Seed => "seed",
            Self::Stale => "stale",
        }
    }

    fn expected_requests(self) -> usize {
        match self {
            Self::Seed => 1,
            Self::Stale => 2,
        }
    }

    fn pass_marker(self) -> &'static str {
        match self {
            Self::Seed => "PASS AUTH_STALE_TOKEN_SEED",
            Self::Stale => "PASS AUTH_STALE_TOKEN_PROCESS",
        }
    }
}

pub(super) fn run(root: &Path) -> Result<(), String> {
    let (mut app, address) = start_server(StartupScreen::CharSelect);
    let config = FixtureConfig::create(root, StartupScreen::CharSelect);
    println!("FIXTURE ENDPOINT {address}");
    for phase in [Phase::Seed, Phase::Stale] {
        run_phase(&mut app, root, &config, address, phase)?;
    }
    println!("PASS: fresh native processes persist, reuse, reject and replace the same user token");
    Ok(())
}

fn phase_command(
    root: &Path,
    config: &FixtureConfig,
    address: SocketAddr,
    phase: Phase,
) -> Result<Command, String> {
    let godot =
        std::env::var_os("GODOT_BIN").ok_or("GODOT_BIN required for auth-storage fixture")?;
    let mut command = Command::new(godot);
    command
        .current_dir(root)
        .args(["--headless", "--path"])
        .arg(root.join("godot"))
        .args([
            "--script",
            "res://tests/auth_stale_token_process.gd",
            "--",
            "--screen",
            "login",
        ])
        .env("GODOT_TEST_SERVER", address.to_string())
        .env("AUTH_STALE_ACCOUNT", "fixture")
        .env("AUTH_STALE_PHASE", phase.name())
        .env("XDG_CONFIG_HOME", &config.home)
        .env("XDG_DATA_HOME", config.home.join("user-data"))
        .env_remove("GAME_ENGINE_ACCOUNT_TOKEN")
        .env_remove("GAME_ENGINE_ACCOUNT_NAME")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Ok(command)
}

fn launch_phase(
    root: &Path,
    config: &FixtureConfig,
    address: SocketAddr,
    phase: Phase,
) -> Result<(FixtureChild, ClientLines, Vec<thread::JoinHandle<()>>), String> {
    fs::create_dir_all(config.home.join("user-data"))
        .map_err(|error| format!("Create fixture user data: {error}"))?;
    let mut child = FixtureChild::spawn(&mut phase_command(root, config, address, phase)?)
        .map_err(|error| format!("Launch auth-storage {} process: {error}", phase.name()))?;
    let (sender, receiver) = mpsc::channel();
    let readers = vec![
        read_output(
            child.stdout.take().ok_or("Missing Godot stdout")?,
            sender.clone(),
            false,
            false,
        ),
        read_output(
            child.stderr.take().ok_or("Missing Godot stderr")?,
            sender,
            true,
            false,
        ),
    ];
    Ok((child, ClientLines::new(receiver), readers))
}

fn run_phase(
    app: &mut App,
    root: &Path,
    config: &FixtureConfig,
    address: SocketAddr,
    phase: Phase,
) -> Result<(), String> {
    let (mut child, lines, readers) = launch_phase(root, config, address, phase)?;
    let deadline = Instant::now() + TIMEOUT;
    let mut count = 0;
    while Instant::now() < deadline {
        app.update();
        receive_requests(app, phase, &mut count)?;
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            for reader in readers {
                reader.join().map_err(|_| "Godot output reader panicked")?;
            }
            return verify_phase_exit(phase, count, status, &lines);
        }
        thread::sleep(TICK);
    }
    Err(format!(
        "Auth-storage {} timed out with {count} requests",
        phase.name()
    ))
}

fn verify_phase_exit(
    phase: Phase,
    count: usize,
    status: std::process::ExitStatus,
    lines: &ClientLines,
) -> Result<(), String> {
    let passed = lines
        .remaining()
        .iter()
        .any(|line| line.starts_with(phase.pass_marker()));
    if !status.success() || !passed || count != phase.expected_requests() {
        return Err(format!(
            "Auth-storage {} exited {status}: {count} requests, marker={passed}",
            phase.name()
        ));
    }
    Ok(())
}

fn receive_requests(app: &mut App, phase: Phase, count: &mut usize) -> Result<(), String> {
    let requests = std::mem::take(&mut app.world_mut().resource_mut::<Incoming>().logins);
    for (connection, request) in requests {
        let reply = login_response(phase, *count, &request)?;
        app.world_mut().resource_mut::<Incoming>().connection = Some(connection);
        send::<_, AuthChannel>(app, reply);
        *count += 1;
    }
    Ok(())
}

fn login_response(
    phase: Phase,
    index: usize,
    request: &LoginRequest,
) -> Result<LoginResponse, String> {
    let credentials =
        request.username == "fixture" && request.password == "fbtest" && request.token.is_none();
    let saved_token = request.username.is_empty()
        && request.password.is_empty()
        && request.token.as_deref() == Some(SEED_TOKEN);
    let (success, token, error) = match (phase, index) {
        (Phase::Seed, 0) if credentials => (true, SEED_TOKEN, None),
        (Phase::Stale, 0) if saved_token => (false, "", Some(EXPIRED.into())),
        (Phase::Stale, 1) if credentials => (true, REPLACEMENT_TOKEN, None),
        _ => {
            return Err(format!(
                "Wrong auth-storage {} request at index {index}",
                phase.name()
            ));
        }
    };
    Ok(LoginResponse {
        success,
        token: token.into(),
        characters: Vec::new(),
        error,
    })
}
