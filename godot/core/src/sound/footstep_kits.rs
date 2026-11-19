//! Retail terrain footsteps, joined on DB2 IDs rather than asset names.
use super::{SoundFile, Table, sounds::read_sound_files, voice};
use crate::client_options_data::SoundOptionsFile;
use crate::spell_visual::VoiceSource;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

/// TerrainType.ID, not the TerrainTypeSounds.ID in FootstepTerrainLookup.
pub const DEFAULT_TERRAIN_TYPE: u8 = 0;
const VARY_PITCH: i64 = 0x400;

/// GroundEffectTexture.Sound is TerrainType.ID (Retail 70688, 0x141bc7460).
pub fn read_ground_effect_terrain_types(dir: &Path) -> Result<HashMap<u32, u8>, String> {
    Table::read(dir, "GroundEffectTexture")?
        .ints(["ID", "Sound"])?
        .into_iter()
        .map(|[id, terrain]| {
            let terrain = u8::try_from(terrain)
                .map_err(|_| format!("GroundEffectTexture {id}: invalid TerrainType {terrain}"))?;
            Ok((id as u32, terrain))
        })
        .collect()
}

pub struct FootstepKits {
    players: HashMap<(u8, u8), u32>,
    displays: HashMap<u32, u32>,
    creature_footsteps: HashMap<u32, u32>,
    terrain_sounds: HashMap<u8, u32>,
    terrain_kits: HashMap<(u32, u32), [u32; 2]>,
    kits: HashMap<u32, FootstepKit>,
}

pub struct FootstepKit {
    pub id: u32,
    volume: f32,
    pub min_distance: f32,
    pub cutoff: f32,
    pitch_adjust: f32,
    pitch_range: [f32; 2],
    pub files: Vec<SoundFile>,
}

impl FootstepKits {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let terrain_kits = read_terrain_kits(dir)?;
        let referenced = terrain_kits
            .values()
            .flatten()
            .copied()
            .filter(|id| *id != 0)
            .collect();
        Ok(Self {
            players: voice::player_displays(dir)?,
            displays: voice::display_voices(dir)?,
            creature_footsteps: Table::read(dir, "CreatureSoundData")?
                .ints(["ID", "SoundFootstepID"])?
                .into_iter()
                .filter(|[_, selector]| *selector != 0)
                .map(|[row, selector]| (row as u32, selector as u32))
                .collect(),
            terrain_sounds: Table::read(dir, "TerrainType")?
                .ints(["ID", "SoundID"])?
                .into_iter()
                .map(|[terrain, sound]| (terrain as u8, sound as u32))
                .collect(),
            kits: read_kits(dir, &referenced)?,
            terrain_kits,
        })
    }

    pub fn select(&self, source: VoiceSource, terrain: u8, splash: bool) -> Option<&FootstepKit> {
        let display = match source {
            VoiceSource::Player { race, sex } => *self.players.get(&(race, sex))?,
            VoiceSource::Creature { display_id } => display_id,
        };
        let creature_sound = self.displays.get(&display)?;
        let footstep = *self.creature_footsteps.get(creature_sound)?;
        // Retail 70688 0x141aed720 retries TerrainType 0, keeping the splash selector.
        let kit_id = self
            .kit_id(footstep, terrain, splash)
            .or_else(|| self.kit_id(footstep, DEFAULT_TERRAIN_TYPE, splash))?;
        self.kits.get(&kit_id)
    }

    fn kit_id(&self, footstep: u32, terrain: u8, splash: bool) -> Option<u32> {
        let sound = *self.terrain_sounds.get(&terrain)?;
        let id = self.terrain_kits.get(&(footstep, sound))?[usize::from(splash)];
        (id != 0).then_some(id)
    }
}

impl FootstepKit {
    /// Linear gain before spatialization; the user's SFX and master gains apply once each.
    pub fn gain(&self, file: &SoundFile, settings: &SoundOptionsFile) -> f32 {
        if settings.muted {
            return 0.0;
        }
        self.volume * file.volume * settings.effects_volume * settings.master_volume
    }

    pub fn pitch(&self, uniform_roll: f32) -> f32 {
        let [low, high] = self.pitch_range;
        1.0 + self.pitch_adjust + low + (high - low) * uniform_roll
    }
}

fn read_terrain_kits(dir: &Path) -> Result<HashMap<(u32, u32), [u32; 2]>, String> {
    let table = Table::read(dir, "FootstepTerrainLookup")?;
    let rows = table.ints([
        "CreatureFootstepID",
        "TerrainSoundID",
        "SoundID",
        "SoundIDSplash",
    ])?;
    Ok(rows
        .into_iter()
        .filter(|[_, terrain, ..]| *terrain >= 0)
        .map(|[creature, terrain, dry, wet]| {
            ((creature as u32, terrain as u32), [dry as u32, wet as u32])
        })
        .collect())
}

fn read_kits(dir: &Path, referenced: &HashSet<u32>) -> Result<HashMap<u32, FootstepKit>, String> {
    let table = Table::read(dir, "SoundKit")?;
    let keys = table.ints(["ID", "Flags"])?;
    let mixes = table.floats([
        "VolumeFloat",
        "MinDistance",
        "DistanceCutoff",
        "PitchAdjust",
        "PitchVariationMinus",
        "PitchVariationPlus",
    ])?;
    let mut files = read_sound_files(dir, |id| referenced.contains(&id))?;
    Ok(keys
        .into_iter()
        .zip(mixes)
        .filter_map(|([id, flags], mix)| {
            let id = id as u32;
            let files = files.remove(&id)?;
            let [volume, min_distance, cutoff, pitch_adjust, minus, plus] = mix;
            let pitch_range = if flags & VARY_PITCH != 0 {
                [-minus, plus]
            } else {
                [0.0; 2]
            };
            Some((
                id,
                FootstepKit {
                    id,
                    volume,
                    min_distance,
                    cutoff,
                    pitch_adjust,
                    pitch_range,
                    files,
                },
            ))
        })
        .collect())
}

#[cfg(test)]
#[path = "footstep_kits_tests.rs"]
mod tests;
