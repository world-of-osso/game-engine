//! Interface sound kits that native frames play (`PlaySound(SOUNDKIT.*)`), with their
//! `SoundKit.VolumeFloat` and `SoundKitEntry` files. Retail kits and Forever Glue kits use
//! separate rows. Files are local Ogg copies at `sounds/ui/{fdid}.ogg`.

/// `SOUNDKIT.IG_CHARACTER_INFO_OPEN`.
pub const IG_CHARACTER_INFO_OPEN: u32 = 839;
/// `SOUNDKIT.IG_CHARACTER_INFO_CLOSE`.
pub const IG_CHARACTER_INFO_CLOSE: u32 = 840;
/// `SOUNDKIT.IG_MAINMENU_OPTION_CHECKBOX_ON`.
pub const IG_MAINMENU_OPTION_CHECKBOX_ON: u32 = 856;
/// `SOUNDKIT.IG_MAINMENU_OPTION_CHECKBOX_OFF`.
pub const IG_MAINMENU_OPTION_CHECKBOX_OFF: u32 = 857;

/// Forever 1.60.1.70938 Glue SoundKitConstants IDs.
pub const FOREVER_GLUE_TITLE_OPTIONS: u32 = 778;
pub const FOREVER_GLUE_TITLE_OPTION_OK: u32 = 798;
pub const FOREVER_GLUE_TITLE_OPTION_EXIT: u32 = 799;
pub const FOREVER_GLUE_REALM_OK: u32 = 805;
pub const FOREVER_GLUE_REALM_CANCEL: u32 = 807;
pub const FOREVER_GLUE_ENTER_WORLD: u32 = 809;
pub const FOREVER_GLUE_DELETE_CHARACTER: u32 = 810;
pub const FOREVER_GLUE_ACCOUNT_OPTIONS: u32 = 811;
pub const FOREVER_GLUE_EXIT: u32 = 812;
pub const FOREVER_GLUE_CREATE_NEW: u32 = 813;
pub const FOREVER_GLUE_CHARACTER_CLASS: u32 = 814;
pub const FOREVER_GLUE_CHARACTER_LOOK: u32 = 817;
pub const FOREVER_GLUE_CREATE_CHARACTER: u32 = 818;
pub const FOREVER_GLUE_CREATE_CANCEL: u32 = 819;
pub const FOREVER_GLUE_DEFAULT_BUTTON: u32 = 856;
pub const FOREVER_GLUE_ROTATE_CHARACTER: u32 = 861;

/// `SOUNDKIT.ITEM_REPAIR`.
pub const ITEM_REPAIR: u32 = 7994;
/// Cached Mainline SoundKitConstants.lua RAID_BOSS_EMOTE_WARNING.
pub const RAID_BOSS_EMOTE_WARNING: u32 = 12197;
/// Retail ReadyCheckListenerFrame OnShow / SoundKitConstants.lua:84.
pub const READY_CHECK: u32 = 8960;
/// Retail `RaidWarningFrameMixin:OnEvent` CHAT_MSG_RAID_WARNING / SoundKitConstants.lua:83.
pub const RAID_WARNING: u32 = 8959;
/// Retail ScenarioObjectiveTracker's stage completion sound.
pub const UI_SCENARIO_STAGE_END: u32 = 31_757;
/// Retail SoundKitConstants.lua PlayerCountdown kits.
pub const UI_COUNTDOWN_TIMER: u32 = 158565;
pub const UI_COUNTDOWN_FINISHED: u32 = 158566;
pub const UI_COUNTDOWN_BAR_STATE_STARTS: u32 = 158958;
pub const UI_COUNTDOWN_BAR_STATE_FINISHED: u32 = 158959;
pub const UI_COUNTDOWN_MEDIUM_NUMBER_FINISHED: u32 = 158960;
/// Retail Expert submode pointer and assigned-key activation sounds.
pub const HOUSING_EXPERTMODE_SUB_MENU_BUTTON_TOGGLE: u32 = 286137;
pub const HOUSING_EXPERTMODE_SUB_MENU_BUTTON_TOGGLE_SHORTCUT: u32 = 304887;
/// Retail PerksProgram.OnShow/OnHide, active70391 SoundKitConstants.lua.
pub const TRADING_POST_UI_MENU_OPEN: u32 = 218932;
pub const TRADING_POST_UI_MENU_CLOSE: u32 = 218933;
/// Retail product OnEnter, including the inherited frozen product template.
pub const TRADING_POST_UI_ITEM_HOVER: u32 = 218934;
/// Retail Products.OnProductSelected, except silenced provider reselection.
pub const TRADING_POST_UI_ITEM_SELECT: u32 = 218230;
/// Retail FreezeDraggedItem after accepting the actual dragged product.
pub const TRADING_POST_UI_ITEM_LOCKING: u32 = 218229;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiSoundKit {
    pub id: u32,
    pub volume: f32,
    /// `SoundKitEntry.FileDataID`s, all `Frequency` 1 and `Volume` 1.
    pub files: &'static [u32],
}

/// Retail AlertFrameSystems.lua `NewRecipeLearnedAlertFrame_SetUp`.
pub const UI_PROFESSIONS_NEW_RECIPE_LEARNED_TOAST: u32 = 73_919;
/// Retail `Learning` (spell 483) cast visual 222 → kit 368; also the
/// trainer impact visual 107 → kit 362. Both reference SoundKit 1455.
pub const RECIPE_LEARN: u32 = 1_455;

const KITS: &[UiSoundKit] = &[
    UiSoundKit {
        id: HOUSING_EXPERTMODE_SUB_MENU_BUTTON_TOGGLE,
        volume: 0.125_892_53,
        files: &[6_838_456],
    },
    UiSoundKit {
        id: HOUSING_EXPERTMODE_SUB_MENU_BUTTON_TOGGLE_SHORTCUT,
        volume: 0.125_892_53,
        files: &[6_838_456],
    },
    UiSoundKit {
        id: TRADING_POST_UI_MENU_OPEN,
        volume: 0.562_341_33,
        files: &[4956048, 4956050, 4956052, 4956054, 4956056],
    },
    // Lifecycle/files/gain only. Kit218933 pitch adjustment/variation remains a
    // named audio-engine gap; this existing player deliberately has no pitch path.
    UiSoundKit {
        id: TRADING_POST_UI_MENU_CLOSE,
        volume: 0.01,
        files: &[
            4555731, 4555733, 4555735, 4555737, 4555739, 4555741, 4555743, 4555745, 4555747,
            4555749,
        ],
    },
    UiSoundKit {
        id: RAID_BOSS_EMOTE_WARNING,
        volume: 0.398_107_17,
        files: &[567_394],
    },
    UiSoundKit {
        id: UI_COUNTDOWN_TIMER,
        volume: 0.9,
        files: &[567474],
    },
    UiSoundKit {
        id: UI_COUNTDOWN_FINISHED,
        volume: 0.8,
        files: &[567438],
    },
    UiSoundKit {
        id: UI_COUNTDOWN_BAR_STATE_STARTS,
        volume: 0.9,
        files: &[566236],
    },
    UiSoundKit {
        id: UI_COUNTDOWN_BAR_STATE_FINISHED,
        volume: 0.9,
        files: &[566236],
    },
    UiSoundKit {
        id: UI_COUNTDOWN_MEDIUM_NUMBER_FINISHED,
        volume: 0.9,
        files: &[566236],
    },
    UiSoundKit {
        id: IG_CHARACTER_INFO_OPEN,
        volume: 0.398_107_17,
        files: &[567_507], // sound/interface/ucharactersheetopen.ogg
    },
    UiSoundKit {
        id: IG_CHARACTER_INFO_CLOSE,
        volume: 0.501_187_2,
        files: &[567_433], // sound/interface/ucharactersheetclose.ogg
    },
    UiSoundKit {
        id: IG_MAINMENU_OPTION_CHECKBOX_ON,
        volume: 0.251_188_64,
        files: &[567_407], // sound/interface/uchatscrollbutton.ogg
    },
    // Active70391 SoundKit857/Entry926: same file as ON, with its authored OFF gain.
    UiSoundKit {
        id: IG_MAINMENU_OPTION_CHECKBOX_OFF,
        volume: 0.5,
        files: &[567_407],
    },
    UiSoundKit {
        id: ITEM_REPAIR,
        volume: 0.69,
        // sound/spells/tradeskills/mininghit{a..}.ogg
        files: &[569_801, 569_811, 569_792, 569_794, 569_821],
    },
    UiSoundKit {
        id: TRADING_POST_UI_ITEM_HOVER,
        volume: 0.891_250_9,
        files: &[4_906_953],
    },
    UiSoundKit {
        id: TRADING_POST_UI_ITEM_LOCKING,
        volume: 0.707_945_76,
        files: &[4_908_453, 4_908_455, 4_908_457, 4_908_459],
    },
    UiSoundKit {
        id: READY_CHECK,
        volume: 1.0,
        files: &[567_478],
    },
    // SoundKit 8959 VolumeFloat 0.699999988; SoundKitEntry 9400 `raidwarning.ogg`.
    UiSoundKit {
        id: RAID_WARNING,
        volume: 0.699_999_99,
        files: &[567_397],
    },
    UiSoundKit {
        id: TRADING_POST_UI_ITEM_SELECT,
        volume: 0.79,
        files: &[4_906_955],
    },
    // SoundKit 31757 VolumeFloat 0.899999976; SoundKitEntry 61667, Volume 1.
    UiSoundKit {
        id: UI_SCENARIO_STAGE_END,
        volume: 0.9,
        files: &[648_557],
    },
    UiSoundKit {
        id: UI_PROFESSIONS_NEW_RECIPE_LEARNED_TOAST,
        volume: 0.316_227_76,
        files: &[1_133_997],
    },
    UiSoundKit {
        id: RECIPE_LEARN,
        volume: 0.707_945_76,
        files: &[568_274],
    },
];

// The active wowf 1.60.1.70938 root resolves these table FIDs, while their WDC5
// headers identify wowstatic_1_60_1_70399. Only readable sections are mapped; the
// zero-filled extraction does not match either full-file content key. The 105
// SoundKit rows and 560 SoundKitEntry rows in encrypted sections remain unavailable.
const FOREVER_GLUE_KITS: &[UiSoundKit] = &[
    UiSoundKit {
        id: FOREVER_GLUE_TITLE_OPTIONS,
        volume: 0.398_107_17,
        files: &[6_698_549],
    },
    UiSoundKit {
        id: FOREVER_GLUE_TITLE_OPTION_OK,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_TITLE_OPTION_EXIT,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_REALM_OK,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_REALM_CANCEL,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_ENTER_WORLD,
        volume: 0.501_187_2,
        files: &[6_698_545],
    },
    UiSoundKit {
        id: FOREVER_GLUE_DELETE_CHARACTER,
        volume: 0.316_227_76,
        files: &[6_698_565],
    },
    UiSoundKit {
        id: FOREVER_GLUE_ACCOUNT_OPTIONS,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_EXIT,
        volume: 0.316_227_76,
        files: &[6_698_565],
    },
    UiSoundKit {
        id: FOREVER_GLUE_CREATE_NEW,
        volume: 0.316_227_76,
        files: &[6_698_565],
    },
    UiSoundKit {
        id: FOREVER_GLUE_CHARACTER_CLASS,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_CHARACTER_LOOK,
        volume: 0.75,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_CREATE_CHARACTER,
        volume: 0.749_894_2,
        files: &[567_522],
    },
    UiSoundKit {
        id: FOREVER_GLUE_CREATE_CANCEL,
        volume: 0.316_227_76,
        files: &[6_698_565],
    },
    UiSoundKit {
        id: FOREVER_GLUE_DEFAULT_BUTTON,
        volume: 0.5,
        files: &[567_407],
    },
    UiSoundKit {
        id: FOREVER_GLUE_ROTATE_CHARACTER,
        volume: 0.5,
        files: &[567_407],
    },
];

pub fn forever_glue_ui_sound_kit(id: u32) -> Option<&'static UiSoundKit> {
    FOREVER_GLUE_KITS.iter().find(|kit| kit.id == id)
}

pub fn ui_sound_kit(id: u32) -> Option<&'static UiSoundKit> {
    KITS.iter().find(|kit| kit.id == id)
}

impl UiSoundKit {
    /// The file a play picks: `SoundKitEntry` rows are equally likely (`Frequency` 1).
    pub fn file(&self, roll: u32) -> u32 {
        self.files[roll as usize % self.files.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_native_sound_uses_cached_retail_raid_boss_warning_rows() {
        let warning = ui_sound_kit(12197).expect("Retail RaidBossEmote warning kit");
        assert_eq!((warning.volume, warning.file(0)), (0.398_107_17, 567_394));
    }

    #[test]
    fn recipe_learned_sounds_resolve_the_two_retail_clips_and_gains() {
        let learn = ui_sound_kit(RECIPE_LEARN).unwrap();
        assert_eq!((learn.volume, learn.file(0)), (0.707_945_76, 568_274));
        let toast = ui_sound_kit(UI_PROFESSIONS_NEW_RECIPE_LEARNED_TOAST).unwrap();
        assert_eq!((toast.volume, toast.file(0)), (0.316_227_76, 1_133_997));
    }

    #[test]
    fn scenario_stage_end_plays_the_retail_clip_at_its_authored_gain() {
        let kit = ui_sound_kit(31_757).expect("Retail scenario stage end is playable");
        assert_eq!((kit.volume, kit.file(17)), (0.9, 648_557));
    }

    #[test]
    fn journeys_watch_sounds_use_the_authored_on_off_gain_and_existing_clip() {
        let on = ui_sound_kit(856).unwrap();
        let off = ui_sound_kit(857).expect("Retail checkbox OFF kit");
        assert_eq!((on.volume, on.file(0)), (0.251_188_64, 567_407));
        assert_eq!((off.volume, off.file(0)), (0.5, 567_407));
    }

    #[test]
    fn housing_expert_submode_sounds_resolve_the_same_authored_clip_and_gain() {
        for id in [286137, 304887] {
            let kit = ui_sound_kit(id).expect("Retail Expert submode sound kit");
            assert_eq!((kit.volume, kit.file(0)), (0.125_892_53, 6_838_456));
            assert_eq!(kit.file(1), 6_838_456);
        }
    }

    #[test]
    fn forever_glue_kits_keep_the_readable_table_rows() {
        let rows = [
            (778, 0.398_107_17, 6_698_549),
            (798, 0.75, 567_407),
            (799, 0.75, 567_407),
            (805, 0.75, 567_407),
            (807, 0.75, 567_407),
            (809, 0.501_187_2, 6_698_545),
            (810, 0.316_227_76, 6_698_565),
            (811, 0.75, 567_407),
            (812, 0.316_227_76, 6_698_565),
            (813, 0.316_227_76, 6_698_565),
            (814, 0.75, 567_407),
            (817, 0.75, 567_407),
            (818, 0.749_894_2, 567_522),
            (819, 0.316_227_76, 6_698_565),
            (856, 0.5, 567_407),
            (861, 0.5, 567_407),
        ];
        for (id, volume, fdid) in rows {
            let kit = forever_glue_ui_sound_kit(id).expect("Forever Glue SoundKit row");
            assert_eq!(kit.id, id);
            assert!((kit.volume - volume).abs() < f32::EPSILON);
            assert_eq!(kit.file(0), fdid);
        }
    }

    #[test]
    fn merchant_kits_carry_their_soundkit_rows() {
        let open = ui_sound_kit(IG_CHARACTER_INFO_OPEN).unwrap();
        assert_eq!((open.volume, open.file(0)), (0.398_107_17, 567_507));
        let repair = ui_sound_kit(ITEM_REPAIR).unwrap();
        assert_eq!(repair.files.len(), 5);
        assert_eq!(repair.file(6), 569_811);
        assert_eq!(ui_sound_kit(1), None);
    }
}
