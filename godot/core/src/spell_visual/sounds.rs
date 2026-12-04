use super::*;
use std::io::{BufRead, BufReader};

// Active SoundKitEntry: BowRelease02, GunFire01–03, spell_hu_crossbowshoot_01–06.
pub const BOW_RELEASE_KIT: u32 = 15_926;
pub const GUN_RELEASE_KIT: u32 = 39_329;
pub const CROSSBOW_RELEASE_KIT: u32 = 40_010;
const RANGED_KITS: &[u32] = &[BOW_RELEASE_KIT, GUN_RELEASE_KIT, CROSSBOW_RELEASE_KIT];

impl SpellVisualCatalog {
    pub fn sound_kit(&self, id: u32) -> Option<&KitSound> {
        self.sound_kits.get(&id)
    }

    /// The `SoundKit`s kits, missiles, unit voices and melee reference, with their
    /// `SoundKitEntry` files.
    pub(super) fn read_sound_kits(&mut self, dir: &Path) -> Result<(), String> {
        let referenced: std::collections::HashSet<u32> = self
            .kits
            .values()
            .flat_map(|kit| kit.sound_kits.iter().copied())
            .chain(self.missiles.values().flatten().map(|row| row.sound_kit))
            .chain(self.voices.sound_kits())
            .chain(self.melee.sound_kits())
            .chain(RANGED_KITS.iter().copied())
            .filter(|&id| id != 0)
            .collect();
        self.read_referenced_sounds(dir, &referenced)?;
        self.read_sound_files(dir)
    }

    pub(super) fn read_referenced_sounds(
        &mut self,
        dir: &Path,
        referenced: &std::collections::HashSet<u32>,
    ) -> Result<(), String> {
        let kits = Table::read(dir, "SoundKit")?;
        let kit_ints = kits.ints(["ID", "Flags"])?;
        let kit_floats = kits.floats(["VolumeFloat", "MinDistance", "DistanceCutoff"])?;
        for ([id, flags], [volume, min_distance, distance_cutoff]) in
            kit_ints.into_iter().zip(kit_floats)
        {
            if referenced.contains(&(id as u32)) {
                self.sound_kits.insert(
                    id as u32,
                    KitSound {
                        sound_kit_id: id as u32,
                        volume,
                        looping: flags & SOUND_KIT_LOOPING != 0,
                        min_distance,
                        distance_cutoff,
                        files: Vec::new(),
                    },
                );
            }
        }
        Ok(())
    }

    pub(super) fn read_sound_files(&mut self, dir: &Path) -> Result<(), String> {
        let files = read_sound_files(dir, |kit| self.sound_kits.contains_key(&kit))?;
        for (kit, files) in files {
            if let Some(sound) = self.sound_kits.get_mut(&kit) {
                sound.files = files;
            }
        }
        Ok(())
    }
}

/// Stream numeric SoundKitEntry rows; keep only entries the caller references, in ID order.
pub(super) fn read_sound_files(
    dir: &Path,
    referenced: impl Fn(u32) -> bool,
) -> Result<HashMap<u32, Vec<SoundFile>>, String> {
    use crate::csv_util::{header_index, parse_field};

    let path = dir.join("SoundKitEntry.csv");
    let open_error = |error| format!("read {}: {error}", path.display());
    let file = crate::csv_util::open_csv(&path).map_err(open_error)?;
    let mut lines = BufReader::new(file).lines();
    let header = lines
        .next()
        .ok_or_else(|| format!("{}: missing header", path.display()))?;
    let header = parse_csv_line(&header.map_err(open_error)?);
    let parent = header_index(&header, "SoundKitID", &path)?;
    let columns = EntryColumns {
        id: header_index(&header, "ID", &path)?,
        fdid: header_index(&header, "FileDataID", &path)?,
        frequency: header_index(&header, "Frequency", &path)?,
        volume: header_index(&header, "Volume", &path)?,
    };
    let mut files: HashMap<u32, Vec<(u32, SoundFile)>> = HashMap::new();
    for (line_number, line) in lines.enumerate() {
        let line = line.map_err(open_error)?;
        let row_error = |error| format!("{} row {}: {error}", path.display(), line_number + 2);
        // The export's parent key is numeric, and the table has no text columns.
        let kit: u32 = line
            .split(',')
            .nth(parent)
            .and_then(|cell| cell.parse().ok())
            .ok_or_else(|| row_error("invalid SoundKitID".to_string()))?;
        if referenced(kit) {
            let fields = parse_csv_line(&line);
            let id = parse_field(&fields, columns.id).map_err(row_error)?;
            let file = columns.parse(&fields).map_err(row_error)?;
            files.entry(kit).or_default().push((id, file));
        }
    }
    Ok(files
        .into_iter()
        .map(|(kit, mut entries)| {
            entries.sort_unstable_by_key(|(id, _)| *id);
            (kit, entries.into_iter().map(|(_, entry)| entry).collect())
        })
        .collect())
}

struct EntryColumns {
    id: usize,
    fdid: usize,
    frequency: usize,
    volume: usize,
}

impl EntryColumns {
    fn parse(&self, fields: &[String]) -> Result<SoundFile, String> {
        use crate::csv_util::parse_field;
        Ok(SoundFile {
            fdid: parse_field(fields, self.fdid)?,
            frequency: parse_field(fields, self.frequency)?,
            volume: parse_field(fields, self.volume)?,
        })
    }
}
