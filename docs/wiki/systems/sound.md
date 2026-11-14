# Sound

The sound system lives in `src/sound/` and covers local footsteps, music and native SoundKit playback for UI, spells and melee.

## Coverage

- **Footsteps** — surface-triggered footstep sounds for player movement
- **Music catalog** — inventory of available music tracks
- **Zone music** — per-zone ambient music selection and playback
- **Spell kit sounds** (Godot) — retail SoundKits of spell visual kits
- **Melee sounds** (Godot) — retail weapon swoosh, impact, wound and death SoundKits
- **UI SoundKits** (Godot) — authored UI-kit playback at kit volume, master volume and effects volume

The native Godot sound channels are owned by `GameClient`; the retired Bevy sound code is not the active client.

## Shared footstep policy

`src/sound/footstep_data.rs` is the Bevy-free source for footstep creature/race/model and surface classification, animation-to-movement mapping, catalog entry interpretation, and ranked seeded selection. Both the root library and `godot/core` expose it via `#[path]`; `src/sound/footsteps.rs` reexports its API and retains Bevy handles, listfile/cache loading, bucket limits, and byte loading unchanged. Core tests cover the existing classification/ranking examples plus tied seed and no-eligible-entry selection. This is a policy prerequisite only: it adds no native playback and does not change adapter fallback behavior. Independent verifier835 is pending.

`FootstepPhaseTracker` in the same shared file now owns the legacy half-cycle observer: it emits only when the observed movement clip changes half (seed = sequence index shifted 8 bits OR half), resets the half on movement sequence changes, retains it through nonmovement clips, and skips zero-duration clips. It never replays missed steps. Bevy carries it in `FootstepTracker`; native `WowAnimationPlayer::footstep_phase` read-only exposes the selected—not outgoing crossfade—clip index/ID, duration, and clock. `70e047ff` separately shares the ADT dominant-effect/texture surface decision through `terrain_surface_data`; existing root terrain and footstep loaders remain unchanged. The native terrain stream consumes the shared surface policy per tile; the later native player path is described below. The original extraction's verifier839 remains a separate pending claim.

`src/sound/wmo_surface_data.rs` now shares the literal root-wide WMO material ranking (resolvable texture path only, then nonzero ground type, positive diffuse alpha, highest FDID) and inclusive placement-AABB/smallest-volume override. The Bevy adapter retains its existing root/runtime tests; the native asset reader retains eligible global WDT and streamed MODF placement surfaces and exposes `StreamedTerrain::surface_at_position([x, y, z])`. No per-group hit classification was added in that prerequisite; verifier853 is pending without an independent PASS.

`src/sound/ground_effect_data.rs` shares the fixed-layout WDC5 GroundEffectTexture and TerrainTypeSounds row readers and ordered terrain-name surface classification with root and `godot/core`. The root `ground_effects` adapter still owns local DB2 loading/cache and clutter, and reexports the same `GroundEffectEntry` type. Core byte fixtures cover the two ground-effect and three terrain-sound layouts, rows, strings, errors, and keyword precedence. Native terrain now reads these two DB2s once per asset reader from local CASC/cache, resolves effect → sound → surface, and stores chunk classifications at tile ingestion. This native metadata lookup was separate from the shared-policy prerequisite; verifier849 is pending without an independent PASS.

## Native local-player footsteps

`GameClient` observes only its selected local unit after `WowAnimationPlayer`'s frame tick (animation priority 0, client priority 1) and locomotion selection. It passes actual selected clip index/ID/duration/time, replicated player race, global unit position, and `StreamedTerrain::surface_at_position` to its own `NativeSound` channel. The shared `FootstepPhaseTracker` preserves half-cycle seeding, no catch-up, and muted non-observation. Unit identity changes and world reset/removal release active players and reset phase. Active 3D emitters follow the moving player's world position. Music and UI SoundKits remain separate.

The native catalog scans the same `data/community-listfile.csv` path and `.ogg` character/creature rules in FDID order, decodes only local `data/sounds/footsteps/{fdid}.ogg` files, admits up to six successfully decoded files per creature/surface bucket, and uses the shared ranked/seeded catalog selection without generated fallback. Decoded streams are cached by FDID. The local four extracted samples `540120`, `540121`, `540127`, and `540202` exist under `data/sounds/footsteps/`; extraction was already logged in `data/diagnostics/native-footsteps-extraction.log`. Effective gain is master × effects × walk 0.85/run 1/strafe or backpedal 0.8; mute prevents new events without advancing tracker, independent of music enablement. Missing catalog/invalid local files log context once at loading, not per frame.

Pinned Godot component fixture loads the real local listfile/Ogg catalog and rejects an empty local catalog. Final independent verification at `b773ecfd` reuses valid `ece3da3c` Godot fmt/check proof, confirms `godot/game_engine.gdextension` resolves to the existing worktree `target/debug/libgame_engine_godot.so`, and fresh-runs the current fixture executable: PASS in 18.65 seconds. It reaches Run 5, repeated real Ogg `AudioStreamPlayer3D` movement playback, idle/stop quiet, current camera, real Options behavior (music-disabled playback, mute, master 0.25 → gain 0.2), and active-emitter release on local-player removal. The four temporary fixture CSV links were removed in `finally`. The retained [final client log](../../../data/diagnostics/native-footsteps-client-final.log) has 668 `WorldObjects` missing-texture errors from optional scenery, zero script/non-WorldObjects errors, timeouts, or fixture-exit failures; this is not a whole-runtime-clean claim. The exception remains limited to `GODOT_STDERR: ERROR: WorldObjects:` containing `missing textures`; every other Godot or script error is fatal. Static boundary comparison and readability analysis of the refactored fixture pass (cognitive 3, cyclomatic 9). Shared core tests cover phase repeats/wrap and catalog no-match. This targeted run does not prove heard sound, spatial attenuation/panning, all surfaces/races, world-reset interruption, or whole-system parity. Godot's documented listener policy uses the current Camera3D unless an AudioListener3D is made current; local scene/source has no AudioListener3D and `WorldCamera::sync` makes its camera current. Headless player state is not audible/hardware proof.

## Shared catalog boundary

`5f74a859` extracts the root music-zone row parser, `music_manifest.csv` ambient reader, and music/ambient overlap removal into Bevy-free `catalog_data`, exposed to `godot/core`. The root music cache delegates row parsing; root ambient and overlap adapters use the same source. Both readers retain per-area first-encounter track order while deduplicating track indices. `d60a3037` separately shares `AreaTable` `ID` → nonzero `ParentAreaID` parsing and root-ancestor traversal: it stops at a missing parent, limits bad-data traversal to 16 links, and leaves an unknown ID unchanged. This complements `959112e9`'s MCNK `area_id` exposure.

At `741344ca`, native `NativeSound` consumes those catalogs: two owned Godot players decode local MP3/Ogg/WAV bytes, reject FLAC, select music and ambience by zone, cache streams, and apply live volume/mute/music-enable options. Its targeted headless fixture exits 0 for playback state, natural completion, sequence, zone and option changes, expected missing-catalog/FLAC errors, and lifecycle. `cda9a648` independent 811 verification passes Godot `fmt --check`, native `cargo check -p game-engine-godot`, and root `cargo check --locked -p game-engine --bin game-engine`; the existing `NativeWmoGroup::fdid` and `skeleton_afid` warnings remain, and the protected root lock hash is unchanged.

`ce2a8c92` adds a real authenticated `GameClient` fixture. The retained run reaches MCNK area 9 → root zone 12, observes Music player track `53492`, confirms no zone-12 ambient track, then drives the authored Options Sound controls and observes native player volume/mute/music-enable state. The fixture log is [native-sound-client-final.log](../../../data/diagnostics/native-sound-client-final.log). This is volume/player-state proof only: no audible-output, full audio parity, or independent-verifier claim follows; verifier817 is pending. Unexpected fixture markers are ordering/discovery sentinels, not production REDs, and mutation assertions are harness-sensitivity checks only. Its verbose exit reports 16 leaked stream/playback/Ogg-packet objects but no native sound/player nodes; see [[native-audio-shutdown-leaks]]. Godot 4.7.2 remains pinned; the documented engine-level shutdown-timing issue is not being patched now, and client work continues without a full-parity waiver.

## Trading Post accepted freeze-lock kit

[Freeze-lock lifecycle/proof](trading-post.md#accepted-freeze-lock-sound--october17) registers218229 with four authored variants/gain0.707945764. Both native acceptance paths reuse UiKits; zero pitch/variation requires no player change. Metadata70391 and local installed70448 audio remain separately qualified. Hide/show218236/218237 needs nonzero PitchAdjust support in a future slice; [selection218230 callbacks](trading-post.md#product-selection-sound--october18) are a separate bounded slice; neither path belongs to freeze-lock acoustic parity.

## UI_SOUND_PITCH_ADJUST_RATE

Verified2026-10-17: the mapping from Retail `SoundKit.PitchAdjust` to player playback rate is **not established** by the inspected sources. Current `data/db2/active` resolves to12.1.5.70448 (installed build key88d5e8ef05ec5a8446cdec93d142d7c6); reread kits218236/218237 contain `PitchAdjust=-0.144405067`, but the value/type declaration supplies neither units nor an equation. Retail `SoundDocumentation.lua:52–89,125–135` exposes kit/subtype/duplicate/finish/priority/volume options, not a pitch conversion.

A recorded search of3647 cached Retail Lua/XML files found no explicit PitchAdjust/rate mapping. The cached tree has no Git identity; pertinent source/data hashes and exact search scope are retained in the [source audit](../../../data/diagnostics/trading-post-ui-2026-10-13/pitch-adjust-rate-source-audit.json). SoundKit/Advanced/Entry/Child/Fallback schema fields and the supplementary `float PitchAdjust` DBD declaration do not establish semantics. The first audit read pinned70391 and incorrectly called it active; its original receipt is retained separately, while the current audit binds actual70448 SoundKit-family bytes/fields/rows. This is a scoped negative result, not proof that the native Retail engine has no mapping.

Do not guess semitones, a linear multiplier or log2 from suggestive floats or clip durations. Hide/show218236/218237 stays deferred with no registration, dispatch or player change. The [menu close-kit gap](../../specs/trading-post.md#menu-lifecycle-sounds) still includes unsupported pitch variation; zero-adjust playback proofs establish no nonzero Retail rate semantics. Selection218230 remains a separate real-callback/silence lifecycle task.

## Trading Post product-enter kit

[Product-enter contract/proof](trading-post.md#product-enter-sound--october17) registers218934/file4906953/source gain0.891250908 through existing UiKits. Zero pitch/volume variation and adjustment require no new player path. Metadata70391 and authenticated installed70448 asset provenance remain distinct; selection218230 is excluded.

## Trading Post UI kit lifecycle

Source menu visibility dispatch and its bounded file/gain proof live in [Trading Post menu sounds](trading-post.md#menu-lifecycle-sounds--bounded-proof-october15); it reuses the existing UiKits player and leaves close-kit pitch as a named gap.

## Native UI click

VERIFIED, SOURCE: Enabled left-pointer-down on an actionable projected frame queues its resolved `UiSoundKit`; `NativeSound/UiSoundKits` loads the mapped Ogg and applies `VolumeFloat × master × effects`. Forever Glue buttons map their FrameXML actions to Forever kit rows; Enter World emits kit 809 and resolves FDID 6698545. The shared synthesized click generator and its player API are removed. See [[forever-glue-click-sounds]] for the source lines, staged receipts and table limits.

### Retired synthesized click path

`9145a605` moves the legacy normalized-phase 1,764-sample mono 44.1 kHz click generator and 0.55 gain into `src/sound/ui_click_data.rs`, shared by Bevy and Godot. A projected `STOP` control records only left-pointer-down; `RegistryUi` walks the hit frame's ancestry for `onclick` and rejects any disabled button on that path. Keyboard submit, programmatic action, right-button input, release, and nonactionable controls do not enqueue a click. `GameClient` drains queued pointer clicks before action dispatch, so an action that closes its screen does not discard its click; its owned `NativeSound` Effects player receives generated PCM WAV at `master × effects × 0.55` (zero when muted), independent of music enablement. Independent pinned-Godot verification at `618d153c` passes a fresh owned `GameClient/LoginUI/ConnectButton` left-down path: default FPS observes the owned Effects player active, and 5 FPS observes its completion. The earlier failure was fixture timing: a 40 ms click ended before a frame observed it. `618d153c` corrects only that GDScript test ordering; the root/native check proof and unchanged lock at `9145a605` remain applicable because no Rust source changed. This does not prove audible or hardware output, whole-buffer PCM parity, or full audio parity. The native click drain also visits active merchant, spell action bar/casting bar/spellbook/tooltip, unit frames, entrance bar and mirror timer owners before action dispatch, using each owner's existing `RegistryUi::sync_pointer_clicks` queue. `e8a90de4` adds the active-owner drains for merchant, spells, targeting and entrance bar. Authored action controls exist on merchant/bag/split buttons, spell action buttons/spellbook, unit-frame difficulty rows and entrance choices; casting bar, spell tooltip and mirror timers have no authored `onclick` controls, so their drain emits no clicks. Merchant owner playback now has an owned real-runtime proof through the fixture below; rejected live-server attempts were not evidence.

The test-only `native_input_fixture sound-click` mode sends real `KnownSpellsSnapshot` and `ActionBarSnapshot` over an owned port-zero UDP server to a replicated level-10 local player. With canonical isolated Reset fixture data and deterministic sound Options, `world_spell_click_flow.gd` observes the actual `GameClient` Effects player at gain `0.44` on authored action-bar and spellbook left press before release: it accepts active playback or a single `finished` signal within 40 ms. The retained [final runtime log](../../../data/diagnostics/native-spell-click-final.log) records endpoint `127.0.0.1:55741`, action-bar **finished**, spellbook **active**, and final PASS. Release, right press, keyboard cast and spellbook reopening do not replay Effects. `78cf942c` adds the owned proof and `4580bebb` records it. An earlier fresh-cache run failed on a concurrent SQLite listfile-cache lock; `795ec1f3` stages a read-only backup of the canonical cache into the isolated project before Godot starts. The final run has no listfile lock, but logs missing optional spell icons/local CASC. Targeted logs: [build](../../../data/diagnostics/native-spell-click-build.log), [extension build](../../../data/diagnostics/native-spell-click-extension-build.log), [runtime](../../../data/diagnostics/native-spell-click-final.log). Verifier915 is pending, so this has no independent-pass claim. Audible hardware, master/effects/mute mutation through this specific fixture, and full parity remain unproven.

## Native spell visual kit sounds

The Godot client no longer plays the legacy synthetic CastStart sweep. `CastSpells` and `update_cast_sound` are removed, along with the sweep-based cast stages of `native_input_fixture sound-click` and `world_spell_click_flow.gd`; the sweep was never retail audio. The Bevy client still uses `src/sound/spell_cast_data.rs`.

The retired-stage `native_input_fixture sound-click` still passes: pointer effects, quiet controls and five Slam `SpellCastIntent`s, checked at `SPELL_CLICK_DONE` (`data/diagnostics/spellcast-anim-2026-09-29c/sound-click/sound-click.log`, exit 0).

Spell sounds now come from each spell's visual kits: `SpellVisualKitEffect` type 5 → `SoundKit` → `SoundKitEntry` files from local CASC. They play on the kit's unit, at the kit's event (precast start and loop, cast at `SpellGo`, impact on missile arrival). See [[spell-visuals]], "Kit sounds", for the resolution, playback rules and Frostbolt proof.

## Native melee and outcome sounds

The Godot client plays no synthetic combat PCM. `NativeSound/OutcomeSpells`, the synthetic Miss/Interrupt generators it played on `CombatEvent`, the Godot build's `spell_cast_data`/`spell_event_data` modules and the `native_input_fixture sound-outcome` mode (`world_sound_outcome_flow.gd`) are removed. Melee swings play their Retail swoosh, impact, wound and death SoundKits, timed by the attack clip's `$CSS`/`$CAH` events; spell results and interrupts sound through their spells' kits. See [[spell-visuals]], "Melee sounds". The preserved Bevy package still uses `src/sound/spell_cast_data.rs` for its own synthetic cast/outcome sounds.

Historical, before 2026-11-13: the test-only `native_input_fixture merchant-click` mode replicated a vendor NPC with `NpcFlags::VENDOR` and an unoccluded authored model near the local player on its owned port-zero UDP server. A real right-click ray sends `InteractNpc`; only after receiving it does the server send `InteractionOpened`, `InventorySnapshot` (backpack), and `VendorInventory`. The actual `GameClient/MerchantUI` opens with the expected vendor/item and bag. The authored buyback tab and close button left-down each reach the client's owned Effects player before release; right press, release, keyboard Escape, and reopen stay quiet. The server checks two interactions and two closes. The final targeted run exits 0: `/tmp/claude/merchant-click-f1609b4e-final.log`. Final bounded verification at `616689b7` independently revalidated its retained exact runtime/source identity to PASS (`/tmp/claude/verify-merchant-click-final.md`). Optional scenery missing-texture errors are logged and excluded only by the same explicit fixture boundary as native footsteps. This is bounded owned-fixture player-state proof, not all-owner coverage, audible/hardware output, purchases/sales, mutable sound Options, or full parity.

`5274d0c0` strengthens `godot/tests/world_sound_flow.gd`: it first sets master volume to `0.25` and expects Music/Ambient/Effects linear volumes `0.1125`/`0.075`/`0.025`, then invokes Sound Defaults and expects Music/Ambient restoration to `0.45`/`0.3`. Independent authenticated-fixture verification exits 0, proving Defaults after a material sound-state mutation rather than only initial values. No audible-output or full-parity claim follows.

## Runtime scheduling

Commit `550b637a` removes sound clean-frame maintenance. Footstep trackers attach when relevant player/model entities appear. Ambient and music reconciliation run when their inputs change or playback is removed; they do not poll on otherwise clean render frames. Active playback remains active presentation work. No CPU or FPS improvement is claimed without controlled measurement and user observation.

## Audio backend registration

Commit `463e9e47` (`Disable audio backend without sound flag`) makes no-sound mode omit Bevy's `AudioPlugin`, which `DefaultPlugins` previously included even when project `SoundPlugin` was disabled. `--sound` retains Bevy audio and project `SoundPlugin` exactly. Outside `src/sound/`, the only audio-related consumers are an optional `AudioSink` status query and optional `SoundSettings`; neither requires `AudioPlugin`.

Before the fix, the strict-Empty PID `2402583` profile sampled PipeWire audio conversion at **7.61%** plus CPAL/ALSA output-thread work. RED evidence: `/tmp/claude/game-engine-perf/audio-plugin-registration-red.log`. GREEN evidence: `/tmp/claude/game-engine-perf/audio-plugin-registration-green-3.log`. Formatting: `/tmp/claude/game-engine-perf/audio-plugin-registration-cargo-fmt-3.log`. Rust readability: `/tmp/claude/game-engine-perf/audio-plugin-registration-readability/`.

Post-fix PID `2468254` remained focused, `InWorld`, and connected with one link/player; it retained FPS text and zero world content. Its thread inventory contained no `data-loop.0`, `cpal_alsa_out`, or ALSA/PipeWire thread, and its profile contained no PipeWire/CPAL/ALSA symbol. Twelve passive windows after a 30-second warm-up measured **9.61% mean**, **9.55% median**, and **10.60% maximum** CPU; **8/12** met `<=10.0%`. The audio boundary is verified and materially lowers the measured mean, but the strict all-window CPU gate and Character advancement remain blocked.

## Sources

- [PitchAdjust source audit](../../../data/diagnostics/trading-post-ui-2026-10-13/pitch-adjust-rate-source-audit.json) — exact Retail API/data hashes, search scope, named rate-mapping gap; no speculative implementation

- AGENTS.md — `src/sound/` structure listing
- [app setup](../../../src/app_setup.rs) — stage and audio-plugin registration
- [area_zone_data](../../../src/area_zone_data.rs) — shared AreaTable parent parsing and bounded ancestor traversal
- [footstep_data](../../../src/sound/footstep_data.rs) — shared footstep classification and catalog selection
- [wmo_surface_data](../../../src/sound/wmo_surface_data.rs) — root-wide WMO selection and position override
- [ground_effect_data](../../../src/sound/ground_effect_data.rs) — shared WDC5 row parsing and terrain-name surface classification
- [UI SoundKit catalog](../../../godot/core/src/ui_sound_kits.rs), [native playback](../../../godot/rust/src/sound_ui_kits.rs), [pointer routing](../../../godot/rust/src/ui/mod.rs) — authored UI kit data and click dispatch
- [spell_cast_data](../../../src/sound/spell_cast_data.rs) — legacy synthetic cast/outcome PCM (Bevy only)
- [spell_sounds](../../../godot/rust/src/spell_sounds.rs) — native spell visual kit sounds
- [spell_event_data](../../../src/sound/spell_event_data.rs), [root adapter](../../../src/game/networking/messages_combat.rs) — Bevy outcome event policy and routing
- [spell_melee](../../../godot/rust/src/spell_melee.rs), [spell_visual_melee](../../../godot/core/src/spell_visual_melee.rs), [live fixture](../../../godot/tests/melee_sounds_live.gd) — native melee sounds
- [real-client fixture log](../../../data/diagnostics/native-sound-client-final.log) — authenticated area/zone/music and Options-state observations at `ce2a8c92`
- [native footstep channel](../../../godot/rust/src/sound_footsteps.rs), [client wiring](../../../godot/rust/src/sound_client.rs), [camera](../../../godot/rust/src/camera.rs) — local authored catalog, selected-phase event, source position and current-camera policy
- [native footstep fixture](../../../godot/tests/native_footstep_probe.gd), [owned UDP runner](../../../godot/network/examples/native_input_fixture/footsteps.rs), [final client log](../../../data/diagnostics/native-footsteps-client-final.log) — independently verified targeted runtime observation and error-filter limits
- [spell-click fixture](../../../godot/tests/world_spell_click_flow.gd), [final runtime log](../../../data/diagnostics/native-spell-click-final.log) — owned UDP spell action-bar/spellbook left-down proof; verifier915 pending

## See Also

- [[terrain]] — zone data that drives zone music selection
- [[networking]] — zone component replicated from server (Zone component in shared crate)
- [[native-audio-shutdown-leaks]] — bounded native and pure-GDScript shutdown evidence
- [[forever-glue-click-sounds]] — FrameXML mapping, active-build Ogg receipts and partial DB2 evidence
