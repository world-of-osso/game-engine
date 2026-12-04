use game_engine_ui_model::player_spells_data::PlayerSpellsTab;
use game_engine_ui_model::talents::{LoadoutDialog, TalentEditor};
use game_engine_ui_player_spells::spellbook_frame_component::spellbook_frame_screen;
use game_engine_ui_player_spells::spellbook_preview::{load_preview_state, stage_talent_preview};
use shared::protocol::{TraitLoadoutInfo, TraitLoadoutOperation, TraitLoadoutsSnapshot};
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    frame::WidgetData,
    registry::FrameRegistry,
    screen::{Screen, SharedContext},
};
fn state() -> game_engine_ui_player_spells::spellbook_frame_component::SpellbookFrameState {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    game_engine_ui_model::paths::set_data_root(data.clone()).unwrap();
    let mut state =
        load_preview_state(&data, &data.join("cache"), PlayerSpellsTab::Talents).unwrap();
    let spec_id = state
        .talents
        .as_ref()
        .unwrap()
        .editor
        .snapshot
        .as_ref()
        .unwrap()
        .spec_id;
    state
        .talents
        .as_mut()
        .unwrap()
        .editor
        .receive_loadouts(list(spec_id, 1));
    state
}
fn list(spec_id: u32, selected_id: u32) -> TraitLoadoutsSnapshot {
    TraitLoadoutsSnapshot {
        spec_id,
        selected_id,
        starter_available: false,
        configs: vec![
            TraitLoadoutInfo {
                id: 1,
                name: "Raid".into(),
            },
            TraitLoadoutInfo {
                id: 2,
                name: "Dungeons".into(),
            },
            TraitLoadoutInfo {
                id: 3,
                name: "Solo".into(),
            },
        ],
    }
}
#[test]
fn talent_loadouts_starter_selection_waits_for_authority_and_is_not_a_named_config() {
    let state = state();
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    editor.loadouts.as_mut().unwrap().starter_available = true;
    editor
        .action(view, 80, &format!("talent:loadout_select:{}", u32::MAX))
        .unwrap();
    assert_eq!(
        editor.take_loadout_request().unwrap().operation,
        TraitLoadoutOperation::Activate { id: u32::MAX }
    );
    assert_eq!(editor.loadout_caption(), "Raid");
    let spec = view.editor.snapshot.as_ref().unwrap().spec_id;
    let mut snapshot = list(spec, u32::MAX);
    snapshot.starter_available = true;
    editor.receive_loadouts(snapshot);
    assert_eq!(editor.loadout_caption(), "Starter Build");
    assert_eq!(editor.loadouts.as_ref().unwrap().configs.len(), 3);
}

#[test]
fn talent_loadouts_create_copies_pending_allocation_and_waits_for_server_selection() {
    let mut state = state();
    stage_talent_preview(&mut state).unwrap();
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    let spec_id = view.editor.snapshot.as_ref().unwrap().spec_id;
    let entries = editor.apply().unwrap().entries;
    editor.action(view, 80, "talent:loadout_new").unwrap();
    editor.loadout_name = "My Build".into();
    editor.action(view, 80, "talent:loadout_save").unwrap();
    let request = editor.take_loadout_request().unwrap();
    assert_eq!(request.spec_id, spec_id);
    assert_eq!(
        request.operation,
        TraitLoadoutOperation::Create {
            name: "My Build".into(),
            entries
        }
    );
    assert_eq!(editor.loadout_caption(), "Raid");
    assert!(editor.loadout_busy);
    assert!(editor.take_loadout_request().is_none());
    editor.receive_loadouts(TraitLoadoutsSnapshot {
        spec_id,
        selected_id: 4,
        starter_available: true,
        configs: vec![TraitLoadoutInfo {
            id: 4,
            name: "My Build".into(),
        }],
    });
    assert_eq!(editor.loadout_caption(), "My Build");
    assert!(!editor.loadout_busy);
}
#[test]
fn talent_loadouts_rename_delete_and_dirty_switch_require_correct_confirmations() {
    let mut state = state();
    stage_talent_preview(&mut state).unwrap();
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    editor.action(view, 80, "talent:loadout_select:2").unwrap();
    assert_eq!(editor.loadout_dialog, Some(LoadoutDialog::Switch(2)));
    assert!(editor.take_loadout_request().is_none());
    editor.action(view, 80, "talent:loadout_cancel").unwrap();
    assert!(editor.dirty());
    editor.action(view, 80, "talent:loadout_edit:3").unwrap();
    assert_eq!(editor.loadout_name, "Solo");
    editor.loadout_name = "".into();
    editor.action(view, 80, "talent:loadout_save").unwrap();
    assert!(editor.error_text.is_some());
    assert!(editor.take_loadout_request().is_none());
    editor.loadout_name = "Questing".into();
    editor.action(view, 80, "talent:loadout_save").unwrap();
    assert_eq!(
        editor.take_loadout_request().unwrap().operation,
        TraitLoadoutOperation::Rename {
            id: 3,
            name: "Questing".into()
        }
    );
    editor.receive_loadouts(list(view.editor.snapshot.as_ref().unwrap().spec_id, 1));
    assert!(
        editor.dirty(),
        "Renaming metadata must preserve unapplied talent edits"
    );
    editor.action(view, 80, "talent:loadout_edit:3").unwrap();
    editor.action(view, 80, "talent:loadout_delete").unwrap();
    assert_eq!(editor.loadout_dialog, Some(LoadoutDialog::Delete(3)));
    assert!(editor.take_loadout_request().is_none());
    editor.action(view, 80, "talent:loadout_confirm").unwrap();
    assert_eq!(
        editor.take_loadout_request().unwrap().operation,
        TraitLoadoutOperation::Delete { id: 3 }
    );
}
#[test]
fn talent_loadouts_both_skins_render_three_server_rows_and_selected_caption() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = state();
        state.talents.as_mut().unwrap().editor.loadout_menu = true;
        let mut shared = SharedContext::new();
        shared.insert(state);
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(spellbook_frame_screen).sync(&shared, &mut registry);
        let Some(WidgetData::FontString(text)) = &registry
            .get(registry.get_by_name("TalentLoadoutName").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("caption")
        };
        assert_eq!(text.text, "Raid");
        for (id, name) in [(1, "Raid"), (2, "Dungeons"), (3, "Solo")] {
            let Some(WidgetData::FontString(text)) = &registry
                .get(
                    registry
                        .get_by_name(&format!("TalentLoadoutRow{id}Text"))
                        .unwrap(),
                )
                .unwrap()
                .widget_data
            else {
                panic!("row")
            };
            assert_eq!(text.text, name);
            assert!(
                registry
                    .get_by_name(&format!("TalentLoadoutEdit{id}"))
                    .is_some()
            );
        }
        assert!(registry.get_by_name("TalentLoadoutRow1Check").is_some());
        assert!(registry.get_by_name("TalentLoadoutRow2Check").is_none());
        let Some(WidgetData::Button(button)) = &registry
            .get(registry.get_by_name("TalentNewLoadout").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("new")
        };
        assert_ne!(
            button.state,
            ui_toolkit::widgets::button::ButtonState::Disabled
        );
        assert_eq!(
            button
                .normal_texture
                .as_ref()
                .map(|texture| texture.source.clone()),
            None,
            "Retail dropdown sentinels draw flat menu text, not panel button art"
        );
        assert!(registry.get_by_name("TalentStarterBuild").is_none());
    }
}
#[test]
fn talent_loadouts_both_skins_show_builtin_starter_without_gear() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = state();
        let editor = &mut state.talents.as_mut().unwrap().editor;
        let list = editor.loadouts.as_mut().unwrap();
        list.starter_available = true;
        list.selected_id = u32::MAX;
        editor.loadout_menu = true;
        let mut shared = SharedContext::new();
        shared.insert(state.clone());
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        let mut screen = Screen::new(spellbook_frame_screen);
        screen.sync(&shared, &mut registry);
        game_engine_ui_player_spells::spellbook_frame_component::apply_spellbook_postsetup(
            &state,
            &mut registry,
        );
        assert!(registry.get_by_name("TalentStarterBuild").is_some());
        assert!(registry.get_by_name("TalentStarterBuildCheck").is_some());
        assert!(
            registry
                .get_by_name(&format!("TalentLoadoutEdit{}", u32::MAX))
                .is_none()
        );
        let Some(WidgetData::FontString(text)) = &registry
            .get(registry.get_by_name("TalentLoadoutName").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("caption")
        };
        assert_eq!(text.text, "Starter Build");
        assert_eq!(text.color, [0.53, 0.67, 1.0, 1.0]);
        state
            .talents
            .as_mut()
            .unwrap()
            .editor
            .loadouts
            .as_mut()
            .unwrap()
            .selected_id = 1;
        shared.insert(state.clone());
        screen.sync(&shared, &mut registry);
        game_engine_ui_player_spells::spellbook_frame_component::apply_spellbook_postsetup(
            &state,
            &mut registry,
        );
        let Some(WidgetData::FontString(text)) = &registry
            .get(registry.get_by_name("TalentLoadoutName").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("caption after named switch")
        };
        assert_eq!(text.text, "Raid");
        assert_eq!(text.color, [1.0; 4]);
    }
}

#[test]
fn talent_loadouts_starter_deviation_requires_confirmation_and_undo_restores_guidance() {
    let state = state();
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    editor.loadouts.as_mut().unwrap().selected_id = u32::MAX;
    let action = "talent:node:62122"; // Mage class root authored in Starter991.
    editor.action(view, 80, action).unwrap();
    assert_eq!(
        editor.loadout_dialog,
        Some(LoadoutDialog::StarterDeviation(action.into()))
    );
    assert!(!editor.dirty());
    editor.action(view, 80, "talent:loadout_cancel").unwrap();
    assert!(!editor.dirty());
    editor.action(view, 80, action).unwrap();
    editor.action(view, 80, "talent:loadout_confirm").unwrap();
    assert!(editor.dirty());
    assert_eq!(editor.loadout_caption(), "Default Loadout");
    editor.action(view, 80, "talent:undo").unwrap();
    assert!(!editor.dirty());
    assert_eq!(editor.loadout_caption(), "Starter Build");
    editor.action(view, 80, action).unwrap();
    assert!(matches!(
        editor.loadout_dialog,
        Some(LoadoutDialog::StarterDeviation(_))
    ));
}

#[test]
fn talent_loadouts_modern_dialog_draws_the_mainline_panel_button_sheets() {
    set_thread_skin(ActiveSkin::Modern);
    let mut state = state();
    let editor = &mut state.talents.as_mut().unwrap().editor;
    editor.loadout_dialog = Some(LoadoutDialog::Edit(1));
    editor.loadout_name = "Raid".into();
    let mut shared = SharedContext::new();
    shared.insert(state.clone());
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(spellbook_frame_screen).sync(&shared, &mut registry);
    game_engine_ui_player_spells::spellbook_frame_component::apply_spellbook_postsetup(
        &state,
        &mut registry,
    );
    for name in [
        "TalentLoadoutSave",
        "TalentLoadoutDelete",
        "TalentLoadoutCancel",
    ] {
        let Some(WidgetData::Button(button)) = &registry
            .get(registry.get_by_name(name).unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("dialog button")
        };
        assert_eq!(
            button
                .normal_texture
                .as_ref()
                .map(|texture| texture.source.clone()),
            Some(ui_toolkit::widgets::texture::TextureSource::FileDataId(
                130828
            ))
        );
        assert_eq!(
            button
                .pushed_texture
                .as_ref()
                .map(|texture| texture.source.clone()),
            Some(ui_toolkit::widgets::texture::TextureSource::FileDataId(
                130825
            ))
        );
        assert_eq!(
            button
                .disabled_texture
                .as_ref()
                .map(|texture| texture.source.clone()),
            Some(ui_toolkit::widgets::texture::TextureSource::FileDataId(
                130824
            ))
        );
    }
}

#[test]
fn talent_loadouts_ignore_list_from_other_spec() {
    let state = state();
    let view = state.talents.as_ref().unwrap();
    let mut editor: TalentEditor = view.editor.clone();
    editor.receive_loadouts(list(70, 2));
    assert_eq!(editor.loadout_caption(), "Raid");
}

#[test]
fn talent_loadouts_import_export_roundtrip_queues_authoritative_create_only() {
    let mut state = state();
    let view = state.talents.as_mut().unwrap();
    let tree = view.rules.as_ref().unwrap();
    let context = game_engine_core::talent_data::rules::TraitContext {
        spec_id: 62,
        level: 80,
    };
    let config = game_engine_core::talent_data::loadout_string::decode(
        tree,
        context,
        include_str!("../../core/tests/fixtures/talent_mage_full.txt").trim(),
    )
    .unwrap();
    let mut expected: Vec<_> = config
        .iter()
        .map(|entry| shared::protocol::TraitEntrySelection {
            node_id: entry.node_id,
            entry_id: entry.entry_id,
            rank: entry.total() as u8,
        })
        .collect();
    expected.sort_by_key(|entry| (entry.node_id, entry.entry_id));
    view.editor
        .receive_snapshot(shared::protocol::TraitConfigSnapshot {
            spec_id: 62,
            tree_id: tree.tree_id,
            entries: expected.clone(),
            unspent: game_engine_core::talent_data::rules::unspent(tree, context, &config),
        });
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    assert!(editor.can_export(view));
    editor.action(view, 80, "talent:loadout_export").unwrap();
    let text = editor.take_loadout_export().unwrap();
    assert!(editor.take_loadout_request().is_none());
    editor.undo();
    editor.action(view, 80, "talent:loadout_import").unwrap();
    assert_eq!(editor.loadout_dialog, Some(LoadoutDialog::Import));
    editor.loadout_code = text;
    editor.loadout_name = "Imported".into();
    editor.action(view, 80, "talent:loadout_save").unwrap();
    assert_eq!(editor.loadout_caption(), "Raid");
    assert!(!editor.dirty(), "Import cannot invent a committed snapshot");
    assert_eq!(
        editor.take_loadout_request().unwrap().operation,
        TraitLoadoutOperation::Create {
            name: "Imported".into(),
            entries: expected
        }
    );
}

#[test]
fn talent_loadouts_invalid_import_retains_dialog_and_never_sends_request() {
    let state = state();
    let view = state.talents.as_ref().unwrap();
    let mut editor = view.editor.clone();
    editor.action(view, 80, "talent:loadout_import").unwrap();
    editor.loadout_name = "Bad".into();
    editor.loadout_code = "invalid!".into();
    editor.action(view, 80, "talent:loadout_save").unwrap();
    assert_eq!(
        editor.error_text.as_deref(),
        Some("Error: Invalid loadout code")
    );
    assert_eq!(editor.loadout_dialog, Some(LoadoutDialog::Import));
    assert!(editor.take_loadout_request().is_none());
    assert!(!editor.loadout_busy);
    let mut state = state.clone();
    state.talents.as_mut().unwrap().editor = editor;
    let mut shared = SharedContext::new();
    shared.insert(state);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(spellbook_frame_screen).sync(&shared, &mut registry);
    assert!(registry.get_by_name("TalentImportErrorText").is_some());
    assert!(
        registry.get_by_name("TalentError").is_none(),
        "Retail Import error belongs only to its modal, not the commit footer"
    );
}

#[test]
fn talent_loadouts_import_dialog_has_retail_fields_limits_and_shared_geometry() {
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut state = state();
        state.viewport = [1920.0, 1080.0];
        let view = state.talents.as_ref().unwrap().clone();
        state
            .talents
            .as_mut()
            .unwrap()
            .editor
            .action(&view, 80, "talent:loadout_import")
            .unwrap();
        let mut shared = SharedContext::new();
        shared.insert(state.clone());
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(spellbook_frame_screen).sync(&shared, &mut registry);
        game_engine_ui_player_spells::spellbook_frame_component::apply_spellbook_postsetup(
            &state,
            &mut registry,
        );
        let dialog = registry
            .get(registry.get_by_name("TalentLoadoutDialog").unwrap())
            .unwrap();
        assert_eq!(
            (dialog.width.value(), dialog.height.value()),
            (460.0, 275.0)
        );
        let Some(WidgetData::EditBox(code)) = &registry
            .get(registry.get_by_name("TalentLoadoutCodeInput").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("multiline code field")
        };
        assert!(code.multi_line);
        assert_eq!(code.max_letters, Some(1000));
        // InputScrollFrameTemplate207; GameFontHighlightSmall -> Roman Friz10/white.
        assert_eq!(code.font_size, 10.0);
        assert_eq!(code.text_color, [1.0; 4]);
        let Some(WidgetData::EditBox(name)) = &registry
            .get(registry.get_by_name("TalentLoadoutNameInput").unwrap())
            .unwrap()
            .widget_data
        else {
            panic!("name field")
        };
        assert_eq!(name.max_letters, Some(30));
    }
}

#[test]
fn talent_loadouts_retail_export_disallows_drafts_and_unspent_points() {
    let state = state();
    let view = state.talents.as_ref().unwrap();
    assert!(!view.editor.can_export(view));
    let mut state = state.clone();
    stage_talent_preview(&mut state).unwrap();
    let view = state.talents.as_ref().unwrap();
    assert!(view.editor.dirty());
    assert!(!view.editor.can_export(view));
}
