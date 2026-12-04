//! Bevy-free authored Warband scene records and CSV parsing.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::asset::adt::CHUNK_SIZE;
use crate::csv_util::{header_index, parse_csv_line as parse_csv_fields};

/// Build whose UI atlas and texture kit tables live under `data/db2/`.
const UI_DB2_DIR: &str = "db2/active";

/// WoW Forever build whose local-CASC UI atlas exports live under `data/db2/`.
const FOREVER_UI_DB2_DIR: &str = "db2/1.60.1.70938";

/// Forever's `UiTextureAtlas.UiTextureAtlasSetID` of its `c60` re-skins of Retail atlas names.
const FOREVER_ATLAS_SET: &str = "1";

/// A single warband scene entry (parsed from WarbandScene.csv).
#[derive(Debug, Clone)]
pub struct WarbandSceneEntry {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// WoW world position [X, Y, Z] for the camera.
    pub position: [f32; 3],
    /// WoW world look-at point [X, Y, Z].
    pub look_at: [f32; 3],
    pub map_id: u32,
    pub fov: f32,
    pub texture_kit: u32,
}

/// Character placement slot within a warband scene.
#[derive(Debug, Clone)]
pub struct WarbandScenePlacement {
    pub id: u32,
    pub scene_id: u32,
    pub slot_type: u32,
    /// WoW world position [X, Y, Z].
    pub position: [f32; 3],
    /// Rotation in degrees.
    pub rotation: f32,
    pub slot_id: u32,
}

/// Optional authored overrides for a placement in alternate warband layouts.
#[derive(Debug, Clone)]
pub struct WarbandScenePlacementOption {
    pub placement_id: u32,
    pub layout_key: u32,
    pub position: [f32; 3],
    pub orientation: f32,
    pub scale: f32,
}

#[derive(Debug)]
pub struct WarbandSceneCatalog {
    pub scenes: Vec<WarbandSceneEntry>,
    pub placements: Vec<WarbandScenePlacement>,
    pub placement_options: Vec<WarbandScenePlacementOption>,
}

/// Read original authored rows directly; never substitute an empty catalog on file errors.
pub fn read_authored_catalog(data_root: &Path) -> Result<WarbandSceneCatalog, String> {
    Ok(WarbandSceneCatalog {
        scenes: read_rows(&data_root.join("WarbandScene.csv"), parse_scene_line)?,
        placements: read_rows(
            &data_root.join("WarbandScenePlacement.csv"),
            parse_placement_line,
        )?,
        placement_options: read_rows(
            &data_root.join("WarbandScenePlacementOption.csv"),
            parse_placement_option_line,
        )?,
    })
}

/// A texture FileDataID and the normalized `[left, right, top, bottom]` crop of one atlas member.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtlasArt {
    pub fdid: u32,
    pub tex_coords: [f32; 4],
}

/// Campsite card art per `UiTextureKit` ID in `kits`, as retail draws it: the kit's `KitPrefix`
/// (`WarbandSceneInfo.textureKit`) is passed to `SetAtlas`, naming a `UiTextureAtlasElement`
/// (case-insensitive) whose base member (same committed name, not the `-2x` variant) crops its
/// `UiTextureAtlas`. Kits without a prefix or atlas element are absent from the result.
pub fn read_texture_kit_art(
    data_root: &Path,
    kits: &[u32],
) -> Result<HashMap<u32, AtlasArt>, String> {
    let dir = data_root.join(UI_DB2_DIR);
    let prefixes: HashMap<u32, String> =
        read_columns(&dir.join("UiTextureKit.csv"), &["ID", "KitPrefix"])?
            .into_iter()
            .map(|row| {
                Ok((
                    crate::csv_util::parse_field(&row, 0)?,
                    row[1].to_ascii_lowercase(),
                ))
            })
            .collect::<Result<HashMap<u32, String>, String>>()?
            .into_iter()
            .filter(|(id, _)| kits.contains(id))
            .collect();
    let wanted: HashSet<&str> = prefixes.values().map(String::as_str).collect();
    let elements: HashMap<String, u32> =
        read_columns(&dir.join("UiTextureAtlasElement.csv"), &["Name", "ID"])?
            .into_iter()
            .map(|row| (row[0].to_ascii_lowercase(), row))
            .filter(|(name, _)| wanted.contains(name.as_str()))
            .map(|(name, row)| Ok((name, crate::csv_util::parse_field(&row, 1)?)))
            .collect::<Result<_, String>>()?;
    let members = read_base_members(&dir, &elements)?;
    Ok(prefixes
        .into_iter()
        .filter_map(|(kit, prefix)| Some((kit, *members.get(elements.get(&prefix)?)?)))
        .collect())
}

/// The art each named `UiTextureAtlasElement` (case-insensitive) draws at UI scale 1, as
/// `SetAtlas(name)` crops it: the member of the same name, else the element's smallest
/// member (`-1x` rather than `-2x`). An unknown name is an error.
pub fn read_atlas_art(
    data_root: &Path,
    names: &[&str],
) -> Result<HashMap<String, AtlasArt>, String> {
    read_atlas_art_in(&data_root.join(UI_DB2_DIR), names, None)
}

/// The art each named Retail `UiTextureAtlasElement` draws under WoW Forever's skin: as
/// [`read_atlas_art`], over only the members on `UiTextureAtlasSetID` 1 atlases, whose
/// committed names add `-c60` (so the smallest, `-c60` rather than `-c60-2x`, wins).
/// A name without a set-1 member is an error.
pub fn read_forever_atlas_art(
    data_root: &Path,
    names: &[&str],
) -> Result<HashMap<String, AtlasArt>, String> {
    let dir = data_root.join(FOREVER_UI_DB2_DIR);
    let set_atlases: HashSet<u32> = read_columns(
        &dir.join("UiTextureAtlas.csv"),
        &["ID", "UiTextureAtlasSetID"],
    )?
    .into_iter()
    .filter(|row| row[1] == FOREVER_ATLAS_SET)
    .map(|row| crate::csv_util::parse_field(&row, 0))
    .collect::<Result<_, _>>()?;
    read_atlas_art_in(&dir, names, Some(&set_atlases))
}

/// [`read_atlas_art`] over the tables in `dir`, considering only members of `atlas_set`
/// atlases when given.
fn read_atlas_art_in(
    dir: &Path,
    names: &[&str],
    atlas_set: Option<&HashSet<u32>>,
) -> Result<HashMap<String, AtlasArt>, String> {
    let wanted: HashSet<String> = names.iter().map(|name| name.to_ascii_lowercase()).collect();
    let elements: HashMap<u32, String> =
        read_columns(&dir.join("UiTextureAtlasElement.csv"), &["Name", "ID"])?
            .into_iter()
            .filter(|row| wanted.contains(&row[0].to_ascii_lowercase()))
            .map(|row| {
                Ok((
                    crate::csv_util::parse_field(&row, 1)?,
                    row[0].to_ascii_lowercase(),
                ))
            })
            .collect::<Result<_, String>>()?;
    let atlases = read_atlas_sizes(dir)?;
    let columns = [
        "CommittedName",
        "UiTextureAtlasElementID",
        "UiTextureAtlasID",
        "Width",
        "CommittedLeft",
        "CommittedRight",
        "CommittedTop",
        "CommittedBottom",
    ];
    // Per element: (exact name, member width, art) of the best member so far.
    let mut best: HashMap<u32, (bool, u32, AtlasArt)> = HashMap::new();
    for row in read_columns(&dir.join("UiTextureAtlasMember.csv"), &columns)? {
        let parsed = row[1..]
            .iter()
            .map(|field| field.parse::<u32>().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        let [element, atlas, width, left, right, top, bottom] = <[u32; 7]>::try_from(parsed)
            .map_err(|_| "malformed atlas member columns".to_string())?;
        let Some(name) = elements.get(&element) else {
            continue;
        };
        if atlas_set.is_some_and(|set| !set.contains(&atlas)) {
            continue;
        }
        let exact = row[0].eq_ignore_ascii_case(name);
        let art = member_art(&atlases, atlas, [left, right, top, bottom], &row[0])?;
        let better = best
            .get(&element)
            .is_none_or(|&(best_exact, best_width, _)| {
                (exact, std::cmp::Reverse(width)) > (best_exact, std::cmp::Reverse(best_width))
            });
        if better {
            best.insert(element, (exact, width, art));
        }
    }
    let by_name: HashMap<&String, AtlasArt> = elements
        .iter()
        .filter_map(|(element, name)| Some((name, best.get(element)?.2)))
        .collect();
    names
        .iter()
        .map(|name| {
            let key = name.to_ascii_lowercase();
            let art = by_name
                .get(&key)
                .copied()
                .ok_or_else(|| format!("no UiTextureAtlas member for atlas {name}"))?;
            Ok((key, art))
        })
        .collect()
}

/// `UiTextureAtlas` ID to its texture FileDataID, width and height.
fn read_atlas_sizes(dir: &Path) -> Result<HashMap<u32, [u32; 3]>, String> {
    Ok(read_columns(
        &dir.join("UiTextureAtlas.csv"),
        &["ID", "FileDataID", "AtlasWidth", "AtlasHeight"],
    )?
    .into_iter()
    .map(|row| {
        Ok((
            crate::csv_util::parse_field(&row, 0)?,
            [
                crate::csv_util::parse_field(&row, 1)?,
                crate::csv_util::parse_field(&row, 2)?,
                crate::csv_util::parse_field(&row, 3)?,
            ],
        ))
    })
    .collect::<Result<_, String>>()?)
}

/// A member's `[left, right, top, bottom]` pixels normalized by its atlas size.
fn member_art(
    atlases: &HashMap<u32, [u32; 3]>,
    atlas: u32,
    [left, right, top, bottom]: [u32; 4],
    member: &str,
) -> Result<AtlasArt, String> {
    let [fdid, width, height] = *atlases
        .get(&atlas)
        .ok_or_else(|| format!("UiTextureAtlasMember {member} names missing atlas {atlas}"))?;
    let (width, height) = (width as f32, height as f32);
    Ok(AtlasArt {
        fdid,
        tex_coords: [
            left as f32 / width,
            right as f32 / width,
            top as f32 / height,
            bottom as f32 / height,
        ],
    })
}

/// Base-member art keyed by atlas element ID for the named `elements`.
fn read_base_members(
    dir: &Path,
    elements: &HashMap<String, u32>,
) -> Result<HashMap<u32, AtlasArt>, String> {
    let atlases = read_atlas_sizes(dir)?;
    let columns = [
        "CommittedName",
        "UiTextureAtlasElementID",
        "UiTextureAtlasID",
        "CommittedLeft",
        "CommittedRight",
        "CommittedTop",
        "CommittedBottom",
    ];
    let mut members = HashMap::new();
    for row in read_columns(&dir.join("UiTextureAtlasMember.csv"), &columns)? {
        let Some(&element) = elements.get(&row[0].to_ascii_lowercase()) else {
            continue;
        };
        let parsed = row[1..]
            .iter()
            .map(|field| field.parse::<u32>().map_err(|error| error.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        let [member_element, atlas, left, right, top, bottom] = <[u32; 6]>::try_from(parsed)
            .map_err(|_| "malformed atlas member columns".to_string())?;
        if member_element != element {
            continue;
        }
        let art = member_art(&atlases, atlas, [left, right, top, bottom], &row[0])?;
        members.insert(element, art);
    }
    Ok(members)
}

/// The named `columns` of every data row of CSV `path`, in the given order.
fn read_columns(path: &Path, columns: &[&str]) -> Result<Vec<Vec<String>>, String> {
    let contents = crate::csv_util::read_csv_text(path)
        .map_err(|err| format!("read {}: {err}", path.display()))?;
    let mut lines = contents.lines();
    let headers = parse_csv_fields(lines.next().unwrap_or_default());
    let indices = columns
        .iter()
        .map(|column| header_index(&headers, column, path))
        .collect::<Result<Vec<_>, _>>()?;
    lines
        .enumerate()
        .map(|(line, text)| {
            let fields = parse_csv_fields(text);
            columns
                .iter()
                .zip(&indices)
                .map(|(column, &index)| {
                    let value = fields.get(index).ok_or_else(|| {
                        format!("{}:{}: missing {column}", path.display(), line + 2)
                    })?;
                    if !matches!(*column, "Name" | "KitPrefix" | "CommittedName") {
                        value.parse::<u32>().map_err(|error| {
                            format!(
                                "{}:{}: {column}={value:?}: {error}",
                                path.display(),
                                line + 2
                            )
                        })?;
                    }
                    Ok(value.clone())
                })
                .collect()
        })
        .collect()
}

fn read_rows<T>(
    path: &Path,
    parse: fn(&crate::csv_util::Db2Row<'_>) -> Result<Option<T>, String>,
) -> Result<Vec<T>, String> {
    let mut rows = Vec::new();
    crate::csv_util::read_retail_alias_rows(path, |row| {
        if let Some(value) = parse(row)? {
            rows.push(value);
        }
        Ok(())
    })?;
    Ok(rows)
}

impl WarbandSceneEntry {
    /// Compute the ADT tile coordinates for this scene's camera position.
    pub fn tile_coords(&self) -> (u32, u32) {
        // WarbandScene camera positions use standard WoW world axes for transforms,
        // but ADT filenames still map tile row from world Y and tile column from world X.
        let tile_size = CHUNK_SIZE * 16.0;
        let center = 32.0 * tile_size;
        let row = ((center - self.position[1]) / tile_size).floor() as i32;
        let col = ((center - self.position[0]) / tile_size).floor() as i32;
        (row.clamp(0, 63) as u32, col.clamp(0, 63) as u32)
    }

    /// Map name for listfile lookup (warband maps use numeric names).
    pub fn map_name(&self) -> String {
        self.map_id.to_string()
    }
}

impl WarbandScenePlacement {
    pub fn is_character_slot(&self) -> bool {
        self.slot_type == 0
    }
}

fn parse_scene_line(
    row: &crate::csv_util::Db2Row<'_>,
) -> Result<Option<WarbandSceneEntry>, String> {
    let flags: u32 = row.parse("Flags")?;
    let scene = WarbandSceneEntry {
        id: row.parse("ID")?,
        name: row.field("Name_lang")?.to_string(),
        description: row.field("Description_lang")?.to_string(),
        position: [
            row.parse("Position_0")?,
            row.parse("Position_1")?,
            row.parse("Position_2")?,
        ],
        look_at: [
            row.parse("LookAt_0")?,
            row.parse("LookAt_1")?,
            row.parse("LookAt_2")?,
        ],
        map_id: row.parse("MapID")?,
        fov: row.parse("Fov")?,
        texture_kit: row.parse("TextureKit")?,
    };
    // Authored flags mark test/internal scenes; parse them before intentional filtering.
    Ok((flags & 7 == 0).then_some(scene))
}

fn parse_placement_line(
    row: &crate::csv_util::Db2Row<'_>,
) -> Result<Option<WarbandScenePlacement>, String> {
    Ok(Some(WarbandScenePlacement {
        id: row.parse("ID")?,
        scene_id: row.parse("WarbandSceneID")?,
        slot_type: row.parse("SlotType")?,
        position: [
            row.parse("Position_0")?,
            row.parse("Position_1")?,
            row.parse("Position_2")?,
        ],
        rotation: row.parse("Rotation")?,
        slot_id: row.parse("SlotID")?,
    }))
}

fn parse_placement_option_line(
    row: &crate::csv_util::Db2Row<'_>,
) -> Result<Option<WarbandScenePlacementOption>, String> {
    Ok(Some(WarbandScenePlacementOption {
        placement_id: row.parse("WarbandScenePlacementID")?,
        layout_key: row.parse("LayoutKey")?,
        position: [
            row.parse("Position_0")?,
            row.parse("Position_1")?,
            row.parse("Position_2")?,
        ],
        orientation: row.parse("Orientation")?,
        scale: row.parse("Scale")?,
    }))
}

#[cfg(test)]
mod db2_header_tests {
    use super::*;
    #[test]
    fn db2_header_atlas_rejects_invalid_canonical_row() {
        let fixture = crate::db2_test_support::ExportFixture::copy("UiTextureAtlas", Some("ID"));
        let error = read_atlas_sizes(fixture.0.parent().unwrap()).unwrap_err();
        assert!(error.contains("UiTextureAtlas.csv:2:"), "{error}");
    }

    const EXPECTED_ATLAS_ROWS: usize = 2_826;
    const EXPECTED_SET_ONE_ATLASES: usize = 239;
    const EXPECTED_MEMBER_ROWS: usize = 20_685;
    const EXPECTED_SET_ONE_MEMBERS: usize = 1_961;
    // Atlas4300 is a zero-size sentinel with no members; its CASC BLP is 4x4.
    const EMPTY_SET_ONE_ATLAS_ID: u32 = 4_300;
    const EMPTY_SET_ONE_ATLAS_FDID: u32 = 8_452_068;
    const EMPTY_SET_ONE_ATLAS_DIMENSIONS: [u32; 2] = [0, 0];
    const EMPTY_SET_ONE_BLP_DIMENSIONS: [u32; 2] = [4, 4];
    // 70938's sole SetID 1 member with an empty name and zero committed rectangle.
    const ZERO_AREA_MEMBER_ATLAS_ID: u32 = 4_351;
    const ZERO_AREA_MEMBER_ID: u32 = 44_044;
    const ZERO_AREA_MEMBER_ELEMENT_ID: u32 = 37_860;
    const ZERO_AREA_MEMBER_RECT: [u32; 4] = [0; 4];
    const CASC_GAP_LOG: &str =
        "/home/osso/.worktrees/logs/forever-profession-atlas/casc-atlas-blps-70938.log";

    /// Local 70938 CASC failures: the cited log lines report no archive-index location.
    /// `changed_atlas_rows` separates the requested atlas gaps from unchanged set-one sheets.
    struct SetOneCascGap {
        atlas_id: u32,
        fdid: u32,
        encoding_key: &'static str,
        changed_atlas_rows: bool,
        log_line: usize,
    }

    const SET_ONE_CASC_GAPS: &[SetOneCascGap] = &[
        SetOneCascGap {
            atlas_id: 4114,
            fdid: 8_175_459,
            encoding_key: "4d5620f4eb9fd60d8ceeba371f2e9c48",
            changed_atlas_rows: true,
            log_line: 266,
        },
        SetOneCascGap {
            atlas_id: 4129,
            fdid: 8_198_433,
            encoding_key: "b2dcdd5e8a93dcfd80b00681b4a98836",
            changed_atlas_rows: false,
            log_line: 284,
        },
        SetOneCascGap {
            atlas_id: 4187,
            fdid: 8_260_962,
            encoding_key: "5462f423be7f6ef92c36f6e38aa54c6b",
            changed_atlas_rows: true,
            log_line: 330,
        },
        SetOneCascGap {
            atlas_id: 4214,
            fdid: 8_281_588,
            encoding_key: "8370106c2284e92a268ae6bc69b536c1",
            changed_atlas_rows: false,
            log_line: 358,
        },
        SetOneCascGap {
            atlas_id: 4222,
            fdid: 8_285_995,
            encoding_key: "e544984af4cabc475c884454ec57e688",
            changed_atlas_rows: true,
            log_line: 363,
        },
        SetOneCascGap {
            atlas_id: 4237,
            fdid: 8_344_036,
            encoding_key: "e7d3bd256d4583c3c74b3988f688cd01",
            changed_atlas_rows: false,
            log_line: 368,
        },
        SetOneCascGap {
            atlas_id: 4257,
            fdid: 8_396_515,
            encoding_key: "81e4aa23d83f53364eab2b163d1c71de",
            changed_atlas_rows: false,
            log_line: 383,
        },
        SetOneCascGap {
            atlas_id: 4258,
            fdid: 8_396_517,
            encoding_key: "addb7158050bb19b80803eac76547093",
            changed_atlas_rows: false,
            log_line: 384,
        },
        SetOneCascGap {
            atlas_id: 4299,
            fdid: 8_452_065,
            encoding_key: "03de8aa7c87e8485705119e6f97dc271",
            changed_atlas_rows: false,
            log_line: 428,
        },
        SetOneCascGap {
            atlas_id: 4321,
            fdid: 8_503_321,
            encoding_key: "9c373f434b69915799264a733419c92b",
            changed_atlas_rows: true,
            log_line: 447,
        },
        SetOneCascGap {
            atlas_id: 4334,
            fdid: 8_524_953,
            encoding_key: "50b364660dc57878e4a994aec9ddee03",
            changed_atlas_rows: true,
            log_line: 456,
        },
        SetOneCascGap {
            atlas_id: 4337,
            fdid: 8_526_234,
            encoding_key: "04c97d0675402a3892abbc408a51ce79",
            changed_atlas_rows: true,
            log_line: 459,
        },
    ];

    const PROFESSION_ATLAS: u32 = 4058;
    const PROFESSION_RING_MEMBER: u32 = 39_296;
    const PROFESSION_SHEET_FDID: u32 = 8_164_391;
    const PROFESSION_RING_RECT: [u32; 4] = [94, 158, 51, 115];

    #[derive(Clone, Copy)]
    struct AtlasSheet {
        fdid: u32,
        dimensions: [u32; 2],
    }

    fn read_set_one_atlas_sheets(
        dir: &Path,
        sizes: &HashMap<u32, [u32; 3]>,
    ) -> HashMap<u32, AtlasSheet> {
        let rows = read_columns(
            &dir.join("UiTextureAtlas.csv"),
            &["ID", "UiTextureAtlasSetID"],
        )
        .unwrap();
        assert_eq!(rows.len(), EXPECTED_ATLAS_ROWS);
        let mut sheets = HashMap::new();
        for row in rows {
            if row[1] != FOREVER_ATLAS_SET {
                continue;
            }
            let atlas_id = crate::csv_util::parse_field::<u32>(&row, 0).unwrap();
            let [fdid, width, height] = sizes[&atlas_id];
            if atlas_id == EMPTY_SET_ONE_ATLAS_ID {
                assert_eq!(fdid, EMPTY_SET_ONE_ATLAS_FDID);
                assert_eq!([width, height], EMPTY_SET_ONE_ATLAS_DIMENSIONS);
            } else {
                assert!(
                    width > 0 && height > 0,
                    "atlas {atlas_id} has empty dimensions"
                );
            }
            assert!(
                sheets
                    .insert(
                        atlas_id,
                        AtlasSheet {
                            fdid,
                            dimensions: [width, height],
                        },
                    )
                    .is_none(),
                "duplicate atlas ID {atlas_id}"
            );
        }
        assert_eq!(sheets.len(), EXPECTED_SET_ONE_ATLASES);
        sheets
    }

    fn read_set_one_members(
        dir: &Path,
        sizes: &HashMap<u32, [u32; 3]>,
        sheets: &HashMap<u32, AtlasSheet>,
    ) -> HashMap<u32, Vec<(u32, String, u32, [u32; 4])>> {
        let rows = read_columns(
            &dir.join("UiTextureAtlasMember.csv"),
            &[
                "CommittedName",
                "ID",
                "UiTextureAtlasID",
                "UiTextureAtlasElementID",
                "CommittedLeft",
                "CommittedRight",
                "CommittedTop",
                "CommittedBottom",
            ],
        )
        .unwrap();
        assert_eq!(rows.len(), EXPECTED_MEMBER_ROWS);
        let mut member_ids = HashSet::new();
        let mut members_by_atlas: HashMap<u32, Vec<(u32, String, u32, [u32; 4])>> = HashMap::new();
        let mut set_one_member_count = 0;
        for row in rows {
            let member_id = crate::csv_util::parse_field::<u32>(&row, 1).unwrap();
            assert!(
                member_ids.insert(member_id),
                "duplicate member ID {member_id}"
            );
            let atlas_id = crate::csv_util::parse_field::<u32>(&row, 2).unwrap();
            assert!(
                sizes.contains_key(&atlas_id),
                "member {member_id} has no atlas {atlas_id}"
            );
            if !sheets.contains_key(&atlas_id) {
                continue;
            }
            let element_id = crate::csv_util::parse_field::<u32>(&row, 3).unwrap();
            let rect = row[4..]
                .iter()
                .map(|field| field.parse::<u32>().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            members_by_atlas.entry(atlas_id).or_default().push((
                member_id,
                row[0].clone(),
                element_id,
                rect,
            ));
            set_one_member_count += 1;
        }
        assert_eq!(set_one_member_count, EXPECTED_SET_ONE_MEMBERS);
        members_by_atlas
    }

    fn verify_atlas_members_fit_real_blp(
        data_root: &Path,
        atlas_id: u32,
        sheet: AtlasSheet,
        members: &[(u32, String, u32, [u32; 4])],
    ) -> Option<(u32, u32)> {
        let path = data_root.join(format!("textures/{}.blp", sheet.fdid));
        let gap = SET_ONE_CASC_GAPS
            .iter()
            .find(|gap| gap.atlas_id == atlas_id && gap.fdid == sheet.fdid);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let Some(gap) = gap else {
                    panic!("{}: {error}; no cited local CASC exemption", path.display());
                };
                return Some((gap.atlas_id, gap.fdid));
            }
            Err(error) => panic!("{}: {error}", path.display()),
        };
        let image = crate::blp::decode_rgba(&bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        if atlas_id == EMPTY_SET_ONE_ATLAS_ID {
            assert!(
                members.is_empty(),
                "zero-dimension atlas {atlas_id} must not have member bounds"
            );
            assert_eq!(
                [image.width, image.height],
                EMPTY_SET_ONE_BLP_DIMENSIONS,
                "empty atlas sentinel FDID {}",
                sheet.fdid
            );
            return None;
        }
        assert_eq!(
            [image.width, image.height],
            sheet.dimensions,
            "atlas {atlas_id} FDID {}",
            sheet.fdid
        );
        for (member_id, name, element_id, [left, right, top, bottom]) in members {
            // This exact empty-name, zero-rectangle row is asserted before the bounds loop.
            if *member_id == ZERO_AREA_MEMBER_ID {
                assert_eq!(atlas_id, ZERO_AREA_MEMBER_ATLAS_ID);
                assert_eq!(*element_id, ZERO_AREA_MEMBER_ELEMENT_ID);
                continue;
            }
            assert!(
                *left < *right && *right <= image.width,
                "atlas {atlas_id} member {member_id} {name}: x={left}..{right}"
            );
            assert!(
                *top < *bottom && *bottom <= image.height,
                "atlas {atlas_id} member {member_id} {name}: y={top}..{bottom}"
            );
        }
        None
    }

    /// Checks available Forever set-one BLP bounds and reports local gaps and one zero-area row.
    #[test]
    fn forever_set_one_atlas_members_fit_real_blps() {
        let data_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let dir = data_root.join(FOREVER_UI_DB2_DIR);
        let sizes = read_atlas_sizes(&dir).unwrap();
        assert_eq!(sizes.len(), EXPECTED_ATLAS_ROWS);
        let sheets = read_set_one_atlas_sheets(&dir, &sizes);
        let members = read_set_one_members(&dir, &sizes, &sheets);
        let zero_area_member = members[&ZERO_AREA_MEMBER_ATLAS_ID]
            .iter()
            .find(|(member_id, _, _, _)| *member_id == ZERO_AREA_MEMBER_ID)
            .expect("70938 zero-area member");
        assert!(zero_area_member.1.is_empty());
        assert_eq!(zero_area_member.2, ZERO_AREA_MEMBER_ELEMENT_ID);
        assert_eq!(zero_area_member.3, ZERO_AREA_MEMBER_RECT);
        println!(
            "ZERO_AREA_MEMBER_BOUNDS_EXEMPTION atlas={} member={} element={} committed_name=<empty> rect={:?} source={}",
            ZERO_AREA_MEMBER_ATLAS_ID,
            ZERO_AREA_MEMBER_ID,
            ZERO_AREA_MEMBER_ELEMENT_ID,
            ZERO_AREA_MEMBER_RECT,
            dir.join("UiTextureAtlasMember.csv").display()
        );
        for gap in SET_ONE_CASC_GAPS {
            assert_eq!(
                sheets.get(&gap.atlas_id).map(|sheet| sheet.fdid),
                Some(gap.fdid),
                "CASC gap evidence no longer matches atlas {}",
                gap.atlas_id
            );
        }
        let expected_missing: std::collections::BTreeSet<_> = SET_ONE_CASC_GAPS
            .iter()
            .filter_map(|gap| {
                let path = data_root.join(format!("textures/{}.blp", gap.fdid));
                (!path.is_file()).then_some((gap.atlas_id, gap.fdid))
            })
            .collect();
        for gap in SET_ONE_CASC_GAPS {
            let path = data_root.join(format!("textures/{}.blp", gap.fdid));
            let scope = if gap.changed_atlas_rows {
                "changed-atlas"
            } else {
                "unchanged-atlas"
            };
            let local_status = if path.is_file() {
                "local-bytes-bounds-checked-source-unverified"
            } else {
                "missing-local-path-bounds-exempted"
            };
            println!(
                "CASC_GAP atlas={} fdid={} scope={} status={} encoding_key={} evidence={}:{}",
                gap.atlas_id,
                gap.fdid,
                scope,
                local_status,
                gap.encoding_key,
                CASC_GAP_LOG,
                gap.log_line
            );
        }
        let exemption_list = expected_missing
            .iter()
            .map(|(atlas_id, fdid)| format!("{atlas_id}:{fdid}"))
            .collect::<Vec<_>>()
            .join(",");
        println!(
            "CASC_BOUNDS_EXEMPTIONS count={} atlas_id:fdid=[{}]",
            expected_missing.len(),
            exemption_list
        );
        let bounds_exemptions: std::collections::BTreeSet<_> = sheets
            .iter()
            .filter_map(|(&atlas_id, &sheet)| {
                verify_atlas_members_fit_real_blp(
                    &data_root,
                    atlas_id,
                    sheet,
                    members.get(&atlas_id).map_or(&[], |rows| rows.as_slice()),
                )
            })
            .collect();
        assert_eq!(
            bounds_exemptions, expected_missing,
            "every missing set-one BLP must have a cited local CASC exemption"
        );

        let profession_sheet = sheets[&PROFESSION_ATLAS];
        assert_eq!(profession_sheet.fdid, PROFESSION_SHEET_FDID);
        let ring = members[&PROFESSION_ATLAS]
            .iter()
            .find(|(member_id, _, _, _)| *member_id == PROFESSION_RING_MEMBER)
            .unwrap();
        assert_eq!(ring.1, "profession-ring-frame-c60");
        assert_eq!(ring.3, PROFESSION_RING_RECT);
        let art =
            read_forever_atlas_art(&data_root, &["auctionhouse-itemicon-border-white"]).unwrap();
        let [width, height] = profession_sheet.dimensions;
        assert_eq!(
            art["auctionhouse-itemicon-border-white"],
            AtlasArt {
                fdid: profession_sheet.fdid,
                tex_coords: [
                    PROFESSION_RING_RECT[0] as f32 / width as f32,
                    PROFESSION_RING_RECT[1] as f32 / width as f32,
                    PROFESSION_RING_RECT[2] as f32 / height as f32,
                    PROFESSION_RING_RECT[3] as f32 / height as f32,
                ],
            }
        );
    }
}
