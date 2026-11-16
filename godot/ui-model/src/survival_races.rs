//! Survival race display names (user decision 2026-11-15, game-server
//! `docs/specs/survival-mode.md` sections 1 and 2): in survival UI, Blood Elves are
//! "Sunborn" and Void Elves "Shadowborn". Display text only; the race ID, model and rules
//! stay the same, and standard mode keeps the ChrRaces names.

/// TUNABLE: ChrRaces ID and the survival display name. One name serves both sexes: it
/// replaces `Name_lang` and `Name_female_lang` alike.
pub const SURVIVAL_RACE_NAMES: &[(u8, &str)] = &[(10, "Sunborn"), (29, "Shadowborn")];

/// The survival display name of `race`, if survival renames it.
pub fn survival_race_name(race: u8) -> Option<&'static str> {
    SURVIVAL_RACE_NAMES
        .iter()
        .find(|&&(id, _)| id == race)
        .map(|&(_, name)| name)
}

/// `standard`, the race's ChrRaces name, as a survivor sees `race`.
pub fn survival_race_text(race: u8, standard: &str) -> &str {
    survival_race_name(race).unwrap_or(standard)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blood_and_void_elves_are_renamed_and_other_races_keep_their_names() {
        assert_eq!(survival_race_text(10, "Blood Elf"), "Sunborn");
        assert_eq!(survival_race_text(29, "Void Elf"), "Shadowborn");
        assert_eq!(survival_race_text(1, "Human"), "Human");
        assert_eq!(survival_race_text(4, "Night Elf"), "Night Elf");
    }
}
