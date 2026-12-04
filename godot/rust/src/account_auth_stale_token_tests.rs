use super::*;
use bevy::{
    app::{PluginGroup, ScheduleRunnerPlugin},
    prelude::{App, Entity, MinimalPlugins, Query, ResMut, Resource},
    state::app::StatesPlugin,
};
use lightyear::prelude::{
    LocalAddr, MessageReceiver, MessageSender,
    server::{NetcodeConfig, NetcodeServer, ServerPlugins, ServerUdpIo, Start},
};
use shared::protocol::{AuthChannel, LoginRequest, LoginResponse};
use std::{
    net::UdpSocket,
    thread,
    time::{Duration, Instant},
};

const STALE_TOKEN: &str = "token-from-recreated-db";
const STALE_TOKEN_ERROR: &str = "Saved session expired. Please log in again.";

#[derive(Resource, Default)]
struct ReceivedLoginRequests(Vec<LoginRequest>);

fn reject_unknown_tokens(
    mut receivers: Query<(Entity, &mut MessageReceiver<LoginRequest>)>,
    mut senders: Query<&mut MessageSender<LoginResponse>>,
    mut received: ResMut<ReceivedLoginRequests>,
) {
    for (entity, mut receiver) in &mut receivers {
        for request in receiver.receive() {
            received.0.push(request.clone());
            let Ok(mut sender) = senders.get_mut(entity) else {
                continue;
            };
            sender.send::<AuthChannel>(LoginResponse {
                success: false,
                token: String::new(),
                characters: Vec::new(),
                error: Some(STALE_TOKEN_ERROR.to_owned()),
            });
        }
    }
}

fn start_auth_server() -> (App, std::net::SocketAddr) {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("reserve loopback UDP port");
    let address = socket.local_addr().expect("read loopback UDP address");
    drop(socket);

    let mut server = App::new();
    server.add_plugins((
        MinimalPlugins.build().disable::<ScheduleRunnerPlugin>(),
        StatesPlugin,
        ServerPlugins {
            tick_duration: Duration::from_millis(50),
        },
        shared::ProtocolPlugin,
    ));
    server.init_resource::<ReceivedLoginRequests>();
    server.add_systems(bevy::app::Update, reject_unknown_tokens);
    server.finish();
    server.cleanup();
    let listener = server
        .world_mut()
        .spawn((
            LocalAddr(address),
            ServerUdpIo::default(),
            NetcodeServer::new(NetcodeConfig::default()),
        ))
        .id();
    server.world_mut().trigger(Start { entity: listener });
    (server, address)
}

#[test]
fn launcher_handoff_stale_token_reject_over_udp_clears_saved_token_and_returns_to_login() {
    let root = std::env::temp_dir().join(format!(
        "auth-stale-token-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock")
            .as_nanos()
    ));
    let data_root = root.join("data");
    let token_root = root.join("user");
    fs::create_dir_all(&data_root).unwrap();
    fs::create_dir_all(&token_root).unwrap();
    let (mut server, address) = start_auth_server();
    let hostname = address.to_string();
    let path = token_path(&token_root, Some(&hostname));
    let ignored_bundle_path = token_path(&data_root, Some(&hostname));
    fs::write(&path, STALE_TOKEN).unwrap();
    fs::write(&ignored_bundle_path, "unrelated-bundle-token").unwrap();

    let mut account = Account::new_with_token_root(data_root, token_root);
    account.hostname = hostname.clone();
    assert_eq!(account.read_token().unwrap().as_deref(), Some(STALE_TOKEN));
    fs::remove_file(&path).unwrap();
    assert_eq!(account.read_token().unwrap(), None);
    fs::write(&path, STALE_TOKEN).unwrap();
    assert_eq!(
        account
            .connect_launcher(&hostname, STALE_TOKEN, Some("launcher-user"))
            .unwrap()
            .as_deref(),
        Some("launcher-user")
    );

    let started = Instant::now();
    let deadline = started + Duration::from_secs(3);
    let mut events = Vec::new();
    while !account.reply_received {
        server.update();
        events.extend(account.poll().expect("poll login response"));
        assert!(
            Instant::now() < deadline,
            "stale-token rejection did not arrive over UDP"
        );
        thread::sleep(Duration::from_millis(2));
    }

    let request = server
        .world()
        .resource::<ReceivedLoginRequests>()
        .0
        .first()
        .expect("test server received launcher login request");
    assert_eq!(request.token.as_deref(), Some(STALE_TOKEN));
    assert_eq!(account.session.screen, SessionScreen::Login);
    assert_eq!(account.session.feedback.as_deref(), Some(STALE_TOKEN_ERROR));
    assert!(
        account.session.token.is_none(),
        "rejected token retained in memory"
    );
    assert!(!path.exists(), "rejected saved token retained on disk");
    assert_eq!(
        fs::read_to_string(ignored_bundle_path).unwrap(),
        "unrelated-bundle-token"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AccountEvent::Screen(SessionScreen::Login)))
    );

    account.stop().expect("stop account transport");
    fs::remove_dir_all(root).unwrap();
}
