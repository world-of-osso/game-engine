//! Survival mode sounds (game-server docs/specs/survival-mode.md). Exact local SoundKit and
//! SoundKitEntry rows; files are local CASC Ogg copies at `sounds/{fdid}.ogg`.
use crate::ui_sound_kits::UiSoundKit;

/// The moan of a zombie horde within earshot (spec section 9 "Hordes": distant moans
/// audible 300 yd ahead): SoundKit 1472, the zombie's pre-aggro moan
/// (`sound/creature/zombie/zombiepreaggro.ogg`, FileDataID 565186; SoundKit VolumeFloat
/// 0.689999998, its one SoundKitEntry 2164).
pub const HORDE_MOAN: UiSoundKit = UiSoundKit {
    id: 1472,
    volume: 0.689999998,
    files: &[565186],
};
