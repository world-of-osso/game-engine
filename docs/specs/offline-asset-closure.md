# Offline asset closure

Offline audit tooling in `scripts/asset_closure.py` computes a content-rooted dependency graph without using an install or CASC. [Usage and boundaries](../wiki/systems/offline-asset-closure.md). Northshire is a proof slice, not the shipped-content limit: the product ships all zones, races and items; a large download is accepted.

## What it must do

- [x] Traverse ADT textures/placements, WMO groups/materials/doodads, and M2 skins/skeletons/external animations/textures to a fixed point; retain all incoming reasons and missing leaves.
- [x] Seed Northshire tiles, a male level-1 Human Warrior, starting kit, local world.db spawn displays and spellbook SpellMisc icons.
- [x] For `items: starting`, match native `NewCharacterKit` selection: use Retail loadouts plus TDB overrides for non-Skyborne races, and Forever70205 loadouts for races 95/96; use the same RaceMask bits as the server. Keep generic bare item IDs unresolved.
- [x] Preserve each starting item's selected source in the world fingerprint, then traverse every source-local ItemDisplayInfo material resource and every TextureFileData variant. RawByteGraph must label unauthenticated ItemModifiedAppearance/ItemAppearance joins as candidate-only.
- [x] Traverse each WMO root and every GFID group; resolve all MOMT texture fields, including MOTX offset zero when it names the first string, and retain texture paths for every group.
- [x] Seed selected maps' authored skybox/celestial models through every Light.LightParamsID slot, LightParams.LightSkyboxID and LightSkybox FDIDs, including maps without terrain tiles; retain positive missing joins and traverse model descendants.
- [x] Seed dynamic game-object templates through GameObjectDisplayInfo.FileDataID: explicit tile/all selectors, unspawned templates in the full superset, native type15 transport WMOs versus other model requests, and selected template identities in the world fingerprint. Receipt-audited dynamic game objects and spellbook icons read native Retail `db2/active/{GameObjectDisplayInfo,SpellMisc}.csv`, never an unrelated metadata-build export.
- [x] Read the native [selector contract](../wiki/systems/offline-asset-closure.md#native-selector-contract) for game-object types and unit voice columns. Refuse to run if the contract is missing or its Rust sources have changed.
- [x] Emit deterministic JSON with FDID/type/path, edges, product/build provenance status, presence, sizes and SHA-256; fingerprint every resolver module, not just the entrypoint.
- [x] Report unknown joins, malformed bytes, missing expansion boundaries and conflicting local aliases instead of silently dropping dependencies.
- [x] Resolve named references with the runtime's persisted-local precedence and surviving SQLite import binding, not largest/minimum FDID heuristics; retain displacement gaps. Prefer declared Map.WdtFileDataID, M2 TXID and ADT MDID over stale names; a present TXID/MDID never falls back to names for zero/short slots. Hash the explicit read-only local-listfile snapshot used by the audit.
- [ ] Select full catalogs through configuration without changing the traversal; label approximate full-scope file/byte estimates separately from proven coverage.
- [x] Auditor model roots require a matching product/FDID/kind receipt; read and validate scoped payloads,never unqualified flat or another product's bytes. Model-owned SFID/SKID/animation/bone/texture dependencies select the unique same-product receipt owner independently of the referring model's build. Retain the owner's build and all incoming product/build-qualified edges; do not request numeric or model-named aliases. Native WMO geometry and materials select each same-product receipt owner independently, including root, groups and textures; a missing chosen owner payload is an error, never a flat substitute. Unindexed WMO requests retain the separate native flat-reader contract, as do flat ADT inputs, and require their own actual flat provenance. `RawByteGraph` is an explicitly named producer/parser discovery helper,not an auditor or missing-receipt fallback.

## Root ownership

- Auditor map roots follow native MapCatalog: Retail `db2/active/Map.csv`,then Forever70205 rows only when neither ID nor ASCII-case-insensitive directory collides. Every selected map seeds its declared WDT. WDT MAIN/MAID selects the configured tiles (all active tiles for `all`) and their eight authored dependency fields; inactive requested tiles are reported, not replaced with named ADTs. A WDT without MAID uses the active tile names. Global WMO and placement/model descendants retain the selected map product.
- The runtime player catalog reads both products' body-chain and requirement tables (including ChrRaces and ChrCustomizationReqChoice), even for a selected Retail player. Record their exact paths and the two prebuilt appearance caches for each product. Runtime does not require importer-only CSVs to rebuild these caches; reproducibility receipts record authenticated source inputs separately.
- Player bodies follow the native source-local ChrRaceXChrModel→ChrModel→CreatureDisplayInfo→CreatureModelData chain. Seed skeleton files from the body M2's SKID chain; native body selection does not request the `ChrModel.SkeletonFileDataID` field as a `.skel`. Only Skyborne95/96,both sexes,use Forever70205 body/customization data; Retail placeholders and Forever rows for other races do not substitute. Forever customization uses its product-local versioned cache; missing mappings/caches remain gaps. Default Skyborne requirements use the authored playable bits32/33. This body policy never selects owned-item source.
- Creature display roots use `cache/creature_display.sqlite` source_product/model/variation rows. Missing source is unresolved,not an inferred global product or a CSV fallback. NPC equipment uses `cache/outfit_links-v6.sqlite` source ownership independently for model and material resource groups.
- Generic owned-item selectors require explicit ItemDefinitionSource,for example `{"id": 2947, "definition_source": "Retail"}` or `Forever70205`; bare IDs,including every ID selected by `items: all`,remain unresolved and must not inherit race or graph product. `items: starting` is separate: mirror `NewCharacterKit` Purpose-9 row selection, RaceMask bits, Forever-build filtering and Retail-only TDB overrides; source new-character items as Retail except races95/96,which use Forever70205. The receipt auditor compares the exact selected `CharacterLoadout` rows and membership rows in world.db to complete authenticated source-local DB2 exports, including row IDs and selection masks; fingerprint those rows and source product. Preserve a gap for missing/refused/mismatched exports or contributing TDB overrides without source proof. This qualifies the bounded root selection, not historical database import provenance. Raw discovery does not authenticate world.db loadout or DB2 appearance-row imports.
- Source cache rows establish request ownership,not authenticated cache-import provenance. Preserve that separate gap unless the Retail player customization or character-texture cache has a byte-identical fresh importer reproduction receipt. `scripts/reproduce_player_cache.py --cache <cache path>` stages the exact complete authenticated build-relative source cohort (13 for customization, four for character textures) in a separate diagnostic data root, records its hashes and the importer binary hash, and refuses a differing rebuild. The audit requires matching cache bytes, exact source cohort, complete authenticated exports and matching active build identity. This proves reproducibility, not the historical import event; other caches remain unqualified.

## Non-model provenance

- Selected flat ADT/WMO/texture/sound bytes qualify only against same-product,FDID,family,path and size/SHA256/content-key matches in the existing `provenance/closure-extract.jsonl` ledger. Scan once for requested identities; preserve matching historical builds instead of last-row precedence. Missing or mismatched receipts remain named gaps. Hash-only UI inventories do not authenticate origin.
- Flat sound receipts accept `wowf` only for `ogg`, `mp3`, `wav` and `audio` kinds. They retain the exact requested product and actual build; this does not add `wowf` model-index eligibility.
- Spell visual sounds use only `sounds/spells/<FDID>.ogg`, including authentic MP3 payloads. A non-Ogg payload at this path qualifies only when the native spell playback decoder accepts those exact bytes as Ogg or MP3 with positive duration and the decoded input digest matches the source receipt. Missing paths and rejected formats remain unresolved; other sound or music paths cannot satisfy this consumer.
- ADT, WMO, WDT and WDL are distinct generic receipt families. Preserve their source builds and build keys. WDL selection requires the declared map WDL path from the shipped listfile index. This does not add physics or model-companion eligibility. Receipt qualification checks source bytes, not parser acceptance.
- Shared native lighting requires the Retail flat stars model FDID130629, its primary SFID, TXID textures and the three planet textures. Only that shared flat stars M2/primary SFID is eligible for generic flat model receipts; other model chains retain the existing receipt-selected namespace. The exact root-level Retail lighting exports must match their active export receipt; the Forever table paths retain their own source product.
- Native flat icon/visual texture requests remain flat; model-owned texture namespaces stay separate. The three native FontString fonts are Retail flat TTF assets at `fonts/FRIZQT__.TTF`, `fonts/ARIALN.ttf` and `fonts/MORPHEUS.TTF`; only matching source receipts for those exact paths qualify them. Numeric filenames do not replace the runtime paths. Do not add generic sound/blob/DB2/font rows to ModelAssetIndex.
- Except for the explicit audit-only selected-row policy below, each selected DB2 CSV must match its export receipt and CSV SHA-256. The stable catalogs `db2/active` and `db2/forever` do not identify a source build. Every Retail and Forever runtime CSV, including an unchanged table, must have an explicit route to its export receipt. Retail root aliases must also declare a route. Python DB2 readers must reject all unrouted CSV names, including undeclared loose root projections and header-only reads. Tools that intentionally consume a versioned historical export must select that exact build and its table receipt, separately from runtime routes. A missing historical receipt is an error, not permission to parse unchecked bytes. The engine and its tools must use one receipt-verifying DB2 CSV open boundary per language. Shared-protocol's server-only direct Rust readers are out of scope until the server's separate DB2 catalog migration; engine callers must inject the verified reader. New export producers may validate decoded in-memory rows before writing their CSVs; receipt construction and audit inventory hashing are not input-reader opens. A reader must check the selected receipt and the CSV SHA-256 before parsing. Missing or invalid indexes, routes, receipts or CSV bytes must fail without an alternate source. Preserve unmodified historical export paths and do not relabel their bytes. Record exact historical raw proofs separately from current content and key-census proofs. Receipt or input drift inside a graph invalidates qualification.

### Selected DB2 row receipt

- [x] For `db2/forever/ChrCustomizationMaterial.csv`, the receipt auditor admits only the listed `(ID, ChrModelTextureTargetID, MaterialResourcesID)` tuples from the authenticated `wow_classic_beta` build `1.60.1.70450` raw FDID 3459652. Each tuple must equal the decoded source row and exactly one runtime CSV row. A missing, differing or unlisted tuple remains unqualified. Do not change the runtime CSV or use the 70205 or Retail receipt as an alternate source.
- [x] For `db2/forever/TextureFileData.csv`, admit only listed `(FileDataID, UsageType, MaterialResourcesID)` tuples from the authenticated Beta 70450 raw FDID 982459. The FileDataID is the inline row key. Each selected resource must include every source variant, and the complete tuple set must match the runtime CSV. A differing, incomplete, ambiguous or unlisted resource remains unresolved; no whole-table or alternate-source admission.
- [x] For missing Forever `CreatureDisplayInfoExtra`, `CreatureDisplayInfoOption` and `ItemDisplayInfoModelMatRes` audit CSVs, allow an explicit selected projection from the named Beta 70450 row receipt, not a generated runtime table or alternate product. `ItemDisplayInfoMaterialRes` must match the existing runtime rows. For these fixed-record DB2s, a retained BLTE envelope may prove selected clear records: verify the full EKey, every compressed chunk hash, decoded extent, and exact encrypted-section ranges. Do not admit encrypted rows or claim a full decoded CKey match. Missing proof remains unresolved.
- [x] For Forever `ModelFileData`, admit only selected Beta 70450 singleton resources whose full tuple matches the runtime row, including all six GeoBox binary32 values. Preserve the existing CSV and refuse changed tuples.
- [x] Record the scoped receipt, source bytes and existing runtime CSV as audit inputs. Selected-row admission must not qualify the whole export or any cache reproduction that requires a complete authenticated export.

### Encrypted DB2 section policy

- [x] `DB2_ENCRYPTED_SECTION_KEY_UNAVAILABLE` qualifies only readable sections when retained DB2 bytes match the pinned source receipt's SHA256, the CSV matches its export hash, and every excluded section is proven encrypted with an identified key absent from the recorded key census. Missing raw bytes, unexplained unreadable rows, unproven encryption or changed hashes keep the table refused. Never flip whole-file `content_authenticated` to true for partial bytes.
- [x] Count encrypted base and copy rows separately. A section can span contiguous chunks for the same unavailable key; there must be no gaps through the copy table. An empty KeyRing field in the authenticated product row requires a census without a ring file. Never synthesize zero-valued rows. Other missing joins remain explicit gaps.
- [x] A readable sparse row with invalid UTF-8 can be excluded only with a separate exact record, field, byte-offset and raw-hash proof. The receipt must distinguish this exclusion from unavailable-key rows. Do not repair the bytes or count the row as encrypted.
- [x] The approved key-availability premise is monotonic: pushed TACT keys accumulate, so absence from the later70529 local key census may establish absence for pinned70448 sections. Hash and disclose the later keyring/external-key census identity without relabelling DB2 bytes; a recovered70448 snapshot may replace it. This is an explicit policy premise, not a decoder-derived guarantee.

## How it works

- [Offline closure audit](../wiki/systems/offline-asset-closure.md).

## Implementation inventory

- `scripts/asset_closure.py` — raw producer/parser graph traversal,manifest and census CLI; the CLI always constructs the receipt-qualified auditor.
- `scripts/closure_receipts.py` — receipt-selected model IO,product/build-qualified graph identities and native flat-reader boundary.
- `scripts/closure_contract.py` — load and check the selector contract from the native test exporter in `godot/rust/src/game_objects.rs`.
- `scripts/closure_root_products.py` — native map/display/NPC resource ownership and explicit source-local owned-item roots.
- `scripts/closure_player_roots.py` — explicit native Skyborne-only player body/customization overlay; source-local body joins avoid the merged NPC display cache.
- `scripts/closure_nonmodel_receipts.py` — actual flat byte receipts and DB2 export provenance; no extraction or index publication.
- `scripts/closure_db2_policy.py` — pinned WDC5 encrypted-section/key-census proof and named unreachable-row exclusions; never whole-file provenance promotion.
- `scripts/closure_seeds.py` — metadata joins and configurable content roots.
- `scripts/closure-northshire.json` — four Northshire ADT tiles and one Human Warrior.
- `scripts/closure-full-catalog.json` — broad catalog selectors; not a completeness certificate.

## Tests asserting this spec

- `scripts/tests/test_asset_closure.py` — concrete raw producer binary chains, WMO GFID-group MOTX offset-zero textures, catalog joins, missing/malformed dependencies, cycles, aliases and census.
- `scripts/tests/test_closure_receipts.py` — actual CLI scoped-only descendants,mixed-product same-FDID roots,independent companion owners across builds,wrong-product/legacy rejection,corrupt payload rejection and independent native WMO root/group/material owner selection, with no fallback after a receipt is selected.
- `scripts/tests/test_closure_root_products.py` — native Retail ID/directory map precedence,sourced display/model/material roots,missing source refusal and source-local owned item isolation; ignored RED fixtures are pushed before implementation.
- `scripts/tests/test_closure_player_sources.py` — four Skyborne pair overlays, unchanged Retail Human, missing Forever mapping/cache refusal, authored requirement bits, and all starting-item texture variants with source identity.
- `scripts/tests/test_closure_nonmodel_receipts.py` — ignored RED-first flat texture/sound product/path/content checks,historical receipt selection,hash-only provenance refusal,native flat icons and authenticated/partial/corrupt/missing DB2 export receipts.
- `scripts/tests/test_closure_db2_policy.py` — ignored RED-first readable rows,per-section exclusion counts,available-key refusal,unproven input rejection and key-census drift.
- `scripts/tests/test_closure_skyboxes.py` — map isolation, all authored lighting slots, skybox7345733/skin7345740, celestial roots, positive missing joins versus zero and tile-free catalog entrypoint.
- `scripts/tests/test_closure_game_objects.py` — observed entry202588/display2690/model200010/skin505852 chain, map/tile selection, transport WMO identity, unspawned roots, named missing rows and selection fingerprint changes.
- `scripts/tests/test_closure_contract.py` and `test_closure_kit_effects.py` — missing or stale native export refusal and unit voice selection.
- `scripts/tests/test_staged_asset_fragment.py` — canonical cross-fragment uniqueness, equal-byte/different-scope ownership, conflicting payload rejection and preserved legacy alias metadata.
- `scripts/tests/test_closure_terrain.py` — repeated MCNK layers, liquid/object joins, global blob, FDIDs versus flags, malformed offsets and not-needed evidence.
- `scripts/tests/test_closure_paths.py` — runtime SQLite displacement, local precedence, explicit FDIDs over names and visible unmapped gaps.
- `scripts/tests/test_closure_kit_effects.py` — concrete beam/texture/emission/barrage descendants, recursive chains, shader-only evidence, missing rows and unknown types.
- `scripts/tests/test_closure_db2_export.py` — local DB2 beam-chain identities, empty tables and isolated reader imports exported by exact-layout schema.
- `scripts/tests/test_closure_emitters.py` — recursive geometry/model cycles, packed texture indices, ribbon arrays and malformed filenames.
- `scripts/tests/test_closure_appearance.py` — authored HD bake selection, zero-bake non-substitution, conditional models, raw choices, NPC item materials and missing Extra rows.
- `scripts/tests/test_closure_wmo_liquid.py` — shared root flags, liquid DB2 descendants, green-lava no-IO, hidden-tile material IO and orphan root boundaries.
- `scripts/tests/test_closure_sound_identity.py`, `test_closure_readonly.py` — real sound headers/unknown bytes and read-transaction closure.
- `scripts/tests/test_closure_extract_rounds.py` — descendant extraction, bounded graph replacement and fixed-point termination excluding recorded failures without falsifying missing summaries.
- `scripts/tests/test_closure_convergence.py` — peer publication exposes new descendants despite zero own files/unchanged missing count; numeric skeleton presence does not satisfy a newly required owner alias.

## Known gaps (current cycle)

Round 4 reached the locally recoverable fixed point on2026-10-10. [Current dataset, residual reasons and proof](../wiki/systems/offline-asset-closure.md#round-4-local-fixed-point--verified-2026-10-10) own counts, input drift, hashes and bounded runtime-index publication. Root-absent dependencies, unreadable metadata, legacy provenance and runtime acceptance remain open; task-only process isolation does not establish production-driver memory acceptance.

- [ ] Legacy extracted files have no authenticated product/actual-build receipts. Hashing proves local bytes, not origin. Manifest identity remains unverified.
- [x] Inspect every ADT MCNK and MH2O instance; resolve MCLY ground effects through GroundEffectTexture/Doodad and liquids through LiquidObject/Type/XTexture, including renderer-global textures. Record inline-only chunks and zero-instance liquids as not-needed with evidence; missing required joins/unknown chunks stay unresolved. Absent optional ground-effect rows are not-needed only when the CSV is present and hashed and the current runtime skips the row before any model request; ignored MPTX/legacy MCLQ chunks are explicitly scoped to current runtime support, not Retail-format completeness.
- [x] Traverse known SpellVisualKitEffect discriminants through pinned local effect tables: attachments, beam chains, emission models, texture blends, decals, screen effects and sound kits. Preserve cycles, missing rows, unknown types and unparsed client-scene script boundaries. Numeric-only effects are scoped to current native file requests, not a claim of full Retail effect rendering.
- [x] Traverse native M2 particle geometry/recursive filenames, packed multitexture indices and ribbon texture-index arrays; preserve malformed arrays and unmapped names. Use the core 272/274 legacy header/stride, not a guessed alternate layout.
- [x] Join extended displays through the [NPC bake selection rule](npc-appearance.md), raw customization element choices/conditional models and NPC item-display materials. Require exactly one nonzero bake color texture (`UsageType=0`) for a nonzero bake material. Resolve legacy unsupported-choice flags through mandatory raw element rows, not an assumed effect type. Missing joins, unknown voice semantics and cache/provenance boundaries remain explicit.
- [x] Collect BFID bone dependencies and identify unlisted sound formats from actual extracted headers. Preserve unknown bytes and malformed identities. Record nonzero PFID physics satellite identities as not needed in the receipt auditor because the native M2 reader does not open `.phys`; raw producer discovery still lists the satellite.
- [x] Resolve WMO MLIQ through owning MOHD flags and MOGP liquid fields using the core liquid-type translation, including shared/late root contexts. Reuse LiquidType/Material/XTexture and renderer-global inputs. Do not mistake the MLIQ MOMT index for a liquid DB2 identity or skip the material request for hidden tiles.
- [x] Map startup closure records both root-level generated music CSV artifacts (`music_zone_links.csv`, `music_manifest.csv`) by exact path, size and SHA256; missing outputs remain explicit. For each selected root ADT, resolve MCNK area ID through the native AreaTable parent walk; seed every extracted zone-music and ambient track associated with the resulting zones. Match native `sound/music` then `music` directory and filename precedence, preserve absent authored payloads as missing, and require exact flat sound receipts. Catalog presence does not authenticate generator inputs, and track closure does not prove footstep, UI kit or spell audio playback.
- [x] Native world entry records the four generated loading-bar PNGs by exact path and hash, the active Retail LoadingScreens and MapLoadingScreen exports, and the selected maps' authored default/region loading artwork. Main image takes precedence over legacy aspect variants; when main is zero, include all nonzero aspect variants at their native numeric BLP paths. Character-select roots include the exact active Retail race/class and texture-kit catalogs, product-local Forever race names, and the three root-level authored Warband scene CSVs; retain source receipts and explicit unverified paths.
- [x] Seed local-player footsteps from the native Retail race/sex, display/model voice, footstep selector, terrain sound and dry/splash kit joins. Conservatively include the MCLY ground effect TerrainTypes and each reached WMO root's native preferred MOMT TerrainType, including native Dirt selection for unassigned effects and the same-selector Dirt fallback for each absent dry/splash lookup. Include each nonzero-frequency Ogg variant at `sounds/<FDID>.ogg`; qualify exact flat receipts. An Ogg reached through a footstep join records `metadata_build` from the authenticated Retail `db2/active/SoundKitEntry.csv` export, not the referring terrain's build or the extracted Ogg's `actual_build`. In the receipt manifest, footstep reasons identify the terrain type; `footstep_surface_sources` lists every referring ADT/WMO by product, build, kind and FDID. Join these two sets by terrain type instead of repeating each audio edge for each referring asset. This establishes file roots, not an exhaustive route/contact playback proof.
- [x] Login startup closure includes the exact named Blizzard logo and input-border BLP paths and the local logo, background and four default-button art variants. Named BLP roots require their own flat source receipt; a numeric texture path cannot satisfy a named file request. Local generated artwork is recorded by hash, not as a CASC export.
- [ ] Full spell selector is a conservative catalog superset; complete server reachability needs content policy.
- [ ] Full character selector includes modeled placeholder races; supported playable-pair policy and customization requirement evaluation remain unresolved.

## Recorded local-gap recheck

Separate opt-in `scripts/recheck_local_asset_gaps.py` consumes a recorded product/FDID/path inventory. It resolves the active build through authenticated local root/encoding metadata and IDX bounds, retries payloads in private staging, rejects unknown-key output, and publishes through the existing atomic no-clobber receipt path. Existing files must remain untouched; conflicts and invalid identities remain visible. It never imports server tables or fetches assets remotely.

`scripts/tests/test_recheck_local_asset_gaps.py` covers real extractor-process publication, unknown-key rejection, and conflicting existing-file preservation.

## Local metadata recovery

- ModelFileData export accepts the pinned Retail `2AE4E788` layout, retaining inline FileDataIDs after the bounding box and authored resource/flags/LOD values. Wrong layouts fail before CSV creation.
- Recovered CSVs use distinct paths selected explicitly by the closure config; existing metadata CSVs and display/customization caches remain untouched. Readable encrypted-table sections do not certify complete metadata or authenticate zero-filled records.

## Recorded legacy-byte authentication

`scripts/verify_legacy_product_assets.py` consumes no-install receipt misses and
checks each legacy candidate against authenticated local product root content keys
selected by required explicit `--build PRODUCT=VERSION` pins. Only an exact byte match for the requested
product publishes scoped bytes and a model-asset-index receipt. Build config,
encoding and root metadata hashes must validate first. Existing asset bytes are
never overwritten; root absence, missing bytes, byte mismatch and scoped conflicts
remain explicit results. A match in another product is diagnostic only, never a
substitution. Asset receipt kinds must match the native index contract: `blp`, `m2`, `wmo`,
`skin`, `skel`, `anim`, `bone`. Unsupported kinds fail fragment preparation,
preflight and publication before any payload or index writes; opaque closure
nodes remain audit evidence rather than native index members.
New staged fragments must dedupe against the canonical base index
and every fragment, then reject remaining duplicate asset identities; raw path repairs
must not create another product/FDID/kind owner. Existing producer alias metadata is not another asset owner: preserved rows can omit build/content-key fields. The runtime and receipt auditor select only the unique asset owner; historical aliases are not required payloads. Publication deduplicates aliases by build namespace and matching bytes. Different content remains a conflict, never a second owner or runtime fallback.
This bounded inventory does not verify
the entire legacy catalog.

`scripts/tests/test_verify_legacy_product_assets.py` covers authenticated local
metadata, corrupt metadata rejection, actual-build pinning, matching publication,
wrong-product/root-absent rejection and preservation of existing bytes.

## Out of scope

Runtime policy/tripwire (P1), product-isolated runtime keys/identity migration (P2), packaging/release enforcement, audio/UI scenario acceptance. The offline graph audit itself still performs no extraction. Neither tool establishes no-install gameplay acceptance.
