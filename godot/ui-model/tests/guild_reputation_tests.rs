use super::*;
use game_engine_ui_model::game_tooltip::GameTooltip;
use game_engine_ui_model::guild_reputation::{BAR, GuildReputationView};
use shared::protocol_snapshots::{ReputationEntrySnapshot, ReputationSnapshot};
use ui_toolkit::tooltip::tooltip_owner;

const LABEL: &str = "CommunitiesGuildFactionStanding";

fn owner(faction_id: u32, value: i32) -> ReputationSnapshot {
    ReputationSnapshot {
        entries: vec![ReputationEntrySnapshot {
            faction_id,
            faction_name: if faction_id == 1168 {
                "Guild"
            } else {
                "Stormwind"
            }
            .into(),
            standing: String::new(),
            value,
        }],
        watched: None,
    }
}

fn guild_session() -> GuildRanksSession {
    let mut session = GuildRanksSession::default();
    session.open();
    session.apply(state(0));
    session.profile = Some(GuildSnapshot {
        guild_id: 7,
        guild_name: "Guild Testers".into(),
        tabard: None,
        created_at: None,
        motd: String::new(),
        info_text: String::new(),
        members: vec![],
    });
    session.click("guild:benefits_open", &Default::default());
    session
}

fn tooltip_progress(registry: &FrameRegistry) -> String {
    let id = registry
        .get_by_name(BAR)
        .expect("rendered guild reputation bar");
    let (_, binding) = tooltip_owner(registry, id).expect("hover presents guild reputation");
    let tooltip = GameTooltip::from_binding(binding, true, [0.0, 0.0, 184.0, 20.0]).unwrap();
    assert_eq!(tooltip.content.title, "Guild Reputation");
    assert!(
        tooltip.content.lines[0]
            .left_text
            .starts_with("Guild reputation is your personal")
    );
    tooltip.content.lines.last().unwrap().left_text.clone()
}

#[test]
fn guild_reputation_forever_displays_only_owner_standing_and_refreshes_on_gain() {
    let _lock = SKIN.lock().unwrap_or_else(|p| p.into_inner());
    set_thread_skin(ActiveSkin::Forever);
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    game_engine_ui_model::paths::set_data_root(data.clone()).unwrap();
    ui_toolkit::widgets::font_string::set_font_directory(data.join("fonts")).unwrap();
    let mut session = guild_session();
    session.guild_reputation = GuildReputationView::from_owner(Some(&owner(72, 21_000)), false);
    let mut shared = SharedContext::new();
    let mut screen = Screen::new(guild_screen);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    shared.insert(session.clone());
    screen.sync(&shared, &mut registry);
    assert!(
        registry.get_by_name(BAR).is_none(),
        "another faction is not guild standing"
    );

    for (rep, hovered, expected_label, expected_progress, fill_width) in [
        (166, false, "Neutral", "Current: 166/3,000 (6%)", 10.96),
        (333, true, "333 / 3,000", "Current: 333/3,000 (12%)", 20.98),
        (3_000, false, "Friendly", "Current: 0/6,000 (0%)", 1.0),
        (42_000, true, "1 / 1", "Current: 1/1 (100%)", 181.0),
    ] {
        session.guild_reputation =
            GuildReputationView::from_owner(Some(&owner(1168, rep)), hovered);
        shared.insert(session.clone());
        screen.sync(&shared, &mut registry);
        assert_eq!(text(&registry, LABEL), expected_label);
        assert_eq!(tooltip_progress(&registry), expected_progress);
        let fill = registry.get_by_name("CommunitiesGuildFactionFill").unwrap();
        assert!((registry.get(fill).unwrap().width.value() - fill_width).abs() < 0.01);
    }
    assert!(
        registry
            .get_by_name("CommunitiesGuildFactionShadow")
            .is_none()
    );

    session.click("guild:info_open", &Default::default());
    assert!(mounted(&session).get_by_name(BAR).is_none());
    session.click("guild:benefits_open", &Default::default());
    assert_eq!(text(&mounted(&session), LABEL), "1 / 1");
    session.profile = None;
    assert!(
        mounted(&session).get_by_name(BAR).is_none(),
        "leaving the guild hides a retained owner snapshot"
    );
    let mut next_character = guild_session();
    next_character.guild_reputation = GuildReputationView::from_owner(None, false);
    assert!(
        mounted(&next_character).get_by_name(BAR).is_none(),
        "previous owner standing is not reused"
    );
}
