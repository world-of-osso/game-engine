# Client cache import sources

Client cache importers consume the active Retail DB2 catalog at `data/db2/active`. Each CSV has an explicit `receipt-routes.json` entry for its export receipt. Missing or invalid routes fail without reading a base receipt or another CSV.

## What it must do

- Creature display, customization, character texture and outfit link importers read Retail inputs only from the active export. Missing importer sources fail even when root CSVs or usable caches remain. Native helmet visibility rules read `db2/active/HelmetGeosetData.csv`, not the legacy raw DB2.
- For shapeshift forms, first eligible race/class customization materials may fill only all-zero CDI texture slots. Creature-display freshness includes the form/display mapping, requirement CSVs and both customization and character-texture cache receipts.
- Source keys identify the table's export product, build, build key and CSV SHA-256. A different source receipt invalidates a cache even when CSV size and mtime match.
- Active spell and spell-visual caches use the ordered table source keys and the format version. Spell-visual filenames also include the source-key digest.
- Forever inputs stay product-local and require explicit routes. `GAME_ENGINE_CACHE_DIR` separates derived appearance caches by their table source keys, not by directory names. Existing Retail collision precedence and the Skyborne overlay remain unchanged.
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
- `godot/core/src/cache_source_mtime.rs`: mixed-product source keys, same-build CSV revision invalidation, override isolation, missing and wrong-product route refusal, and stable override-relative keys.
- `godot/core/src/outfit_data_tests.rs`: owned item/model/material behavior and concurrent first import.
- `scripts/tests/test_db2_install_export.py`: exact new layout, stable CSV symbols and narrow pallet-array decoding.
- `scripts/tests/test_toy_cast_limit_exports.py`: genuine source cast/group snapshots and layout refusal.
- `godot/network/examples/db2_cache_import.rs`: private regeneration through the same importer implementations used by tools.

## Related

- [Installed-build DB2 contract](db2-follow-install.md)
- [Cache source implementation](../wiki/systems/cache-import-sources.md)
- [Local CASC extraction](../casc-extraction.md)

Canonical publication and world.db content changes belong to the lead.
