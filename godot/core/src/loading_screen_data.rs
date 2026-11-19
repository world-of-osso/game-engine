//! Authored world-loading artwork from LoadingScreens and MapLoadingScreen DB2 exports.

use std::{collections::HashMap, path::Path};

use crate::{csv_util::read_db2_rows, map_catalog::MapIdentity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadingScreenArt {
    main: u32,
    narrow: u32,
    wide: u32,
    wide_16_9: u32,
}

impl LoadingScreenArt {
    /// Retail 70688's legacy file selection, including rows with only one authored variant.
    pub fn file_data_id(self, aspect: f32) -> Option<u32> {
        const WIDE_16_9_THRESHOLD: f32 = 1.601;
        const WIDE_THRESHOLD: f32 = 1.334_333_4;
        let [narrow, wide, wide_16_9] = [self.narrow, self.wide, self.wide_16_9];
        let use_16_9 =
            wide_16_9 != 0 && (aspect > WIDE_16_9_THRESHOLD || (wide == 0 && narrow == 0));
        let prefer_wide = aspect > WIDE_THRESHOLD && aspect <= WIDE_16_9_THRESHOLD;
        let use_wide = wide != 0 && (prefer_wide || narrow == 0 || wide_16_9 == 0);
        let id = if self.main != 0 {
            self.main
        } else if use_16_9 {
            wide_16_9
        } else if use_wide {
            wide
        } else {
            narrow
        };
        (id != 0).then_some(id)
    }
}

struct Region {
    min: [f32; 2],
    max: [f32; 2],
    order: u32,
    screen_id: u32,
}

impl Region {
    fn contains(&self, [x, y]: [f32; 2]) -> bool {
        (self.min[0]..=self.max[0]).contains(&x) && (self.min[1]..=self.max[1]).contains(&y)
    }
}

pub struct LoadingScreens {
    artworks: HashMap<u32, LoadingScreenArt>,
    regions: HashMap<u32, Vec<Region>>,
}

impl LoadingScreens {
    pub fn read(data_root: &Path) -> Result<Self, String> {
        let db2 = data_root.join("db2/active");
        let mut artworks = HashMap::new();
        read_db2_rows(&db2.join("LoadingScreens.csv"), |row| {
            let artwork = LoadingScreenArt {
                main: row.parse("MainImageFileDataID")?,
                narrow: row.parse("NarrowScreenFileDataID")?,
                wide: row.parse("WideScreenFileDataID")?,
                wide_16_9: row.parse("WideScreen169FileDataID")?,
            };
            artworks.insert(row.parse("ID")?, artwork);
            Ok(())
        })?;
        let mut regions: HashMap<u32, Vec<Region>> = HashMap::new();
        read_db2_rows(&db2.join("MapLoadingScreen.csv"), |row| {
            let region = Region {
                min: [row.parse("Min_0")?, row.parse("Min_1")?],
                max: [row.parse("Max_0")?, row.parse("Max_1")?],
                order: row.parse("OrderIndex")?,
                screen_id: row.parse("LoadingScreenID")?,
            };
            regions.entry(row.parse("MapID")?).or_default().push(region);
            Ok(())
        })?;
        for regions in regions.values_mut() {
            regions.sort_by_key(|region| region.order);
        }
        Ok(Self { artworks, regions })
    }

    pub fn needs_position(&self, map_id: u32) -> bool {
        self.regions.contains_key(&map_id)
    }

    /// An explicit map region takes precedence over the map row; zero names no artwork.
    pub fn for_destination(
        &self,
        map: &MapIdentity,
        position: Option<[f32; 2]>,
    ) -> Result<Option<LoadingScreenArt>, String> {
        let region = self.regions.get(&map.id).and_then(|regions| {
            let position = position?;
            regions.iter().find(|region| region.contains(position))
        });
        let id = region.map_or(map.loading_screen_id, |region| region.screen_id);
        if id == 0 {
            return Ok(None);
        }
        let artwork = self.artworks.get(&id).copied().ok_or_else(|| {
            format!(
                "LoadingScreens.csv: map {} names missing artwork row {id}",
                map.id
            )
        })?;
        Ok(Some(artwork))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_an_authored_legacy_variant_for_each_display_aspect() {
        let art = LoadingScreenArt {
            main: 0,
            narrow: 41,
            wide: 42,
            wide_16_9: 43,
        };
        let aspects = [4.0 / 3.0, 16.0 / 10.0, 16.0 / 9.0, 2560.0 / 1080.0];
        assert_eq!(
            aspects.map(|aspect| art.file_data_id(aspect)),
            [Some(41), Some(42), Some(43), Some(43)]
        );
    }
}
