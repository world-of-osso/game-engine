# Whole-world NPC appearance coverage

Verified: 2026-10-11. Canonical world.db was read-only. Runtime proof used private UDP5891, fb_npc_appearance and one client at a time. Canonical data/cache remains untouched by this worker; the lead owns publication after the concurrent player publish finishes.

## Census and root causes

All226650 content spawn rows reference24599 displays through id1/id2/id3 template alternatives and explicit modelid, across hosted and instance maps. Census includes inactive events and zero-weight alternatives, not merely today's selected actors. Displays38043/38961 are absent from both catalogs but have zero weight beside valid38754; they are not runtime-selected appearance misses.

| Boundary | Before | Private after | Proof |
|---|---:|---:|---|
| Outside appearance coverage |13547|21|All-world read-only joins and strict cache merge;19 Forever profiles lack pinned-source Extra/Option/Geoset exports,2 unselected source-absent IDs|
| Root/companion/texture bytes |891 legacy-model and1489 variation-texture display misses; file presence did not prove ownership|No required model/texture/companion receipt/file misses in the display-root census|Authenticated local-CASC root MD5, product/build-qualified files and private index fragments; not a native world sweep|
| Ordinary geosets |1581 display selections ignored|CMD declaration retained; raw selection applied|Native Buzzard1105 parts0/101/102 RED →0/101 GREEN;13 focused core tests|
| Selected server model scale |DisplayScale discarded|Selected row's scale survives spawn and aura61 reconciliation|Unstable Corruption40923/display116569 RED None →GREEN0.45|
| Named actors |4213 hair1029851,4203 model1625963,8570 model123465 and13031 virtual-item texture147868 lacked receipts|Cobrahn,Skum,Onyxia rendered in Modern and Forever|Real replication, source-selected models/materials and inspected1280×720 PNGs; not encounter-mechanics/balance certification|

The old importer limited coverage to selected maps. `import_npc_appearance.py --world-db` now selects every world-reference root and reports source-absent IDs instead of substituting a model. Coverage extension initially failed on13 authentic recovered profiles already present without coverage: equal rows now survive; conflicting rows reject output.

Receipt census must include authored armor **and server virtual items**. The initial body/choice/armor graph missed Lucifron's weapon texture147868. The separate virtual-equipment pass joins exact `(ItemID, AppearanceModID)` through ItemModifiedAppearance and ItemAppearance, matching server selection; unresolved source items remain recorded, never invented.

## Follower shapeshift form display roots (verified: 2026-11-13)

VERIFIED, local active DB2/cache inventory: `SpellShapeshiftForm.csv` has 33 nonzero form rows and 27 distinct display IDs. The current `npc_appearance.sqlite` covers 6 rows (5 distinct IDs), leaving 27 form rows (22 distinct IDs) without coverage. Every distinct form display exists in active `CreatureDisplayInfo.csv` and `creature_display.sqlite`; every one has `ExtendedDisplayInfoID=0`. Missing IDs: 892, 2281, 16031, 26942, 38633, 55287, 64560, 66094, 93949, 114682, 114683, 114684, 114685, 115602, 115603, 115604, 115605, 115606, 115607, 115608, 124522, 139376.

VERIFIED (server-combat test `followers::class_profiles::tests::class_follower_profile_shapeshift_displays_are_inventoried`, all 39 native level-90 profiles): direct learned `MOD_SHAPESHIFT` displays are Balance102 `{115602,115603,115607}`, Feral103/Guardian104/Restoration105 `{115602,115603}`, and Elemental262/Enhancement263/Restoration264 `{55287}`. The other 32 profiles have no direct learned form effect. Active form rows name these displays Bear/Dire Bear, Cat, Moonkin and Ghost Wolf. This is direct known-spell reachability, not every triggered or transient transform.

VERIFIED, 2026-11-13 PROFILE INVENTORY: display115607 appears only in the Balance102 profile inventory. The failed real-queue capture did not record its follower profile at that time; the 2026-11-14 private queue evidence below confirms Balance102.

VERIFIED, importer fix: `import_npc_appearance.py --world-db` now unions every nonzero form display with the world-spawn roots and reports source-absent form IDs separately. It does not substitute displays. `LocalFormDisplayCoverageTests.test_world_import_covers_every_shapeshift_form_display` reads the local form table and verifies coverage output for all 27 distinct displays; the synthetic world-root test also checks Moonkin115607 and Ghost Wolf55287. These tests prove importer selection and ordinary-display coverage, not native rendering.

VERIFIED, PRIVATE MERGE: the selective form import produced coverage rows for all 27 displays. The private merged cache has 30,558 coverage rows versus 30,536 in the base; all base appearance, choice, coverage and geoset rows are exact subsets, with 22 new coverage rows and one geoset row for display124522. SQLite integrity is `ok`; no appearance or choice rows were added. The private client cache is byte-identical to the merge output (SHA-256 `e0e76136c4740ff02e768ec5d0f986bd4adfbf75d983fa77fc9857ad2e7428a1`) and contains coverage row `(115607,0)`; the canonical cache has no 115607 row and remains integrity-clean.

VERIFIED, PRIVATE NATIVE (2026-11-13): a real client LFG request returned Ruby Life Pools with one player and four followers. The private scene export records display115607 with model FDID5154480 (`5154480.m2`), skin FDID5165062 (`5165062.skin`) and scale0.9. After a five-minute disconnected interval, a new client still received `match_found` for Ruby Life Pools with `FormcovTest` and `Follower1`–`Follower4`; its log reports `prepared_result_ok=true visual_attached=true` for display115607. This proves model preparation and attachment for 115607, not all 27 displays. The request used client IPC because UI automation timed out while waiting for hidden `LFDMicroButton`; no automated UI-click success is claimed.

VERIFIED, 2026-11-13 VISUAL LIMIT: `private-client/reconnected-screen.webp` shows a bright white patch in the follower cluster and does not prove final visual fidelity. The separate missing equipment display657078 while preparing display102888 remains outside this form-coverage change. The white-patch status is superseded by the 2026-11-14 root-cause and accepted-crop evidence below.

VERIFIED, PRIVATE ATTEMPT9: Display115607 was requested again, but the visual did not attach. The client extracted skin5165062 under active build `bc493ecb2898766c0f8947a99b4b3d65`, then `read_model_file` tried missing historical receipt build `88d5e8ef05ec5a8446cdec93d142d7c6`; see [the M2 companion-path investigation](m2-product-shadowing.md#m2-companion-paths-after-local-casc-misses-2026-11-13).

VERIFIED, REGRESSION: Commit `8f6c265dd` makes M2 parsing read the path returned by owner-qualified acquisition. The local-CASC stale-owner test passes1/1 and verifies the skin against the active root.

VERIFIED, PRIVATE ATTEMPT14: A DPS Ruby Life Pools queue selected Balance102 and requested display115607. Its M2 texture5165038 was extracted under active build `bc493ecb2898766c0f8947a99b4b3d65`, then read from missing historical build `88d5e8ef05ec5a8446cdec93d142d7c6`; `visual_attached=false`.

VERIFIED, REGRESSION: Commits `663061e5e` and `af5229a99` make the worker decoder and M2 material reader consume the path returned by `cache_required`. The local-CASC stale-owner BLP test passes1/1 and verifies its active-root MD5.

VERIFIED, PRIVATE ATTEMPT85: DPS queue selection `[66,257,62,102]` requested display115607 after the texture fix. Template construction then failed with model5154480 reported not parsed and `visual_attached=false`.

INFERRED, TEMPLATE CACHE CAUSE: the template re-queried the body's M2 path in process-wide `MODELS` although `TemplateSource` still owned the parsed `Arc<CachedModel>`; map changes clear `MODELS`. The exact cache-clear timing is not logged.

VERIFIED, FIX/TEST: commit `93cc4e5b0` uses the retained model for its exact root path. `template_uses_retained_model_when_global_lookup_misses` passes1/1, and the native extension rebuild passes (SHA-256 `71bbae80b3af5841f55fee4eb785c2c01fe9a79e57668a2fc462ec1ee46b1a8a`).

VERIFIED, LIVE/CROP: the reused DPS Ruby Life Pools match selected `[66,257,62,102]`; the display115607 request reports `prepared_result_ok=true visual_attached=true`. The full screenshot and 3× crop are `/syncthing/AgentShared/2026-11-13/follower-forms/ruby-party-attempt87-after-attach.webp` (SHA-256 `441a774678e66f25f7800e26d26d323db6c3ab8c4004002301067dca047f34fc`) and `/syncthing/AgentShared/2026-11-13/follower-forms/ruby-form-115607-attempt87-crop-3x.png` (SHA-256 `96748afacf473c85a8d449b8c390c4158328a60f33622d3dbe386558dc140084`). The crop is source box120×130 scaled3× to360×390.

### Balance102 white rectangle — verified 2026-11-14

VERIFIED, PROFILE: The private server log records follower specs `[66,256,252,102]`; its class profile maps spec102 to Druid class11/race4. The private `form_skin_variants` row `(115607,4,11)` supplies skin textures `[5369274,5369290,5369278,5369285]`.

VERIFIED, LIVE TREE: `Follower4` has one visible Moonkin root, model5154480/skin5165062 at scale0.9, two attached `SpellEffect166605` models, one `SpellEffect166546`, and one hidden `SpellEffect2432816`. Its subtree contains no humanoid body model; the humanoids in the full party frame are separate units.

VERIFIED, MATERIALS: All nonzero texture FIDs resolve in the private cache. Model5154480 has52 skin batches and samples `[5165038,5369274,5369278,5369285,5369290]`. Each SpellEffect166605 instance has batch texture5738842, particle textures2751332/3308414/4329997 and ribbon texture5738842. SpellEffect166546 has two batches using165558. Hidden SpellEffect2432816 has batch textures1093457/1304138/2399701/2399703/2399704 and particle textures1062528/1983759/2446942/1729857.

VERIFIED, ROOT CAUSE: Texture5369285 (`creature/tindralmoonkin/tindralmoonkin_effects_color_5369285.blp`) is DXT5 with zero alpha in all131072 texels. The form model uses it in17 skin batches with raw blend mode4, which maps to `blend_add`; the old decoder made the resolved texture opaque. The rectangle came from those model batches, not a missing texture, billboard particle or incorrect blend mode.

VERIFIED, FIX/TEST: Commit `0e7e6a5f3` preserves authored DXT3/DXT5 alpha. The targeted CPU/GPU test passes1/1 for real assets464043 and5369285; the post-fix native extension build passes.

VERIFIED, ACCEPTED CROP: The close 3× crop shows the owl without the rectangle or a humanoid body: `/syncthing/AgentShared/2026-11-14/follower-forms/ruby-life-pools-balance-follower4-115607-alpha-fix-crop-3x.png` (1290×1395, SHA-256 `aada7a2dd75f632e28b7694c9920a22e77551b60c40a311385d647bf905855b1`). The full per-batch attachment report and source-path tree dump remain in private run logs.

### Safe private cache rebuild

VERIFIED, PRIVATE REBUILD: import only the 27 nonzero form display IDs to a new file outside `data/`, then merge that file into a second new private output. The full-world import-with-base attempt failed on conflicting appearances row `(35961,)`; filter to the form IDs, then merge the import result. The tested merge helper reads the base cache read-only, adds only uncovered display rows, refuses an existing output and does not promote any cache.

```sh
ENGINE=/home/osso/.worktrees/game-engine-s15
SERVER=/home/osso/.worktrees/game-server-s20
RUN_DIR=/home/osso/.worktrees/logs/follower-visibility-prod-20261113/local/private-data/cache
export SIBLING_GAME_SERVER="$SERVER"

python3 "$ENGINE/scripts/import_npc_appearance.py" \
  --db2-dir "$ENGINE/data/db2" --data-dir "$ENGINE/data" \
  --model-cache "$ENGINE/data/cache/creature_display.sqlite" \
  --world-db "$SERVER/data/world.db" \
  --output "$RUN_DIR/npc_appearance-form-import-next.sqlite" \
  --display-id 328 --display-id 892 --display-id 2281 --display-id 9784 \
  --display-id 10045 --display-id 16031 --display-id 17170 --display-id 25527 \
  --display-id 26942 --display-id 38633 --display-id 55287 --display-id 64560 \
  --display-id 66094 --display-id 93949 --display-id 114682 --display-id 114683 \
  --display-id 114684 --display-id 114685 --display-id 115602 --display-id 115603 \
  --display-id 115604 --display-id 115605 --display-id 115606 --display-id 115607 \
  --display-id 115608 --display-id 124522 --display-id 139376

python3 "$ENGINE/scripts/merge_npc_appearance.py" \
  "$ENGINE/data/cache/npc_appearance.sqlite" \
  "$RUN_DIR/npc_appearance-form-import-next.sqlite" \
  "$RUN_DIR/npc_appearance-form-merged-next.sqlite"
```

Use unused output names; both steps refuse to replace files. Before client use, check SQLite integrity and verify every base row remains unchanged. Copy a verified merge only into a private client data root for native testing. No canonical cache publication or deploy command was run or approved here.

## Ordinary geoset resolution

`CreatureModelData.CreatureGeosetDataID !=0` declares an ordinary display-selection model. CDI `GeosetIndex` is zero-based while M2 groups begin at100: selected mesh ID is `(index +1)*100 +value`. Preserve base0; disable unselected groups1–8, select explicitly named higher groups and leave unrelated higher groups unchanged. Apply only to this model's batches before attaching armor/virtual items. Ordinary displays still have no fabricated race/sex/class/body profile; missing coverage errors remain strict.

Concrete source: Buzzard1105 → CMD10253 → FDID1661349, declaration343, row index0/value1. Actual skin parts0/101/102; both variants previously drew. Boar1967 → CMD10605 → FDID1733750, row index0/value2 selects102 and omits201. Core importer rebuilds older creature-display cache schemas and retains Retail precedence on product collisions.

## Assets, publication and limits

Three local-CASC passes published129908 new private-index receipts and extracted28799 missing payloads, plus source-derived owner skin/skeleton aliases. No CDN, borrowed product bytes, overwritten asset files, fabricated IDs, data commits or canonical world.db writes. Byte graphs retain one unused physics satellite3154867 and four genuine item-material metadata joins as explicit gaps; native M2 loading does not consume that physics satellite.

Final private cache is rebased over the lead's latest canonical cache:16821→30274 coverage rows and8394→16993 profiles, preserving every canonical row including Clerk Gretal117678/race84/female. Expected NPC-cache SHA256 before`f23921c46f3d733aedb93d6cc29dd92e54462bb019968529807a267062c064d6`, after`8f05b8e8d5ce7b739b200ccf1ea9c3c455a1a7054fae930065000c9da2db4b28`. The schema-updated creature-display cache and deduplicated additive receipt fragments are in the same guarded package.

Lead publication command, **not executed by this worker**:

```text
python3 /home/osso/Projects/world-of-osso/game-engine/data/diagnostics/npc-appearance-2026-10-11/apply_cache_package.py --apply
```

Without`--apply` it validates all source/before hashes, SQLite integrity, preserved canonical rows and Gretal. Any canonical drift refuses publication. Diagnostics: engine `data/diagnostics/npc-appearance-2026-10-11/` (census JSON/CSV, immutable before/private caches, manifests, proof logs and native revisions). Requested PNGs only: `/syncthing/AgentShared/2026-10-11/npc-appearance/`.

Unknown-parent encrypted Geoset records127642/127643 remain unassignable. This work is not a complete-profile/no-install certificate, nor evidence that every catalog-ready actor has rendered. Molten Core floor/entry-height failure prevented a stable Lucifron screenshot; the required raid actor proof uses Onyxia/map249. The owning instance-pool worker's transfer/login fixes were consumed from server master, not duplicated here.

## Sources

- [NPC rendering contract](../../specs/npc-appearance.md) and [importer](../../specs/npc-appearance-importer.md) — form-root selection is specified by the importer contract.
- [Server shapeshift table loader](../../../../game-server/crates/server-combat/src/auras/shapeshift.rs) — loads `spell_shapeshift_form` and maps `MOD_SHAPESHIFT` effects to their display IDs.
- `godot/core/src/game/creatures/{creature_display_cache,creature_display_data,npc_appearance_data}.rs` and `godot/rust/src/{world_models,assets/creature}.rs` — actual reader/selection boundaries.
- Local `~/Repos/wow.export/src/js/db/caches/DBCreatures.js:25–63`, `modules/tab_models.js:663–676` — CMD gate, one-based group mapping and ordinary selection. `~/Repos/solarityclient/crates/rendering/src/model/character_component/geoset.rs:64–89` — source group1–8 selection boundary.
- [Server content contract](../../../../game-server/docs/specs/retail-world-content.md) — modelid/weight/trigger selection and native object scale; TrinityCore a352b1fa ObjectMgr::ChooseDisplayId preserves the selected CreatureModel's display and scale.
- [BLP decoder and regression test](../../../godot/core/src/blp_tests.rs) — authored zero-alpha DXT5 behavior on CPU and GPU.
- [M2 material resolver](../../../godot/core/src/m2_material.rs) and [Godot blend mapping](../../../godot/rust/src/assets/material.rs) — raw material blend mode4 maps to GX3/`blend_add`.

## See Also

- [[character-rendering]] — character customization stays separate from ordinary model variants.
- [[offline-asset-closure]] — source authentication is distinct from native rendering and full closure.
- [[m2-product-shadowing]] — per-product/build asset identities and owner aliases.
- [[blp-format]] — authored zero-alpha DXT5 and the decoder correction.
- [[follower-dungeons]] — player-class follower forms and reconnect lifecycle.
