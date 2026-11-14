use super::{ScreenPostsetup, forever_glue_click_kit};

#[test]
fn forever_glue_clicks_use_the_authored_frame_xml_kits() {
    let cases = [
        (
            ScreenPostsetup::CharacterSelect,
            Some("EnterWorld"),
            "enter_world",
            809,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            Some("CreateChar"),
            "create_toggle",
            813,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            Some("DeleteChar"),
            "delete_char",
            810,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            Some("BackToLogin"),
            "back",
            812,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            Some("CharSelectMenuTab"),
            "menu",
            778,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            None,
            "account_options",
            811,
        ),
        (ScreenPostsetup::CharacterSelect, None, "select_char:0", 814),
        (
            ScreenPostsetup::CharacterSelect,
            None,
            "confirm_delete_char",
            798,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            None,
            "cancel_delete_char",
            799,
        ),
        (ScreenPostsetup::CharacterSelect, None, "change_realm", 810),
        (ScreenPostsetup::CharacterSelect, None, "realm_list_ok", 805),
        (
            ScreenPostsetup::CharacterSelect,
            None,
            "realm_list_cancel",
            807,
        ),
        (
            ScreenPostsetup::CharacterSelect,
            None,
            "rotate_character",
            861,
        ),
        (
            ScreenPostsetup::CharacterCreate,
            Some("CharCreateButton"),
            "create_confirm",
            818,
        ),
        (
            ScreenPostsetup::CharacterCreate,
            Some("CharCreateNext"),
            "next_mode",
            813,
        ),
        (
            ScreenPostsetup::CharacterCreate,
            Some("CharCreateBack"),
            "back",
            819,
        ),
        (
            ScreenPostsetup::CharacterCreate,
            None,
            "randomize_name",
            817,
        ),
        (ScreenPostsetup::Login, None, "connect", 856),
    ];

    for (screen, frame_name, action, expected) in cases {
        assert_eq!(
            forever_glue_click_kit(screen, frame_name, action),
            expected,
            "frame={frame_name:?} action={action}"
        );
    }
}
