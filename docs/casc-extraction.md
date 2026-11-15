# CASC Asset Extraction

For agent slots, complete [shared data setup](remote-builds.md#shared-worktree-data) before extracting to the `data/` paths below.

## Local WoW Install

Full WoW installation synced from Windows via Syncthing:

```
/syncthing/World of Warcraft/
├── Data/              # CASC storage (archives, indices, config)
│   ├── config/        # Build configs (root/encoding key references)
│   ├── data/          # .idx index files + .data archive files
│   ├── indices/       # CDN index cache
│   ├── wow/           # retail CASC data
│   ├── wow_beta/
│   └── wow_classic/
├── _retail_/          # Game client (exe, Interface, WTF, Fonts)
├── _classic_/
├── _classic_era_/
└── _beta_/
```

**Always extract from local CASC storage. Never use Blizzard CDN.**

## OssoBuild local store (2026-10-08)

Verified: 2026-10-08. `/syncthing/World of Warcraft/` is absent on this host, but `/mnt/c/World of Warcraft/Data/data` holds the actual local indices/archives. The existing `casc-local` discovers this WSL location; `WOW_INSTALL_PATH=/mnt/c/World of Warcraft` selects it explicitly. The successful auction-icon extraction used Retail 12.1.0.69933, build key `dcfc90fffd79ba00406ae46f5f657592`, with 1,926,810 cached resolution entries. See [auction evidence](wiki/systems/auction-house-ui.md#missing-result-icons-2026-10-08).

`data/casc/root.bin`, `encoding.bin`, and the build-key directories under `data/casc/wow/` are resolution metadata (root/encoding/SQLite), not archive storage. They cannot supply file payloads alone. Do not mistake their presence for a usable install, or delete them to repair missing texture files.

## Installed-build following (2026-10-13)

Extraction reads the unique active product row in `.build.info`; `.product.db`
and authored DB2 build pins do not select extraction builds. Retail DB2 CSVs
remain 12.1.0.69933. New provenance records the installed build; existing
published receipts retain their original build. See the
[isolation contract](specs/product-isolated-model-assets.md#installed-build-extraction-decision-2026-10-13).

Resolution tables/state live at
`$ASSET_RESOLVER_CACHE_DIR/casc/<product>/<active-build-key>/schema-2/`.
Default cache root: `~/.cache/asset-resolver`. A changed build automatically
bootstraps a new directory; old `data/casc/root.bin`/`encoding.bin` and other
build directories are never treated as active tables. Keep historical tables,
which authenticated offline receipts may still reference.

### Lead-only canonical regeneration

Wait for Syncthing's `wow-install` folder to become idle/up-to-date. After landing
both `casc-follow-install` branches, run once in canonical asset-resolver:

```sh
/home/osso/Projects/world-of-osso/game-engine/scripts/agent/agent-run casc_follow \
  env WOW_INSTALL_PATH='/syncthing/World of Warcraft' WOW_PRODUCT=wow \
  ASSET_RESOLVER_CACHE_DIR=/home/osso/Projects/world-of-osso/game-engine/data \
  cargo run --locked --manifest-path /home/osso/Projects/world-of-osso/asset-resolver/Cargo.toml --bin casc_refresh
```

This writes `data/casc/wow/<active-build-key>/schema-2/{root.bin,encoding.bin,resolution.sqlite}`,
not the legacy unqualified pair. Use the same `ASSET_RESOLVER_CACHE_DIR` for
runtime/spot checks to reuse this one build. Agent proofs must use a private
cache root/output directory; no agent regenerates canonical tables.

## Local Refresh

When the cached `root.bin` and `encoding.bin` under
`~/.cache/asset-resolver/casc/<product>/<build-key>/schema-2/` drift out of sync with the
synced WoW install, local extraction starts failing with errors like:

```text
Content key not found in local indices
```

Refresh the cache from the local WoW archives, not CDN.

### Refresh From Local CASC

```bash
cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc_refresh
```

This binary:

1. Reads the active retail build from `/syncthing/World of Warcraft/.build.info`
2. Opens the matching local build config under `Data/config/`
3. Reads `encoding.bin` from local CASC archives by the build config's encoding key
4. Resolves the build config's root content key through that fresh encoding file
5. Reads `root.bin` from local CASC archives by the resolved encoding key
6. Writes both files plus resolution SQLite to `~/.cache/asset-resolver/casc/<product>/<build-key>/schema-2/`

### Verify

```bash
# Known-good spot check
cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc-local -- 145513 4219004 4239595 4226685 -o data/textures

# Optional: verify runtime extraction path too (client running, then capture)
cargo run -- --screen charselect
target/debug/game-engine-cli screenshot data/charselect-check.webp
```

If refresh worked, `casc-local` should extract files instead of failing with
content-key lookup errors.

## casc-local (Primary Tool)

Binary in asset-resolver that reads directly from local CASC archives.

```bash
# Extract by FileDataID (saves as {fdid}.{ext} based on listfile)
cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc-local -- <fdid> [fdid2 ...] -o data/models/
cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc-local -- <fdid> -o data/terrain/
cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc-local -- <fdid> -o data/textures/
```

### How It Works

1. Opens local CASC at `/syncthing/World of Warcraft/Data`
2. Loads `.idx` index files (2.1M entries across 197 archives)
3. Loads active-build `~/.cache/asset-resolver/casc/<product>/<build-key>/schema-2/root.bin` + `encoding.bin`, rebuilding absent/stale tables from local archives
4. Resolution chain: FDID → ContentKey (root) → EncodingKey (encoding) → archive location (.idx)
5. Reads + BLTE-decompresses from local `.data` archives
6. Files named by FDID: `{fdid}.m2`, `{fdid}.blp`, etc.

### Prerequisites

Cached `root.bin` and `encoding.bin` must match the local WoW
build. If they do not, run `cargo run --manifest-path ../asset-resolver/Cargo.toml --bin casc_refresh`.

## CASC Lookup Chain

```
FDID (e.g. 189929)
  → Root file: FDID → ContentKey (16 bytes)
  → Encoding file: ContentKey → EncodingKey (16 bytes)
  → Local .idx: EncodingKey (9 bytes truncated) → archive_id + offset + size
  → Local .data: raw BLTE blob → decompress → file bytes
```

Key detail: local `.idx` files use encoding keys truncated to 9 bytes, not content keys. The `Installation::read_file_by_encoding_key()` method handles this correctly.

This matters in code too: `read_file_by_fdid()` is not the correct local
archive path for reliable extraction in this project. The working path is:

```text
FDID -> content key -> encoding key -> read_file_by_encoding_key()
```

## Asset Naming

- Assets stored by FileDataID (FDID): `data/textures/{fdid}.blp`, `data/models/{fdid}.m2`
- FDID↔path mapping: `data/community-listfile.csv` (136MB, semicolon-separated: `FDID;path`)
- Split ADT files share a base FDID: root=778027, _obj0=778028, _tex0=778030 (for azeroth_32_48)

## Libraries

- cascette-rs: `~/Repos/cascette-rs` — Rust CASC implementation
  - `cascette-client-storage` (feature `local-install`): `Installation::open()` + `read_file_by_encoding_key()`
  - `cascette-crypto`: ContentKey, EncodingKey types
  - `cascette-formats`: BLTE decompression
- CASCLib: https://github.com/ladislav-zezula/CascLib — C reference implementation

## Item-model material declarations

Equipment requires `data/ItemDisplayInfoModelMatRes.csv`, not only the two legacy
`ItemDisplayInfo.ModelMaterialResourcesID` columns. Extract FDID **4050937** from local
CASC, then export layout **52510D63**:

```sh
casc-local 4050937 -o data/dbfilesclient
python3 scripts/export_db2_csv.py ItemDisplayInfoModelMatRes data/dbfilesclient/4050937.db2 data/ItemDisplayInfoModelMatRes.csv
```

The catalog loads `(ItemDisplayInfoID, ModelIndex, TextureType, MaterialResourcesID)`
and selects each texture through `TextureFileData`/race-sex component ownership. Native
items cache these BLPs from local CASC and bind each declared M2 type on every sampled
slot. `GAME_ENGINE_EQUIPMENT_TEXTURE_DIAGNOSTICS=1` logs concrete FDIDs per item batch.
Missing declarations/files fail explicitly rather than leaving shader-white uniforms.
The 2026-10-06 export contains 141,252 rows; 129 records remain encrypted/unavailable.
See [Everforged shoulder diagnosis](wiki/investigations/npc-stance-gear.md#everforged-shoulder-materials-2026-10-06).

## Transmog catalogue (Retail12.1.0.69933)

`export_db2_csv.py` accepts the exact local layouts for TransmogSet (1376213),
TransmogSetItem (1376212), TransmogIllusion (3580450), TransmogOutfitEntry
(7320164), TransmogOutfitSlotInfo (7300046), and TransmogOutfitSlotOption
(7299793). Extract locally, then export each table by name. Relationship IDs and
multi-section localized strings are decoded by the maintained exporter; unknown
TACT sections are counted, never replaced with invented rows.

`TRANSMOG_DB2_DIR=<extracted-directory> python3 scripts/tests/test_transmog_db2.py`
checks real set13 membership70594, OutfitEntry2 and illusion3.

## Toy cast-area source tables

Pinned69933 `SpellCastingRequirements` FDID1002166/layout02074290 exports signed spell/facing/reputation fields, unsigned faction/area/vision/focus fields and non-inline IDs. `AreaGroupMember` FDID1093406/layout6746D145 exports AreaID and the relation-sourced AreaGroupID. Use the maintained exporter after local CASC extraction; these exports alone do not implement cast restrictions or admit additional toys. Genuine snapshots under `scripts/tests/fixtures/toy-cast-limits-12.1.0.69933/` retain source hashes/counts. Casting requirements have28152 readable rows and3 encrypted omissions; group membership has27273 readable rows and no omissions. Unknown layouts fail before CSV publication.

## Related Notes

- `docs/casc-db2-keys.md` — difference between WoWDBDefs schema metadata and TACT key sources for encrypted DB2 extraction
- `docs/skybox-authored-lookup.md` — current `Light.csv -> LightParams -> LightSkybox -> FileDataID -> .m2` lookup chain and fallback behavior

## WoW Forever atlas data — verified 2026-11-15

VERIFIED (local `.build.info`): the active `wowf` product build is `1.60.1.70938`, build key
`3627b099867bfde3e37a17cf44f69cdc`. `scripts/import_forever_atlas.py` extracts
`UiTextureAtlas` FDID 897470, `UiTextureAtlasElement` FDID 1989276 and
`UiTextureAtlasMember` FDID 897532 from local CASC only, checks their WDC5 layout hashes,
then writes `data/db2/1.60.1.70938/` and refreshes the set-1 (`c60`) textures. The client and
player bundle use this versioned directory; the importer fails if the installed `wowf` build
is different.

VERIFIED (local CASC DB2 row 39296 and local BLP 8164391): atlas 4058 and the BLP are both
512×128, but `profession-ring-frame-c60` uses `[94,158) × [51,115)` in the active product.
The previous 1.60.1.69913 CSV gave `[119,183) × [51,115)` for that same member. The BLP bytes
match the active local `wowf` CASC extraction (SHA-256
`b324127e4f28c2eb5adea76c5afed29d3677baccae49c3eb1b920cedb54630bc`), so the defect was stale
atlas rows, not a wrong FDID, file version or sheet-size mismatch. The core regression
`forever_profession_atlas_members_fit_the_real_blp` checks every member bound against decoded
BLP dimensions and verifies the crop selected by the runtime atlas lookup.

Historical note: VERIFIED (2026-10-03 local-install check) the installed `wow_classic_beta`
build 1.60.1.70205 lacked a local root. The earlier 1.60.1.69913 exports were retained for
that state; they are not the current atlas source.
