# Client cache import sources

Client cache importers consume the authenticated active Retail DB2 export at `data/db2/active`. The publication alias points to a build-version directory with `receipt.json`; no unqualified/root CSV fallback exists.

## What it must do

- Creature display, customization, character texture and outfit link importers read Retail inputs only from the active export. Missing importer sources fail even when root CSVs or usable caches remain. Native helmet visibility rules read `db2/active/HelmetGeosetData.csv`, not the legacy raw DB2.
- For shapeshift forms, first eligible race/class customization materials may fill only all-zero CDI texture slots. Creature-display freshness includes the form/display mapping, requirement CSVs and both customization and character-texture cache receipts.
- Source receipts identify the resolved build-relative directory, invalidating cached results after an active alias swap even when CSV sizes and coarse mtimes match.
- Spell cache keys read the actual source build receipt; visual cache filenames include that build and format version.
- Forever inputs stay product-local. `GAME_ENGINE_CACHE_DIR` namespaces cache files by data-root basename, so same-named Retail-root and Forever-build caches stay separate. Cache-source receipts support override paths outside the data root without recording absolute paths. Existing Retail collision precedence and the Skyborne overlay remain unchanged.
- Importers accept a diagnostic data root and never require canonical cache mutation to verify a new export.
- Native player appearance reads the prebuilt Retail and Forever customization/character-texture caches, without invoking an importer or comparing source mtimes. An absent required cache fails at its exact path. Regenerate the two Forever caches explicitly with `cargo run -p game-engine-tools --bin forever_appearance_cache_import -- <Forever DB2 directory>` before staging or publication.
- Outfit links v6 uses six active gear tables. Native NPC outfit lookups read the prebuilt `cache/outfit_links-v6.sqlite` without checking source mtimes or creating locks. Missing caches fail explicitly. The mixed NPC catalog requires both Retail and Forever component/helmet inputs; a missing Forever overlay file fails rather than silently dropping it. Rebuild through `cargo run -p game-engine-tools --bin outfit_links_cache_import` before staging. Equipped player items retain their separate owned-item/resource path. Server starting items remain `CharacterLoadout` Purpose9 plus TDB adjustments.
- `SpellCastingRequirements` and `AreaGroupMember` exports preserve source region/facing fields and parent-linked membership, count encrypted omissions and reject layout drift before output.

## CSV parsing contract

- [x] Resolve consumed DB2 columns by header name, not export position. Invalid consumed numeric cells and short records fail with table/path and line diagnostics; never substitute zero or drop malformed records.
- [x] Validate rows before intentional scene-flag, product, faction or zero-resource filtering. Keep those authored filters distinct from parse failures.
- [x] Test current canonical exports and malformed copies of those records without modifying canonical data.

## Proof

- `godot/core/tests/cache_import_sources.rs`: actual active-alias patch ordering, explicit root-only rejection, concrete item25/display1542/model148132 without legacy starter inputs.
- `godot/core/src/cache_paths.rs`: `private_override_keeps_same_named_retail_and_forever_caches_separate` asserts distinct paths for the same catalog filename.
- `godot/core/src/cache_source_mtime.rs`: `external_cache_sources_have_stable_relative_keys` asserts stable receipt keys for target-root and data-root cache paths.
- `godot/core/src/outfit_data_tests.rs`: owned item/model/material behavior and concurrent first import.
- `scripts/tests/test_db2_install_export.py`: exact new layout, stable CSV symbols and narrow pallet-array decoding.
- `scripts/tests/test_toy_cast_limit_exports.py`: genuine source cast/group snapshots and layout refusal.
- `godot/network/examples/db2_cache_import.rs`: private regeneration through the same importer implementations used by tools.

## Related

- [Installed-build DB2 contract](db2-follow-install.md)
- [Cache source implementation](../wiki/systems/cache-import-sources.md)
- [Local CASC extraction](../casc-extraction.md)

Canonical publication and world.db content changes belong to the lead.
