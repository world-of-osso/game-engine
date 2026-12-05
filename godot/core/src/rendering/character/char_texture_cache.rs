use crate::cache_source_mtime::{csv_mtime, source_key};
use crate::cache_sqlite::rebuild_unless_fresh;
use rusqlite::Connection;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use crate::char_texture_query_data;
use crate::csv_util::{header_index, parse_csv_line_trimmed as parse_csv_line};
use crate::sqlite_util::is_missing_table_error;

pub(crate) fn cache_path(data_dir: &Path, csv_dir: &Path) -> Result<PathBuf, String> {
    crate::cache_paths::db2_cache_file(
        data_dir,
        csv_dir,
        char_texture_query_data::char_texture_cache_file(),
        &source_paths(csv_dir),
    )
}

fn source_paths(data_dir: &Path) -> [PathBuf; 4] {
    [
        data_dir.join("ChrModelTextureLayer.csv"),
        data_dir.join("CharComponentTextureSections.csv"),
        data_dir.join("CharComponentTextureLayouts.csv"),
        data_dir.join("ChrModelMaterial.csv"),
    ]
}

fn open_reader(path: &Path) -> Result<BufReader<std::fs::File>, String> {
    let file =
        crate::csv_util::open_csv(path).map_err(|err| format!("open {}: {err}", path.display()))?;
    Ok(BufReader::new(file))
}

fn cache_is_fresh(
    conn: &Connection,
    data_dir: &Path,
    csv_paths: &[PathBuf],
) -> Result<bool, String> {
    let mut stmt = match conn.prepare("SELECT source, mtime_secs FROM source_files") {
        Ok(stmt) => stmt,
        Err(err) if is_missing_table_error(&err) => {
            return Ok(false);
        }
        Err(err) => return Err(format!("prepare source_files lookup: {err}")),
    };
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|err| format!("query source_files: {err}"))?;
    let mut recorded = HashMap::new();
    for row in rows {
        let (source, mtime) = row.map_err(|err| format!("read source_files row: {err}"))?;
        recorded.insert(source, mtime);
    }
    if recorded.len() != csv_paths.len() {
        return Ok(false);
    }
    for path in csv_paths {
        let key = source_key(data_dir, path)?;
        if recorded.get(&key).copied() != Some(csv_mtime(path)?) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn record_source_files(
    conn: &Connection,
    data_dir: &Path,
    csv_paths: &[PathBuf],
) -> Result<(), String> {
    let mut insert = conn
        .prepare("INSERT INTO source_files (source, mtime_secs) VALUES (?1, ?2)")
        .map_err(|err| format!("prepare source_files insert: {err}"))?;
    for path in csv_paths {
        insert
            .execute((source_key(data_dir, path)?, csv_mtime(path)?))
            .map_err(|err| format!("insert source_files {}: {err}", path.display()))?;
    }
    Ok(())
}

fn parse_u32(fields: &[String], index: usize) -> Result<u32, String> {
    crate::csv_util::parse_field(fields, index)
}

fn parse_i64(fields: &[String], index: usize) -> Result<i64, String> {
    crate::csv_util::parse_field(fields, index)
}

fn insert_simple_rows<T, F>(
    conn: &Connection,
    sql: &str,
    path: &Path,
    mut row_builder: F,
) -> Result<(), String>
where
    T: rusqlite::Params,
    F: FnMut(&[String], &[String], &Path) -> Result<T, String>,
{
    let mut reader = open_reader(path)?;
    let mut header = String::new();
    reader
        .read_line(&mut header)
        .map_err(|err| format!("read {} header: {err}", path.display()))?;
    let headers = parse_csv_line(header.trim_end_matches(['\r', '\n']));
    let mut insert = conn
        .prepare(sql)
        .map_err(|err| format!("prepare insert for {}: {err}", path.display()))?;
    let mut line = String::new();
    let mut line_number = 1;
    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|err| format!("read {} row: {err}", path.display()))?
            == 0
        {
            break;
        }
        line_number += 1;
        let fields = parse_csv_line(line.trim_end_matches(['\r', '\n']));
        let params = row_builder(&headers, &fields, path)
            .map_err(|error| format!("{}:{line_number}: {error}", path.display()))?;
        insert
            .execute(params)
            .map_err(|err| format!("insert row for {}: {err}", path.display()))?;
    }
    Ok(())
}

fn build_cache(conn: &Connection, data_dir: &Path, csv_paths: &[PathBuf]) -> Result<(), String> {
    init_cache_schema(conn)?;
    record_source_files(conn, data_dir, csv_paths)?;
    populate_layers(conn, &csv_paths[0])?;
    populate_sections(conn, &csv_paths[1])?;
    populate_layouts(conn, &csv_paths[2])?;
    populate_model_materials(conn, &csv_paths[3])?;
    conn.execute_batch("COMMIT;")
        .map_err(|err| format!("commit char texture cache: {err}"))
}

fn init_cache_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "BEGIN;
         DROP TABLE IF EXISTS source_files;
         DROP TABLE IF EXISTS layers;
         DROP TABLE IF EXISTS sections;
         DROP TABLE IF EXISTS layouts;
         DROP TABLE IF EXISTS model_materials;
         CREATE TABLE source_files (source TEXT PRIMARY KEY, mtime_secs INTEGER NOT NULL);
         CREATE TABLE layers (
             texture_type INTEGER NOT NULL,
             layer INTEGER NOT NULL,
             blend_mode INTEGER NOT NULL,
             section_bitmask INTEGER NOT NULL,
             target_id INTEGER NOT NULL,
             layout_id INTEGER NOT NULL
         );
         CREATE TABLE sections (
             layout_id INTEGER NOT NULL,
             section_type INTEGER NOT NULL,
             x INTEGER NOT NULL,
             y INTEGER NOT NULL,
             width INTEGER NOT NULL,
             height INTEGER NOT NULL,
             PRIMARY KEY (layout_id, section_type)
         );
         CREATE TABLE layouts (
             id INTEGER PRIMARY KEY,
             width INTEGER NOT NULL,
             height INTEGER NOT NULL
         );
         CREATE TABLE model_materials (
             layout_id INTEGER NOT NULL,
             texture_type INTEGER NOT NULL,
             width INTEGER NOT NULL,
             height INTEGER NOT NULL,
             PRIMARY KEY (layout_id, texture_type)
         );",
    )
    .map_err(|err| format!("init char texture cache: {err}"))
}

fn populate_layers(conn: &Connection, path: &Path) -> Result<(), String> {
    insert_simple_rows(
        conn,
        "INSERT INTO layers (texture_type, layer, blend_mode, section_bitmask, target_id, layout_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        path,
        |headers, fields, path| {
            Ok((
                parse_u32(fields, header_index(headers, "TextureType", path)?)?,
                parse_u32(fields, header_index(headers, "Layer", path)?)?,
                parse_u32(fields, header_index(headers, "BlendMode", path)?)?,
                parse_i64(
                    fields,
                    header_index(headers, "TextureSectionTypeBitMask", path)?,
                )?,
                parse_u32(
                    fields,
                    header_index(headers, "ChrModelTextureTargetID_0", path)?,
                )? as u16,
                parse_u32(
                    fields,
                    header_index(headers, "CharComponentTextureLayoutsID", path)?,
                )?,
            ))
        },
    )
}

fn populate_sections(conn: &Connection, path: &Path) -> Result<(), String> {
    insert_simple_rows(
        conn,
        "INSERT INTO sections (layout_id, section_type, x, y, width, height) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        path,
        |headers, fields, path| {
            Ok((
                parse_u32(
                    fields,
                    header_index(headers, "CharComponentTextureLayoutID", path)?,
                )?,
                parse_u32(fields, header_index(headers, "SectionType", path)?)?,
                parse_u32(fields, header_index(headers, "X", path)?)?,
                parse_u32(fields, header_index(headers, "Y", path)?)?,
                parse_u32(fields, header_index(headers, "Width", path)?)?,
                parse_u32(fields, header_index(headers, "Height", path)?)?,
            ))
        },
    )
}

fn populate_layouts(conn: &Connection, path: &Path) -> Result<(), String> {
    insert_simple_rows(
        conn,
        "INSERT INTO layouts (id, width, height) VALUES (?1, ?2, ?3)",
        path,
        |headers, fields, path| {
            Ok((
                parse_u32(fields, header_index(headers, "ID", path)?)?,
                parse_u32(fields, header_index(headers, "Width", path)?)?,
                parse_u32(fields, header_index(headers, "Height", path)?)?,
            ))
        },
    )
}

/// ChrModelMaterial: the canvas size of each (layout, M2 texture type).
fn populate_model_materials(conn: &Connection, path: &Path) -> Result<(), String> {
    insert_simple_rows(
        conn,
        "INSERT OR REPLACE INTO model_materials (layout_id, texture_type, width, height) VALUES (?1, ?2, ?3, ?4)",
        path,
        |headers, fields, path| {
            Ok((
                parse_u32(
                    fields,
                    header_index(headers, "CharComponentTextureLayoutsID", path)?,
                )?,
                parse_u32(fields, header_index(headers, "TextureType", path)?)?,
                parse_u32(fields, header_index(headers, "Width", path)?)?,
                parse_u32(fields, header_index(headers, "Height", path)?)?,
            ))
        },
    )
}

/// Builds `<data_dir>/cache/char_texture-v<N>.sqlite` from the pinned Retail DB2 export,
/// reusing it when its recorded sources are unchanged.
pub fn import_char_texture_cache(data_dir: &Path) -> Result<PathBuf, String> {
    let csv_dir = data_dir.join(crate::player_model_data::RETAIL_DB2_DIR);
    import_texture_sources(data_dir, &csv_dir)
}

/// Import only the explicitly selected Forever product's texture catalog.
pub fn import_forever_char_texture_cache(data_dir: &Path) -> Result<PathBuf, String> {
    import_texture_sources(data_dir, data_dir)
}

fn import_texture_sources(data_dir: &Path, csv_dir: &Path) -> Result<PathBuf, String> {
    let cache_path = cache_path(data_dir, csv_dir)?;
    let csv_paths = source_paths(csv_dir);
    for path in &csv_paths {
        csv_mtime(path)?;
    }
    rebuild_unless_fresh(
        &cache_path,
        |conn| cache_is_fresh(conn, data_dir, &csv_paths),
        |conn| build_cache(conn, data_dir, &csv_paths),
    )?;
    Ok(cache_path)
}

#[cfg(test)]
mod tests {
    use super::import_char_texture_cache;
    use crate::cache_sqlite::open_read_only;
    use std::path::{Path, PathBuf};

    /// A data root whose texture CSVs link to the real ones, with its own `cache/`.
    fn linked_source_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("char-texture-{name}-{}", std::process::id()));
        if root.exists() {
            std::fs::remove_dir_all(&root).unwrap();
        }
        let retail = root.join(crate::player_model_data::RETAIL_DB2_DIR);
        std::fs::create_dir_all(&retail).unwrap();
        for source in
            super::source_paths(&Path::new("data").join(crate::player_model_data::RETAIL_DB2_DIR))
        {
            std::os::unix::fs::symlink(
                source.canonicalize().unwrap(),
                retail.join(source.file_name().unwrap()),
            )
            .unwrap();
        }
        crate::routed_db2_fixture::write_routes(&root, &retail, "wow", "12.1.5.70448");
        root
    }

    #[test]
    fn concurrent_imports_of_a_missing_cache_all_succeed() {
        const IMPORTERS: usize = 8;
        let root = linked_source_root("concurrent");
        let barrier = std::sync::Barrier::new(IMPORTERS);
        let results = std::thread::scope(|scope| {
            let workers = (0..IMPORTERS)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        import_char_texture_cache(&root)
                    })
                })
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect::<Vec<_>>()
        });
        for result in results {
            result.expect("every concurrent importer must succeed");
        }
        let conn = open_read_only(&import_char_texture_cache(&root).unwrap()).unwrap();
        let (layers, _, layouts) =
            crate::char_texture_query_data::query_char_texture_data(&conn).unwrap();
        assert!(!layers.is_empty());
        assert!(!layouts.is_empty());
        drop(conn);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn concurrent_imports_of_a_stale_cache_rebuild_it_once() {
        use std::os::unix::fs::MetadataExt;
        const IMPORTERS: usize = 8;
        let root = linked_source_root("stale-concurrent");
        let cache = import_char_texture_cache(&root).unwrap();
        rusqlite::Connection::open(&cache)
            .unwrap()
            .execute("UPDATE source_files SET mtime_secs = 0", [])
            .unwrap();
        let identity = |path: &Path| {
            let meta = std::fs::metadata(path).unwrap();
            (meta.ino(), meta.modified().unwrap())
        };
        let stale = identity(&cache);
        let builds_before = crate::cache_sqlite::staged_builds(&cache);
        // Every importer finds the cache stale before any of them rebuilds it.
        crate::cache_sqlite::hold_stale_observers(&cache, IMPORTERS);
        let seen = std::thread::scope(|scope| {
            let workers = (0..IMPORTERS)
                .map(|_| scope.spawn(|| identity(&import_char_texture_cache(&root).unwrap())))
                .collect::<Vec<_>>();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect::<Vec<_>>()
        });
        crate::cache_sqlite::release_stale_observers(&cache);
        let rebuilt = identity(&cache);
        assert_ne!(rebuilt, stale, "the stale cache must be rebuilt");
        assert_eq!(
            seen,
            vec![rebuilt; IMPORTERS],
            "every importer must return the one rebuilt cache"
        );
        assert_eq!(
            crate::cache_sqlite::staged_builds(&cache) - builds_before,
            1,
            "concurrent importers must rebuild a stale cache exactly once"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn equivalent_data_root_spelling_reuses_the_cache() {
        let root = linked_source_root("alias");
        let cache = import_char_texture_cache(&root).unwrap();
        let conn = rusqlite::Connection::open(&cache).unwrap();
        conn.execute("DELETE FROM layouts", []).unwrap();
        drop(conn);
        let alias = root.join("..").join(root.file_name().unwrap());
        import_char_texture_cache(&alias).unwrap();
        let conn = open_read_only(&cache).unwrap();
        let layouts: i64 = conn
            .query_row("SELECT COUNT(*) FROM layouts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            layouts, 0,
            "an equivalent data root must not rebuild the cache"
        );
        drop(conn);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn query_char_texture_data_reads_sorted_layers_and_keyed_regions() {
        let conn = rusqlite::Connection::open_in_memory().expect("open in-memory cache");
        conn.execute_batch(
            "CREATE TABLE layers (texture_type INTEGER, layer INTEGER, blend_mode INTEGER, section_bitmask INTEGER, target_id INTEGER, layout_id INTEGER);
             CREATE TABLE sections (layout_id INTEGER, section_type INTEGER, x INTEGER, y INTEGER, width INTEGER, height INTEGER);
             CREATE TABLE layouts (id INTEGER, width INTEGER, height INTEGER);
             INSERT INTO layers VALUES (6, 2, 1, 8, 42, 3), (1, 5, 0, 2, 7, 2), (1, 1, 0, 4, 9, 2);
             INSERT INTO sections VALUES (3, 6, 5, 10, 20, 25), (2, 4, 11, 12, 13, 14);
             INSERT INTO layouts VALUES (3, 512, 256), (2, 1024, 512);",
        )
        .expect("seed texture cache");

        let (layers, sections, layouts) =
            crate::char_texture_query_data::query_char_texture_data(&conn).expect("query cache");
        let layer_keys: Vec<_> = layers
            .iter()
            .map(|layer| (layer.layout_id, layer.texture_type, layer.layer))
            .collect();
        assert_eq!(layer_keys, [(2, 1, 1), (2, 1, 5), (3, 6, 2)]);
        assert_eq!(layers[0].section_bitmask, 4);
        assert_eq!(layers[2].target_id, 42);
        assert_eq!(sections[&(3, 6)].x, 5);
        assert_eq!(sections[&(2, 4)].height, 14);
        assert_eq!(layouts[&2].width, 1024);
        assert_eq!(layouts[&3].height, 256);
    }

    #[test]
    fn char_texture_data_loads_from_imported_cache() {
        let cache =
            import_char_texture_cache(Path::new("data")).expect("import char texture cache");
        let conn = open_read_only(&cache).expect("open char texture cache");
        let (layers, sections, layouts) =
            crate::char_texture_query_data::query_char_texture_data(&conn)
                .expect("load char texture cache");
        assert!(!layers.is_empty());
        assert!(!sections.is_empty());
        assert!(!layouts.is_empty());
    }

    #[test]
    fn char_texture_cache_import_reuses_fresh_cache() {
        let cache_path =
            import_char_texture_cache(Path::new("data")).expect("import char texture cache");
        let before = std::fs::metadata(&cache_path)
            .expect("stat char texture cache")
            .modified()
            .expect("char texture cache mtime");
        let reused_path =
            import_char_texture_cache(Path::new("data")).expect("reuse char texture cache");
        let after = std::fs::metadata(&reused_path)
            .expect("stat reused char texture cache")
            .modified()
            .expect("reused char texture cache mtime");
        assert_eq!(cache_path, reused_path);
        assert_eq!(before, after);
    }
}

#[cfg(test)]
mod db2_header_tests {
    use super::*;
    #[test]
    fn db2_header_texture_rejects_invalid_canonical_row() {
        let fixture =
            crate::db2_test_support::ExportFixture::copy("CharComponentTextureLayouts", Some("ID"));
        let conn = Connection::open_in_memory().unwrap();
        init_cache_schema(&conn).unwrap();
        let error = populate_layouts(&conn, &fixture.0).unwrap_err();
        assert!(
            error.contains("CharComponentTextureLayouts.csv:2:"),
            "{error}"
        );
    }
    #[test]
    fn db2_header_texture_imports_every_canonical_layout() {
        let fixture =
            crate::db2_test_support::ExportFixture::copy("CharComponentTextureLayouts", None);
        let conn = Connection::open_in_memory().unwrap();
        init_cache_schema(&conn).unwrap();
        populate_layouts(&conn, &fixture.0).unwrap();
        let count: usize = conn
            .query_row("SELECT COUNT(*) FROM layouts", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            count,
            std::fs::read_to_string(&fixture.0).unwrap().lines().count() - 1
        );
    }
}

#[cfg(test)]
mod db2_canonical_tests {
    use super::*;
    #[test]
    fn db2_header_textures_read_all_installed_tables() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db2/active");
        let conn = Connection::open_in_memory().unwrap();
        init_cache_schema(&conn).unwrap();
        for (file, table, populate) in [
            (
                "ChrModelTextureLayer",
                "layers",
                populate_layers as fn(&Connection, &Path) -> Result<(), String>,
            ),
            (
                "CharComponentTextureSections",
                "sections",
                populate_sections,
            ),
            ("CharComponentTextureLayouts", "layouts", populate_layouts),
            (
                "ChrModelMaterial",
                "model_materials",
                populate_model_materials,
            ),
        ] {
            let path = source.join(format!("{file}.csv"));
            populate(&conn, &path).unwrap();
            let count: usize = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            let records =
                crate::csv_util::parse_csv_records(&std::fs::read_to_string(path).unwrap());
            let expected = if file == "ChrModelMaterial" {
                // The catalog keys canvases by (layout, texture type); authored duplicates replace earlier rows.
                let layout = records[0]
                    .iter()
                    .position(|name| name == "CharComponentTextureLayoutsID")
                    .unwrap();
                let kind = records[0]
                    .iter()
                    .position(|name| name == "TextureType")
                    .unwrap();
                records[1..]
                    .iter()
                    .map(|row| (&row[layout], &row[kind]))
                    .collect::<std::collections::HashSet<_>>()
                    .len()
            } else {
                records.len() - 1
            };
            assert_eq!(count, expected, "{file}");
        }
    }
}
