# Test Assets

## Screen-building host setup

Before constructing/synchronizing UI models, fixtures must call `game_engine_ui_model::paths::set_data_root` with the checkout's data root, just as the native host does. This registers both font assets and Retail/Forever atlas tables. Loading a standalone names catalog does not initialize the screen host; warming fonts alone still leaves DB2 atlas lookups unavailable. Keep roster-mapping screen tests runnable in a fresh filtered test process, not dependent on another test's initialization. Missing actual source assets must remain explicit errors, never replacement art.

## Portrait backgrounds

Retail `PortraitFrameTexturedBaseTemplate` intentionally paints the tiled background and top streaks underneath the portrait (`Blizzard_SharedXML/Mainline/SharedUIPanelTemplates.xml:598–613`); `PortraitContainer` has frame level 400 (:551). Do not require their rectangles to exclude the circular mask: that contradicts the authored anchors and can restart the tiled pattern. `npcportraits` checks background paint order; `window_tiling` checks source rectangles and tile axes in both skins.

## Authored character names

Runtime and the selectable-race invariant require receipt-routed `data/db2/active/NameGen.csv` (Retail) and `data/db2/forever/NameGen.csv` (Forever). Do not replace Retail names with the Forever table.

Provision only the names export, without CASC extraction or the full asset importer:

```text
scripts/agent/agent-run skyborn-names python3 scripts/export_forever_names.py --data /syncthing/Sync/Projects/world-of-osso/game-engine/data
```

The exporter reads `forever-1.60.1.70205/skyborne-probe/1122117.db2` and `forever-1.60.1.70205/definitions/NameGen.dbd` beneath `--data`, validates their pinned SHA256 identities and layout/schema, then writes only `db2/1.60.1.70205/NameGen.csv` and `NameGen.provenance.json`. It retains all decoded rows and NameType; runtime filters first names for races 95/96. Provision those two output files into a checkout's data tree if it does not share canonical data. Do not stage data files.

The source hashes/layout and runtime behavior are documented in [Forever authored names](wiki/systems/forever-data.md#authored-skyborne-names). Main must provision the export before running the full `name_catalog` test filter through the desktop/local helper; fixture-only development proof is not asset-provisioned or native UI acceptance.

## Receipt and DB2 export fixtures

The authentic product-collision test requires `DEPOT_GAME_ENGINE_DATA` explicitly set to a data root containing `products/wow/88d5e8ef05ec5a8446cdec93d142d7c6/models/{579120.m2,579121.skin}` and the corresponding `products/wow_classic_beta/84bea4233331e390fda8724c6f91ffa5/models/` pair. It fails clearly when unset; no canonical-path fallback or network extraction occurs. Existing SHA256 pins authenticate the supplied bytes; Blizzard assets are not checked into git.

CLI export tests pass `--definitions` explicitly. `scripts/tests/fixtures/db2-dbd/receipt.json` pins the checked-in WoWDBDefs revision and DBD hashes. For historical DB2 tests without a checked-in definition, set `DB2_TEST_DEFINITIONS` to the pinned WoWDBDefs definitions directory; the exact raw payload layout must exist in the corresponding table definition. Keyed raw fixtures require their extraction-time JSON key-ID list via `DB2_TACT_KEY_CENSUS` (see [CASC DB2 keys](casc-db2-keys.md)). Export summaries report unreadable-record counts separately from emitted rows.

The pinned legacy pet and cooldown-assist fixtures require the original extracted DB2 files under `data/diagnostics/`; current-build raw files are not equivalent. Trading Post uses tracked historical DB2s and DBDs; the authentic catalog test still needs the extraction-time key census. Adventure Guide needs `ADVENTURE_GUIDE_*` input paths. Transmog uses `TRANSMOG_DB2_DIR` for the pinned Retail 12.1.0.69933 raw files. See the [historical Python test input inventory](../scripts/tests/README.md) for exact missing inputs and recovered fixture provenance. Missing inputs fail with the requirement name, not a skip.

## Models and textures

- M2: `data/models/club_1h_torch_a_01.m2` — **textured** item model (FDID 145513 + 198077)
- BLP: `data/textures/145513.blp` + `198077.blp` — torch flame/glow textures
- M2: `data/models/humanmale.m2` + `humanmale00.skin` — legacy character model (minimal hair, 142KB)
- M2: `data/models/humanmale_hd.m2` + `humanmale_hd00.skin` — **HD character model** (FDID 1011653, 11MB, 113 submeshes, full hairstyles)
- M2: `data/models/boar.m2` — creature model (runtime creature skin, no hardcoded BLPs)
- ADT: `data/terrain/azeroth_32_48.adt` — Elwynn Forest terrain tile (FDID 778027, 350KB, 256 MCNK chunks)
- BLP: `~/Projects/wow/Interface/` — 137K UI textures from WoW client (not model textures)
