//! Bevy-free creature display catalog row and SQLite lookup.

use rusqlite::{Connection, OptionalExtension};

use crate::m2::{ABOVE_CHARACTER_ATTACHMENT, Model};

/// Per-display creature data: M2 model FDID, four texture variations, scale, and DB2 box height.
/// The first three textures bind M2 types 11/12/13; the fourth binds type 5.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CreatureDisplay {
    pub source_product: crate::asset_product::AssetProduct,
    pub model_fdid: u32,
    /// CreatureDisplayInfo.CreatureModelAlpha: 0 transparent, 255 opaque.
    pub model_alpha: u8,
    /// CreatureModelData.CreatureGeosetDataID declares display-selected creature variants.
    pub uses_display_geosets: bool,
    pub skin_fdids: [u32; 4],
    /// CreatureDisplayInfo.CreatureModelScale × CreatureModelData.ModelScale.
    pub scale_milli: u32,
    /// CreatureModelData.GeoBox max Z minus min Z, in model units; None for an unusable box.
    pub model_box_height: Option<f32>,
    /// Additional CreatureDisplayInfo.PetInstanceScale, applied only to battle instances.
    pub pet_instance_scale_milli: u32,
}

/// The ordinary NPC nameplate point, or a vertical offset before the indicated scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NpcNameplateAnchor {
    /// The current world position of M2 attachment 18, not its bind-pose height.
    PlayerName,
    /// Apply the visible model's full scale (display, model and instance).
    ModelHeight(f32),
    /// Apply the object/instance scale, not the display or model scale.
    ObjectHeight(f32),
}

/// Retail 70688 adds 5% to the fallback height, not to the attachment point.
const NAMEPLATE_HEIGHT_FACTOR: f32 = 1.05;

impl CreatureDisplay {
    /// Select the ordinary-NPC source. Retail tests the lookup before reading any box.
    pub fn nameplate_anchor(&self, model: &Model) -> NpcNameplateAnchor {
        let has_player_name = model
            .attachment_lookup
            .get(ABOVE_CHARACTER_ATTACHMENT as usize)
            .and_then(|&index| usize::try_from(index).ok())
            .is_some_and(|index| index < model.attachments.len());
        if has_player_name {
            return NpcNameplateAnchor::PlayerName;
        }
        match self.model_box_height {
            Some(height) => NpcNameplateAnchor::ModelHeight(height * NAMEPLATE_HEIGHT_FACTOR),
            None => NpcNameplateAnchor::ObjectHeight(NAMEPLATE_HEIGHT_FACTOR),
        }
    }
}

/// Read one imported creature display without hiding catalog errors.
pub fn query_display(
    conn: &Connection,
    display_id: u32,
) -> rusqlite::Result<Option<CreatureDisplay>> {
    let mut stmt = conn.prepare(
        "SELECT model_fdid, skin_fdid_0, skin_fdid_1, skin_fdid_2, skin_fdid_3, scale_milli, source_product, pet_instance_scale_milli, uses_display_geosets, model_alpha, model_box_height
         FROM creature_displays WHERE display_id = ?1",
    )?;
    stmt.query_row([display_id], |row| {
        Ok(CreatureDisplay {
            model_fdid: row.get(0)?,
            model_alpha: row.get(9)?,
            uses_display_geosets: row.get(8)?,
            skin_fdids: [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?],
            scale_milli: row.get(5)?,
            source_product: row.get(6)?,
            pet_instance_scale_milli: row.get(7)?,
            model_box_height: row.get(10)?,
        })
    })
    .optional()
}

/// Read a character-form display and apply its first eligible Retail customization
/// materials only when CreatureDisplayInfo has no explicit texture variations.
pub fn query_display_for_form(
    conn: &Connection,
    display_id: u32,
    race: u8,
    class: u8,
) -> rusqlite::Result<Option<CreatureDisplay>> {
    let Some(mut display) = query_display(conn, display_id)? else {
        return Ok(None);
    };
    if display.skin_fdids.iter().all(|fdid| *fdid == 0)
        && let Some(skin_fdids) = query_form_skin_fdids(conn, display_id, race, class)?
    {
        display.skin_fdids = skin_fdids;
    }
    Ok(Some(display))
}

fn query_form_skin_fdids(
    conn: &Connection,
    display_id: u32,
    race: u8,
    class: u8,
) -> rusqlite::Result<Option<[u32; 4]>> {
    conn.prepare(
        "SELECT skin_fdid_0, skin_fdid_1, skin_fdid_2, skin_fdid_3
         FROM form_skin_variants WHERE display_id = ?1 AND race_id = ?2 AND class_id = ?3",
    )?
    .query_row((display_id, race, class), |row| {
        Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?])
    })
    .optional()
}

/// CDI geoset indices are zero-based; M2 variant groups start at100.
/// Declared selection disables unselected ordinary groups1–8; other groups stay
/// unchanged unless the display explicitly selects a variant of that group.
pub fn display_geoset_visible(mesh_part: u16, base_visible: bool, geosets: &[(u16, u16)]) -> bool {
    if !base_visible || mesh_part == 0 {
        return base_visible;
    }
    let group = u32::from(mesh_part) / 100;
    if let Some(&(index, value)) = geosets
        .iter()
        .find(|(index, _)| u32::from(*index) + 1 == group)
    {
        return u32::from(mesh_part) == (u32::from(index) + 1) * 100 + u32::from(value);
    }
    mesh_part >= 900
}

/// The skins a model shows by default: of the displays using `model_fdid`, the one
/// with the most populated texture slots, lowest display ID for ties (import's
/// `preferred_skins` table).
pub fn query_preferred_skins(
    conn: &Connection,
    model_fdid: u32,
) -> rusqlite::Result<Option<[u32; 4]>> {
    conn.prepare(
        "SELECT skin_fdid_0, skin_fdid_1, skin_fdid_2, skin_fdid_3
         FROM preferred_skins WHERE model_fdid = ?1",
    )?
    .query_row([model_fdid], |row| {
        Ok([row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?])
    })
    .optional()
}
