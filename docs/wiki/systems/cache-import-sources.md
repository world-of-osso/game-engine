# Client cache import sources

Verified: 2026-11-13. Retail cache imports use `db2/12.1.0.69933`, not unversioned CSV copies. The [contract](../../specs/cache-import-sources.md) owns requirements.

## Read-only runtime appearance caches — 2026-12-04

A no-install native player request failed opening the Forever `customization-v6.sqlite.lock` when only the source CSV mtime changed; all source/cache bytes were unchanged. Runtime previously called the Forever importers while loading player customization and texture composition. Both product caches are now prebuilt inputs and runtime reads them directly. The NPC outfit reader likewise opens the prebuilt outfit-links SQLite without source freshness checks or importer calls. Explicit offline regeneration is defined by the [cache import contract](../../specs/cache-import-sources.md). Missing cache files fail rather than rebuild into shipped data. Receipt qualification remains a separate source-identity decision.

## Sources and receipts

Creature displays combine pinned Retail tables with the existing Forever `1.60.1.70205` overlay. Customization and character-texture importers have separate explicit Forever entrypoints; selecting Forever is not a missing-Retail fallback. Runtime race/model requirements, creation backgrounds and owned Retail equipment/resource catalogs select pinned Retail tables while retaining product-local Forever catalogs. Owned equipment does not require `CharStartOutfit`, so it is independent of the outfit-cache workaround.

Freshness compares source paths relative to the data root and source mtimes. Build-qualified keys invalidate old root-source receipts even when timestamps match. Customization additionally records `ChrRaceXChrModel` and `ChrRaces`, which affect imported hair geosets.

Each tool accepts an optional `DATA_DIR`: `cargo run -p game-engine-tools --bin creature_display_cache_import -- <diagnostic-data-root>`. Without an override, output remains `<DATA_DIR>/cache/`. `GAME_ENGINE_CACHE_DIR` stores each data root's cache under a directory named for its basename, so same-named Retail and Forever catalogs do not collide. Cache-source receipts use a path relative to that override, not an absolute checkout path. No canonical cache needs to be touched for regeneration or comparison.

## Export boundary

Missing customization/texture tables were exported from local Retail CASC build `12.1.0.69933`, build key `dcfc90fffd79ba00406ae46f5f657592`, using exact WDC5 layouts in the tracked exporter. New files were added with exclusive creation. The pre-existing three-column `ChrModel.csv` required customization layout/scale/camera columns; the lead explicitly authorized same-build expansion, preserving `ChrModel.csv.pre-cache-import-sources-20261010` and both hashes. Engine player-model and server LOS readers select columns by header name, so the added columns preserve their behavior. Diagnostics and source/layout/hash receipts live under `data/diagnostics/cache-import-sources-2026-10-10/`.

The outfit importer retains its entire existing seven-table root source set as a **WORKAROUND**: `CharStartOutfit` FDID 1237591 is absent from the local Retail root. Retirement condition: obtain an authentic pinned `CharStartOutfit` export, then migrate all seven inputs together. The other missing outfit tables were exported but are not partially mixed into this importer. Regeneration matches canonical outfit-cache row multisets and columns. `ItemDisplayInfoMaterialRes` export drops 177 records whose TACT keys remain unavailable.

Retail `NameGen` layout `3CA45193` is not supported by the existing Forever-only `584300FA` exporter. Its root runtime reader remains unchanged; no legacy CSV was copied into the pinned export. Other root-only runtime tables without pinned counterparts (area/light/warband) likewise remain unchanged.

## Compared regeneration

Diagnostic outputs preserve every table's canonical columns. Creature payloads match exactly (124,673 displays, 3,098 preferred skins, including displays145204/145205 and pet scales); only two Retail source receipts change. Customization adds ChrModel221 `(layout198, scale0, camera0)` and records12 sources instead of10; all other payload tables match. Character textures add layout198 `(1024,1024)` and section11 `(0,0,1024,1024)`; other payloads match. Full column/row-multiset comparisons: `data/diagnostics/cache-import-sources-2026-10-10/cache-comparison.json`.

## Sources

- [Importer contract](../../specs/cache-import-sources.md)
- [Exporter](../../../scripts/export_db2_csv.py)
- [Creature importer](../../../godot/core/src/game/creatures/creature_display_cache.rs)
- [Customization importer](../../../godot/core/src/rendering/character/customization_cache.rs)
- [Texture importer](../../../godot/core/src/rendering/character/char_texture_cache.rs)
- [Outfit workaround](../../../godot/core/src/game/outfit_catalog_db.rs)

## See Also

- [Forever catalogs](forever-data.md)
- [Offline asset closure](offline-asset-closure.md)
