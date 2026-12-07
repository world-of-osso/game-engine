# Spell Visuals

## Detection aura viewer visibility (2026-10-31)

Officer Jaxon (entry14423, spawn20313917) carries aura18950: visual8089 → event3123 → kit7034 → attachment279645 → effect3253 → model165945 on attachment20. A Forever before capture shows this eye to a non-stealthed viewer. The [visibility policy and source limits](../../specs/spell-visuals.md#detection-aura-visibility-2026-10-31) distinguish the Retail observation from the approved aura-type generalization; no DB2 visibility bit was established. The client reevaluates held aura kits when viewer concealment changes.

The Godot client plays each spell's Retail visual kits on replicated units. That means the caster's cast animation, the kit models on attachment points, missiles, and impact kits on hit units. The data is the spell visual DB2 chain, exported from local CASC 12.1.0.69933. Server `SpellGo` and replicated `CastState` drive it. Melee swings and hit reactions come from `CombatEvent` (see [[animation]]).

## Authored WMO attachments — 2026-12-05

VERIFIED: SpellVisualEffectName 45813 points to WMO 4928485. Attach 550625 in kit 216270 is selected for difficulty-0 spell 470239 and lasts from AuraStart to AuraEnd. The native loader now selects a model kind once from the product-specific receipt and listfile; an incompatible header fails without another parser attempt. The WMO path loads the root, groups and materials, attaches the scene at the authored transform, and follows the held aura's lifetime without M2 clips, particles, ribbons or ground draping. A one-shot WMO without an authored duration fails explicitly. Modern Retail loader parity is UNVERIFIED.

VERIFIED by the owned UDP `native_input_fixture wmo-kind` on extracted-only data: 4928485 attached and detached on aura removal; ordinary M2 aura model 960850 still attached and detached. The same resolver rendered generic GO entry 20816, display 628, WMO 106869 (38 meshes); the type-15 WMO collision and ordinary M2 GO remained intact. The Forever capture is `/syncthing/AgentShared/2026-12-05/p4-wmo-go/guardtower-106869-forever.png`. See [authored model kind](../../specs/authored-model-kind.md) for the tested contract and unverified missile boundary.

## Data

`scripts/export_db2_csv.py` exports these tables from local CASC into `data/db2/12.1.0.69933/`. Each table is pinned to its WoWDBDefs layout:

| Table | FDID | Layout |
|---|---|---|
| SpellXSpellVisual | 1101657 | 7994A890 |
| SpellVisual | 897952 | 4B85C90F |
| SpellVisualEvent | 1685317 | 865F512E |
| SpellVisualKit | 897949 | C069D9C4 |
| SpellVisualKitEffect | 1140480 | E3206CA2 |
| SpellVisualKitModelAttach | 897953 | 02CF8554 |
| SpellVisualEffectName | 897948 | 2245CEE6 |
| SpellVisualAnim | 1140479 | F233613A |
| SpellVisualMissile | 897954 | AE389078 |
| AnimKitSegment | 1304324 | A6C970CA |
| AnimKitConfig / AnimKitConfigBoneSet / AnimKitBoneSet / AnimKitPriority | — | — |
| AnimationData | 1375431 | BBF66A3C |
| SoundKit | 1237434 | A7FB0451 |
| SoundKitEntry | 1237435 | 8F82FF7D |
| CreatureSoundData | 1344466 | E5EE765B |
| WeaponSwingSounds2 | 1267068 | 8CC18B68 |
| WeaponImpactSounds | 1267648 | A77CBD9D |

Two export pitfalls:

- **Common-data fields.** SpellXSpellVisual and SpellVisualMissile use storage type 2 (per-record-id defaults), which the exporter now reads.
- **Pallet width.** Pallet entries are 32-bit even for `u8`/`u16` DBD columns, and their high bits are garbage. Narrow columns are masked (`i8`/`u8`/`i16`/`u16` sources). Without the mask, `AnimKitSegment.OrderIndex` reads as 38400+i and `BlendInTimeMs` as 142606486.

Encrypted sections with unknown TACT keys are zero-filled and dropped. SpellXSpellVisual cross-checks: it agrees on every shared row with the wago-sourced CSV already in `data/db2` (248,474 rows, 0 diffs).

Gotcha (2026-09-29): half the CASC index buckets were only in Syncthing `.idx.tmp` files while the WoW install was re-syncing, so `casc-local` reported "Archive location not found". The tables were read with an MD5-verified reader that also consults the temp indices. The runtime asset path needs a completed sync.

## Resolution (`godot/core/src/spell_visual.rs`)

1. **Pick the visual.** `SpellXSpellVisual` gives the visual: the highest `Priority` among `DifficultyID` 0 rows whose `CasterPlayerConditionID` holds.
   - `PlayerCondition` follows TrinityCore `ConditionMgr::IsPlayerMeetingCondition` for the fields it checks: Disabled/Invert flags, level, race and class masks, gender, `ChrSpecializationIndex` (compares the local caster's zero-based `ChrSpecialization.OrderIndex`; passes without a spec or for remote/NPC casters), and `WeaponSubclassMask` against the main-hand `Item.SubclassID`.
   - A condition with any other requirement never holds.
   - Example: Slam with a one-hand sword resolves to visual 97446 (condition 87161, warrior + 1H mask 768145). With a two-hander, active12.1.5.70391 resolves to190513 (verified2026-10-15; older69933 used51946).
2. **Start kits.** A `SpellVisualEvent` row starts a kit at `StartEvent` and ends it at `EndEvent`:
   - Events: 1 PrecastStart, 2 PrecastEnd, 3 Cast, 6 Impact, 7/8 Aura, 11/12 Channel, 13 OneShot.
   - `SpellVisualEvent.TargetType`: 1 caster, 2 every hit unit (`SpellGo.hit_targets`), 3 area trigger, 4 explicit target only, 5 missile. This keeps Slam's authored impact on its explicit target, although Slam's plan also hits the caster. The area-trigger path replays only target-3 kits; target 5 remains unimplemented.
3. **Kit effects.** `SpellVisualKitEffect` type 2 is a `SpellVisualKitModelAttach` (model from `SpellVisualEffectName`, attachment, offset, yaw/pitch/roll, scale × name scale, `StartDelay`, start/loop/end clips). Type 6 is the unit animation; type 7 references a `ShadowyEffect` row:
   - `SpellVisualAnim` with an `AnimKitID` uses its first `AnimKitSegment` clip. It loops when a segment loops back.
   - Otherwise it uses `LoopAnimID`, held unless the kit is a one-shot, else `InitialAnimID` once.
   - Examples:
     - Slam (1H): AnimKit 8451 → 818 CombatAbility1H01
     - Battle Shout: loop 55 BattleRoar, once
     - Frostbolt: precast AnimKit 13465 → 51 ReadySpellDirected (looped); cast AnimKit 13464 → 53 SpellCastDirected
4. **Missiles.** The missile is the visual's first `SpellVisualMissile`, travelling at `SpellMisc.Speed` in yards per second (TrinityCore `Spell.cpp:2515` `hitDelay += std::max(dist / m_spellInfo->Speed, m_spellInfo->MinDuration)`). For Frostbolt 116 that is model 1598570 at 35 yd/s, from attachment 56 to 34. `SPELL_ATTR9_MISSILE_SPEED_IS_DELAY_IN_SEC` (0x10) is unset for it. Frostbolt's `SpellVisualEvent` rows have no TravelStart kits and all start/end offsets are 0.
5. **Fallbacks.** `read_animation_fallbacks` loads `AnimationData.Fallback`. `WorldUnits` owns the table and resolves every combat, spell and stance clip a model lacks through it (e.g. 818 → 57 Special1H).

The catalog is cached as bincode at `data/cache/spell_visuals-12.1.0.69933-v{CACHE_FORMAT}.bin` (`db2_cache`). The format is in the name because checkouts share `data/`: with one file name, a branch at another format rebuilt over it on every run. `SpellEffects` loads the catalog on a worker thread when the client starts. The first cast waits only if the worker has not finished. A rebuild parses 1.3M `SoundKitEntry` rows. When that ran on the main thread at the first cast, it froze the client through the cast (see Proof, cast timing).

## Seated food and drink

**VERIFIED source (Retail 12.1.5.70448):** `SpellEffect` 164 for Food `433` has `Effect=6` (Apply Aura), `EffectAura=84` (Mod Regen), and self target `1`. `SpellInterrupts` 42 stores `AuraInterruptFlags_0=0x00040000`; [TrinityCore `_ApplyAura` at `a352b1fa`](https://github.com/TrinityCore/TrinityCore/blob/a352b1fa9017138cc2f1dcfc0a51afaa17391ecf/src/server/game/Entities/Unit/Unit.cpp#L3266-L3268) sits a standing unit when this flag is set, at aura application, not as a side effect of regeneration. Survival uses the same stand-state rule with a presentation-only aura.

**VERIFIED source and private render trace:** Food `433` → aura kit `104405` → attach row `377244` → effect name `8240` → bread FDID `960850`. Row `377244` has `AttachmentID=1`, `PositionerID=0`, `Offset_1=-0.10`, `Roll=2.26892805`, and scale `1`; effect name `8240` also has scale `1`. The model spans `0.411 × 0.259 × 0.432` yd in engine model axes. On HumanMaleHD the node is a child of right-palm attachment `1` (bone `206`), with a measured world scale of `0.997×` and an animated position about `0.10` yd from that grip. The old close shot was shortened by the camera obstruction at the Eastvale sawmill; it did not prove an inflated transform or a root attachment. The tankard row `277683` uses right spell hand `22` and scale `1`.

**VERIFIED defect in the pose pipeline:** Ground-foot IK continued writing the seated skeleton (including its root offset) after the server sat the player. A seated player now relinquishes that solve on the replicated state change and skips ground-foot solves until the state clears. The held action clip and the authored model attachment remain independent of the camera and the ground solve.

**VERIFIED, private Forever (2026-11-18):** A real Tough Jerky bag use consumed the item and held SitGround `97` plus Eat `61` over ten samples; the remaining skeleton offset was less than `0.00001` yd. Standing stopped the action and removed the bread. A separate real waterskin use held the same seated loop with the tankard (FDID `167090`) on attachment `22`, bone `212`. Full frame, 3× full-body crop, and rig measurements: `/syncthing/AgentShared/2026-11-18/needs-gauge-anim/` (`mid-eat-seated-full-body-3x.png`, `consumption-rig-receipt.txt`).

## Owner readiness

Type2 kit models wait for pending owner visual loads while retaining their original kit clock. An absent settled owner is an asset-chain failure, not evidence of a wrong attachment ID. See [attachment investigation and proof](../investigations/spell-kit-attach.md).

## Runtime (`godot/rust/src/spell_effects.rs`)

- **Precast and channel.** A replicated `CastState` starts PrecastStart kits (Normal) or ChannelStart kits (Channel). They are held with their looping unit clip until the cast disappears or its `SpellGo` arrives.
- **`SpellGo` (new protocol message, TrinityCore `SMSG_SPELL_GO`).** It starts the Cast kits, then either readies the missile or starts the Impact kits. A missile's impact kits start on arrival.
- **Missile release.** Retail releases a pending missile on an M2 animation event of the caster's cast clip, not on `SpellGo`. wowdev.wiki/M2 "Events": `$CSL` and `$CSR` are "release_missiles_on_next_update if has_pending_missiles (left/right)", fired on "SpellCast*, ChannelCast*", and `$CST` the same without a hand.
  - The events are the MD20 array at 0x100 (`src/asset/m2_format/m2_event.rs`). For `.skel` models the definitions stay in the `.m2`, their tracks are indexed by the skeleton's sequences, and an external sequence's timestamps come from its `.anim` file's AFM2 chunk.
  - HumanMale HD and HumanFemale HD SpellCastDirected (53) fire `$CSL` at 200 ms (`$SCD`, the cast sound, at 200/133 ms). ReadySpellDirected (51) fires nothing.
  - The action layer marks a cast clip with a release event as awaiting it until its clip time reaches the event (`AnimationState::awaits_missile_release`). `SpellGo` readies the missile while the Cast kit's clip awaits. The missile leaves the first frame the clip no longer awaits: at the event, or when the clip is stopped or replaced first. Missiles released that frame start at the attachment and fly from the next frame.
  - A cast whose caster plays no clip with a release event (no Cast kit animation, a missing clip, or a higher-priority action keeping the layer) launches at `SpellGo`. No reference documents retail's behavior for that case. This rule is inferred.
  - `SpellEffects::flights` records each missile's `SpellGo`-to-release delay, launch distance, speed and flight time for automation.
- **Server timing.** Since game-server `fa5e689`, missile spells land at TrinityCore's delay (`Spell::HandleDelayed`; game-server `crates/server/src/spell_cast/missiles.rs`). `SpellGo` goes out at launch. Damage, auras (Chilled), threat, procs and the combat log follow each unit's hit delay: `LaunchDelay + max(max(dist, 5) / Speed, MinDuration)` (`Spell.cpp:2486-2518`). A destination spell uses one missile over the caster's exact distance (`CalculateDelayMomentForDst`, `:880-896`). Frostbolt at 20 yd lands 0.57 s after `SpellGo`. Speed-0 spells still land in the launch tick, and the delay is fixed at launch, as in TC. **Residual (unfixed):** the server's clock starts at the cast, but the client releases the missile at the M2 cast event (`$CSL`/`$CST`, 200 ms into the HD cast clip). So the damage number still shows about 200 ms before the visual impact, as in TrinityCore. Before `fa5e689` it showed with `SpellGo`, about 0.4 s early.
  - The server broadcasts it from `execute_cast` to every connection in the caster's `NetworkVisibility`, or to every authenticated client for units without interest, so observers see other players' casts.
- **Kit sounds (`godot/rust/src/spell_sounds.rs`).** A `SpellVisualKitEffect` of type 5 is a `SoundKitID` (WoWDBDefs `SpellVisualKitEffect.dbd`).
  - When its kit starts on a unit, the kit plays one of the SoundKit's `SoundKitEntry` files, weighted by `Frequency` (0 never plays), at `SoundKit.VolumeFloat` × entry `Volume` × master × effects.
  - The sound plays on an `AudioStreamPlayer3D` named `SpellSound{fdid}` under the unit's node. `unit_size` = `MinDistance` (Godot's inverse attenuation is 1 there) and `max_distance` = `DistanceCutoff`. This approximates retail's full-volume radius and cutoff; the retail curve is not documented.
  - A SoundKit with Flags 0x200 (looping, WoWDBDefs `SoundKit.dbd`) in a held kit loops until the kit's end event.
  - Files come from local CASC, cached at `data/sounds/spells/{fdid}.ogg`.
  - No spell kit's `SoundKitEntry` has a `PlayerConditionID` in 12.1.0.69933 (429,342 entries across 88,635 referenced kits).
  - **Missile travel sound.** `SpellVisualMissile.SoundEntriesID` is a SoundKit the missile plays under its own node while it flies (Fireball 349558, looping). The sound is freed with the node on landing. Frostbolt's is 0.
  - **Aura kits.** `SpellEffects::sync_auras` (`spell_auras.rs`) starts a spell's AuraStart kits when a replicated `UnitAuras` instance appears. The aura's unit is the hit unit, and its caster (the unit when unknown) is the caster. Held kits (end AuraEnd) last until that instance leaves, which stops their loops, models and clips; the spell's AuraEnd-start kits then play. Example, Frost Nova 122: kit 266131 loops 350097 and plays 350098 while rooted, and AuraEnd kit 85719 plays 85938.
  - **Unit voice** (`spell_visual_voice.rs`).
    - A kit effect of type 10 (WoWDBDefs enum `UnitSoundType`) plays the kit's unit's own `CreatureSoundData` sound.
    - The value → field mapping is undocumented. 34-40 are inferred from the 12.x field order: Windup, WindupCritical, Charge, ChargeCritical, BattleShout, BattleShoutCritical, Taunt. The evidence is Charge's kit 44000 using 36 and Battle Shout's original43995 (active70391:279043) using38. Other values are not played.
    - A unit's row is `CreatureDisplayInfo.SoundID`, else its model's `CreatureModelData.SoundID`. A player's display comes from `ChrRaceXChrModel` → `ChrModel.DisplayID`. For example, Human male → display 57899 → model 7661 → CreatureSoundData 49 → BattleShout 58088 (7 files); female → 50 → 58100.
    - The cast clip's `$SCD` M2 event (the action layer reports it) plays `SpellCastDirectedSoundID`. Only 3 rows set it in 12.1.0.69933, and Human 49/50 are 0.
  - **No synthetic outcomes.** The Godot client plays no synthetic PCM for casts, impacts, heals, misses or interrupts. Spell results sound through their kits. An interrupt sounds through the interrupting spell's kits: Pummel (6552), active70391 verified2026-10-15: SpellXSpellVisual440 → visual190605 → impact event562156 (target4) → kit279030 → type5effect789602 → SoundKit368232 on its explicit target (entries1692537–40/files1258146–49). Older visual47968/kit59620/SoundKit53711 assertions were stale; runtime resolution is unchanged. Melee outcomes are below.
  - **SoundKits by spell (12.1.0.69933):**

    | Spell | Kit sounds |
    |---|---|
    | Slam 1H | cast 128672 → 57845, impact 62452 → 60935 |
    | Battle Shout (active70391) | cast279043 → SoundKit368264 plus the caster's BattleShout voice |
    | Fireball | precast 349555, cast 349556, missile 349558 (looping), impact 349557 |
    | Frost Nova | cast 350096; aura 350097 (looping) and 350098; aura end 85938 |
    | Flash of Light | precast 349350 (looping), cast 349352 and 349351, impact 349357 and 349355 |
  - Frostbolt (visual 64829) resolves to these SoundKits:

    | Kit | Event | SoundKit | Files |
    |---|---|---|---|
    | 81575 | PrecastStart | 85501 (vol 0.30) | 1631391-1631394 `spell_ma_revamp_frostbolt_precast_start_01-04` |
    | 81575 | PrecastStart, looped until PrecastEnd | 85500 (vol 0.35, 0x200) | 1631387-1631390 `precast_loop_01-04` |
    | 81337 | Cast (`SpellGo`) | 85502 (vol 0.35) | 1631379-1631382 `frostbolt_cast_01-04` |
    | 80718 | Impact (missile arrival) | 85503 (vol 0.8, MinDistance 25, cutoff 55) | 1631383-1631386 `frostbolt_impact_01-04` |
- **Kit model placement.** A model hangs from the unit model's `Skeleton3D/AttachmentBone{id}/Attachment{id}`, made on first use by `attachments::attachment_point` from the skeleton's attachment table; `-1` means the unit's origin. It plays its start clip once (the kit's, else Stand), Hold (158) while a held kit lasts, then Decay (159) at the end, and is freed after its particles' longest life. These defaults are inferred from how spell models author their emission. Battle Shout's buff 6194303 enables emitters at 133 ms of Stand, holds steady in Hold, and ramps down in Decay.
- **Unit-attached model scale (2026-11-13).** VERIFIED, CODE: `build_kit_effect` multiplies the kit model's authored scale and offset by the owner's visible mesh height divided by the Human male reference (`2.117911`); the reference is `GeoBox_5 - GeoBox_2` for model FDID `1011653` in active and Forever `1.60.1.70205` exports. The runtime measures mesh bounds, not M2 header bounds. VERIFIED, RETAIL FIXTURE: kit `266453` loads model `1127086`; Zandalari body height `3.1011369` produces scale `1.7570919`, while Gnome height `1.5440555` produces `0.8748557` (ratio `2.008436`). Detached anchors with no owner body keep their authored or radius-fitted scale. UNVERIFIED: Forever Divine Shield spell-chain parity; local required table sections are encrypted. Evidence and before/after crops: `/syncthing/AgentShared/2026-11-13/divine-shield/`.
- **Virtual attachment 56.** VirtualSpellDirected is absent from character models. It is taken as the midpoint of SpellLeftHand 21 and SpellRightHand 22 (inferred). Any other missing attachment is reported and uses the origin.
- **Keyframed emission.** Spell effect emitters author their bursts as keyframed `emissionRate`/`emissionSpeed`/`enabledIn` tracks; the static first key is usually 0. `EmitterSim::set_animation` evaluates them at the placed model's playing sequence time, and pools are sized for the track's peak rate. Doodads get the same behavior.

## Melee sounds

Melee swings play their Retail swoosh, impact, exertion and wound sounds. `godot/core/src/spell_visual_melee.rs` resolves them and `godot/rust/src/spell_melee.rs` plays them through `SpellSounds` (sources `swing`, `impact`, `voice`).

**Timing.** The attacker's attack clip times the sounds with its M2 events. wowdev.wiki/M2 "Events" gives `$CSS` as "PlayWeaponSwooshSound ... sound played depends on CGUnit_C::GetWeaponSwingType" and `$CAH` as "CGUnit_C::HandleCombatAnimEvent".
- A melee `CombatEvent` is held as its attacker's pending swing, and voices the attacker's exertion. `$CSS` plays the swoosh, and `$CAH` lands the swing on the victim.
- A hit or crit plays the weapon's impact and the victim's injury voice. A parry plays the impact on the parrying weapon. A miss or dodge is the miss whoosh alone.
- The events: HumanMale HD Attack1H (17) `$CSS` 300 ms, `$CAH` 400 ms; kobold2 Attack1H 233/366 ms. Attack clips of both models carry them.
- A hit reaction no longer cuts the victim's own swing short (`ActionPriority::Reaction` below swings). The server lands both sides' swings in the same tick, so before this the victim's wound replaced its own attack clip before `$CSS`.

**Sources.** No retail source gives the rules beyond the table layouts. The 1.12.1 client's are reverse-engineered by benilla (github.com/samwhosung/benilla `4772489a`, `crates/benilla-app/src/sound/combat.rs`, cited by its disassembly addresses); the client applies them to the retail tables and marks where retail's tables outgrow 1.12.

**Resolution.**
- Swoosh (`0x624ca0`): a miss or dodge swings `(DONOTRENAME)Combat Miss 1H/2H`, SoundKit 7080/7081 by whether the weapon subclass is two-handed (Axe/Mace/Sword 2H, Polearm, Staff, Spear). Retail keeps both kits, now `fx_misswhoosh_revamp_*` (1455928-1455936). A connecting swing (hit, crit, parry) swooshes `ItemDisplayInfo.OverrideSwooshSoundKitID` of the main hand (10 displays set it), else `WeaponSwingSounds2` of (`ItemSubClass.WeaponSwingSize` as `SwingType`, crit). wowdev.wiki/DB/WeaponSwingSounds2: SwingType "match with ItemSubClassRec::m_WeaponSwingSize". Bare hands swing Light (`0x623892`); a held non-weapon nothing.
  - **Dagger and Fishing Pole (size 8): unknown.** 1.12 plays nothing past its three types (`0x457f63`); retail's `SwingType` enum is 0-5 (Light, Medium, Heavy, Agile, Pierce, Large Monster: WoWDBDefs `WeaponSwingType`). Size 8 and types 3-5 both arrive in 7.3.5 (wago.tools history; 3.4.3 has Dagger 0). Nothing maps 8, so a dagger swooshes only when it misses. The Agile or Pierce kits would be a guess.
- Impact (`0x6247d0`): the `WeaponImpactSounds` row of the attacker's (`WeaponSubClassID`, `ParrySoundType`, `ImpactSource`), its `ImpactSoundID` or `CritImpactSoundID` array at the victim's slot.
  - Slots (benilla `weapon_impact.rs:15-25`, and the files of every row): 0 flesh, 1 chain, 2 plate, 3 metal shield, 4 wood shield, 5 metal parry, 6 wood parry, 7 wood, 8 stone, 9 ethereal. Slot 10 (7.3.0) holds `*_hit_leatherarmor_*` files; no known rule reaches it.
  - `ParrySoundType` is the weapon's `Material.Flags & 1` (`0x457e80`; WoWDBDefs `MaterialFlags` 0x1 metal, 0x2 plate, 0x4 chain). Local `Material` (FDID 1294217, layout BE3E0E4C): 1 Metal 1, 2 Wood 0, 3 Liquid 0, 4 Jewelry 1, 5 Chain 5, 6 Plate 3, 7 Cloth 0, 8 Leather 0. Leather and cloth weapons are wood.
  - A player victim presents its chest item's `Material.Flags` (`0x62fb70`): plate slot 2, else chain slot 1, else flesh (leather, cloth). 1.12 reads only its own player's inventory; retail replicates every player's visible items, so every player's chest counts here.
  - A creature victim's `CreatureSoundData.CreatureImpactType` maps through `s_creatureIpactSounds` = {FLESH 0, STONE 8, WOOD 7, ETHEREAL 9} (wowdev.wiki/DB/CreatureSoundData). 1.12 refuses types from 4 (`0x6238f0`), which then land on flesh. **Retail types 4-6: unknown** (137 + 2 + 3 rows; 4 is mechanical models: mechagnomes, golems, Lightforged mech suits; 5 gnomecopter, clickable box; 6 a croc mount, a soulbinder). They land on flesh.
  - A parry strikes the parrying weapon, not crit-tiered: slot 5 metal, 6 wood. Bare hands are not metal.
  - `ImpactSource` (inferred from the files): 1 rows hold the player sets, 0 rows the `*_npc_*` and pre-revamp sets. Players swing 1, creatures 0. A subclass without the exact row takes its closest row: same source first, then same parry material.
  - **`Pierce*` columns: unknown.** They arrive in 7.3.0 with `ImpactSource`; 12 of 45 rows set them, nearly all equal to the plain columns (rows 2, 3, 10, 213, 226 differ in a slot or two). Not played.
- Bare hands strike with the display's `CreatureDisplayInfo.UnarmedWeaponType` subclass (11 Bear Claws, 12 Cat Claws). -1 (120,471 displays) is Fist Weapon (13), 1.12's unarmed row.
- `Item.Sound_override_subclassID`, when set, replaces the weapon's subclass.
- Vocals roll a chance (`0x623520`: `MulHi32(101, rand)` in 0..=100 passes at most the class threshold, so P = (t + 1) / 101; benilla `kit.rs:150-174`):
  - Exertion: the attacker's `SoundExertionID` when the swing arrives, unless it missed (`0x62476a`: victimState 0), 70 for a creature and 35 for a player. A crit always plays `SoundExertionCriticalID` (no fallback: Human 49 sets none).
  - Injury: the victim's `SoundInjuryID` when a swing lands a hit, 60 for a creature and 30 for a player; a crit always, `SoundInjuryCriticalID` (or `SoundInjuryID` when 0: Human 49's injury kit 2942 holds the `woundcrit` files).
  - `SoundDeathID` when an NPC's death clip starts (wowdev `$DTH`: m_soundDeathID "is just always triggered as soon as the death animation plays").

**Worked example (12.1.0.69933, core test `godot/core/tests/melee_sounds.rs`).**

| Case | Chain | SoundKit | Files |
|---|---|---|---|
| Warrior swoosh | Worn Shortsword `Item` 25 → Sword (7) → WeaponSwingSize 1 → SwingType Medium | 235 (236 crit) | 1302596-1302605 `fx_whoosh_medium_revamp_01-10` |
| Warrior hit on a Kobold Vermin | row 8 (sub 7, metal, player) × CreatureSoundData 5042 impact type 0 → index 0 | 53248 (53249 crit) | 1247339-1247348 `1h_sword_hit_flesh_01-10` |
| Warrior parried by the kobold's staff | row 8 index 6 | 53263 | `1h_sword_hit_wood_parry_01` |
| Kobold swoosh | `Item` 5276 → Staff (10) → size 2 → Heavy | 237 (238 crit) | 567936, 567943, 567941 `mwooshlarge1-3` |
| Kobold hit on the warrior | row 10 (sub 10, wood, creature) × Human 49 impact 0 | 61562 (61563 crit) | 1394207-1394212 `staff_wood_npc_hit_flesh_01-06` |
| Kobold parried by the sword | row 10 index 5 | 61557 | `staff_wood_parry_09` |
| Kobold wound / crit / death | display 10913 → model 8379 → CreatureSoundData 5042 | 53725 / 53726 / 53727 | 1255506-1255513 `mon_kobold_v2_wound_01-08` |
| Warrior wound / death | CreatureSoundData 49 | 2942 / 2944 | 16 files incl. `humanmalemainwoundcrita` 542371 |
| Blackrock Worg (49871) swoosh, hit, parried | display 40147, no item → Light; Fist (13) row 13 | 233; 1014; 1019 | `fx_whoosh_small_revamp_*`; `unarmedattacksmalla`, `unarmedparrymetala` |
| Miss or dodge | sword (1H) / staff (2H) | 7080 / 7081 | `fx_misswhoosh_revamp_*` |
| Worn Dagger (`Item` 2092) connects / misses | Dagger (15) → size 8 | none / 7080 | |
| Kobold hit on a plate / chain / leather chest | `Item` 3242 / 285 / 60 → row 10 slot 2 / 1 / 0 | 61561 / 61567 / 61562 | |
| Leather dagger (`Item` 111415) by a creature | Material 8 → wood → row 22 | 1151 | |
| Hit on display 19162 (CreatureSoundData 2431, impact type 4) | → flesh, row 8 slot 0 | 53248 | |
| Kobold / Human exertion | CreatureSoundData 5042 / 49 | 53723 (53724 crit) / 2941 (none) | |
| Worg wound / death | CreatureSoundData 2482 | 11908 / 11910 | |

The live Northshire content has no Kobold Vermin (retail phase: Blackrock Worg, Invader, Spy, Goblin Assassin), so the live fixture fights a Blackrock Worg.

**Live proof (2026-09-30).** `godot/tests/melee_sounds_live.gd`, private game-server `c47217b` on UDP 5097 (fresh redb, shared-protocol `aa848af`), Human warrior `Fbmelee` with the Worn Shortsword (granted: a fresh character spawns with no equipment) next to a Blackrock Worg; exit 0, log `data/diagnostics/melee-sounds-2026-09-30/fixture.log`.
- Warrior swings swoosh 235 (`fx_whoosh_medium_revamp_*`, FDIDs 1302597-1302605) and land 53248 (1247344, 1247347) with the worg's wound 11908 (559528-559532); gaps 89-92 ms against Attack1H's 100 ms.
- Worg swings swoosh 235 and land 1014 (567919-567928) with the warrior's wound 2942 (951376-951390, 542369); gaps 54-154 ms (longest frame 0.48 s).
- The warrior's Avoided swing at 18.643 swooshed (1302597 at 19.046) with no impact.
- An earlier run on the same revision logged the worg's death 11910 (559527); that run had no avoided swing in 47 events.
- A first-use sound starts when its file finishes loading (async asset loader), so its logged start can trail the event: one swoosh started 72 ms after its own impact.

**Not modelled:** blocks (the server sends a block as MeleeDamage, so the shield slots are unreachable), crits (the server sends a crit as MeleeDamage, so `CriticalHit` is handled but never arrives), 1.12's natural-weapon `$AH0-3`/`CustomAttack` impacts, its bus caps, the half-volume swoosh under `HITINFO_MISS`, and its suppression of creature vocals under a server-pushed sound.

## Asset loading (`godot/rust/src/spell_assets.rs`, `godot/core/src/asset_loader.rs`)

Kit models, missile models and kit sound files load on two `spell-assets` worker threads. Nothing on the main thread waits for them.

- **Worker:** local-CASC extraction (`cache_model_files`, `cache_model_textures`, sound `ensure_cached`), the M2/skin/skel/`.anim` parse (`read_model_file`, which makes no engine calls), and BLP decode (`blp::decode_gpu`) of the model's batch and particle textures. A sound's Ogg bytes are read and checked for `OggS`.
- **Main thread:** `SpellAssets::update` collects results each frame. Arrived models get their textures uploaded into the shared texture cache (`material::insert_shared_texture`) and their particles set up, within a 4 ms budget per frame (at least one model per frame). Godot objects are created as before: `build_model`, particle placement, and `AudioStreamOggVorbis::load_from_buffer` at play time.
- **Priority:** a load a kit needs now goes ahead of prefetches. A prefetch still queued moves up when a cast needs it (`Priority::Now`/`Later`).
- **Failures:** each failed asset is logged once when it arrives (`godot_error!`). Every kit that then uses it reports `Spell {id} kit {id}: …`.
- **Late assets (this client's rule):** a kit whose model or sound file is still loading starts it on arrival, at the point of its timeline the kit has reached, as if it had started on time. A one-shot model joins its start clip, end clip or particle tail (`phase_at`). A held model joins its Hold loop. A sound starts that far into the file, and a loop wraps (`late_offset`). A one-shot already over is not shown and is logged ("arrived … late, after it would have ended"). A missile flies on schedule and shows its model once loaded, and its impact keeps its time.
  - Retail's rule is undocumented. The wow_client reimplementation keeps a late model's sequence start at request time (`src/gx/m2.c:2966`: `instance->sequence_started = global_time;`, set before the model loads), which is the same rule. WebWowViewerCpp instead starts the animation at arrival (`m2Object.cpp:1146` returns early while unloaded).
- **Prefetch:** once the catalog is loaded and the local player is replicated, every known spell's visual (for the player's race, class and weapon) has its PrecastStart, ChannelStart, Cast, Impact, AuraStart and AuraEnd kit models, sound files and missile queued as prefetches. No retail source for spell-asset prefetching was found; retail's `preloadPlayerModels` CVar covers racial models only (warcraft.wiki.gg Console_variables). A weapon that replicates after the prefetch can resolve another visual, which then loads when it is first cast.
- **Automation:** `spell_visuals_state()` reports `assets_pending`, each sound's `late` (seconds after its kit asked for it), and `frame_ms`, the main-thread time spell visuals took in the last frame (`SpellGo` handling plus the per-frame update).

### CASC startup initialization (source audit, 2026-09-30)

`c0165d28` moves process-wide resolver initialization ahead of asset-using client startup. `GameClient::init` starts a named `casc-startup` thread; `AssetStartup::start` calls the shared local resolver's public `initialize()` there. This initializes resolver state, not the spell catalog or every spell asset; their workers and prefetch remain separate.

`ready` configures display/focus without waiting for CASC. Each `process` polls the worker: while pending, it finishes physical-input bookkeeping and returns before normal client steps. Input handlers also return while startup is pending. `AssetStartup::poll` checks `is_finished` before joining and delivers completion once; the main thread does not join a running initializer.

Only successful completion clears the pending gate and resumes sound initialization, startup intent (including attaching the asset-backed login UI and opening the requested screen), then UI-scale synchronization. Worker-spawn errors, initialization errors and worker panics reach the startup error path, which logs `Cannot initialize client: …` and requests exit code 1. There is no alternate startup path on failure.

**Evidence boundary:** this is a source audit of `asset_startup.rs`, `lib.rs` and `startup.rs`, not a live startup-latency measurement. Worker tests in `asset_startup.rs` describe pending/non-caller-thread execution, one-shot completion, error and panic behavior; this docs audit did not run them. The historical first-use measurements below predate this explicit startup gate and do not prove its latency, rendered readiness, or elimination of later terrain/creature/equipment extraction stalls.

**Live A/B (2026-09-30, `data/diagnostics/firstload-2026-09-30/ab/`).** Back-to-back first-use paladin runs under the same machine load (load average 11-33) used game-server `c47217b`, shared-protocol `aa848af`, a fresh redb, UDP 5094 and `SPELL_WORLD_TIMEOUT_S=0`. B is the engine at `e0000dd3`. C is the same build with the startup worker doing nothing (`initialize()` not called). A is master `73042fbc`, which already had both.
- **Where the CASC init lands.** In C (runs C1, C2) the first extraction, character-select texture 948080, initialized CASC inside the main-thread "Account" step at world entry. In A and B (A1, A2, B1-B4) it ran on the `casc-startup` worker before any client step. Startup frames kept a 0.6-3.8 ms median with a 7-89 ms maximum while it ran.
- **First Flash of Light.** It passed in B1-B4, C1, C2 and A2. Spell visuals took at most 5.1-18.7 ms of any frame, and the precast lasted 1.497-1.620 s for 1.45-1.5 s. A1 failed: a 1018 ms "World objects" frame inside the precast cut it to 0.750 s on the client clock, and that frame spent 52.7 ms on spell visuals.
- asset-resolver `833a70f`: a failure to warm key-aware archive access is logged, and `initialize()` still succeeds. Only encrypted fallback reads need that access, so the client's startup gate no longer exits over it.

**Historical measurements (2026-09-30, first use; before the explicit startup gate; debug build; machine load average 12-35 from other agents' clients and builds).**
- **Before** (base `bba70f53`, `data/diagnostics/firstload-2026-09-30/before-*.log`):
  - The first CASC extraction initializes the resolver on the main thread: TACT keys plus the 1,931,507-entry resolution cache took 1548 ms and 1654 ms. It hit at world entry (an NPC aura's sound 569423 through `sync_casts`). In the earlier `paladin-first-use/` run it hit at the first Flash of Light.
  - Per file, extraction on the main thread took 0.6-40 ms for sounds, 1.4-33 ms for model+skin and 2.5-34 ms per model's textures. Parsing took 0.7-1.6 ms per model (`read_model`). Godot creation took 0.6-17 ms (`build_model`, including BLP decode and listfile lookups), 1.6-18 ms for particle placement, and 0.5-0.8 ms per Ogg stream.
  - Whole calls: `SpellGo` 45-59 ms, per-frame advance 27-86 ms, HoJ `sync_casts` 36 ms. Under load the "Spell visuals" frame step took 117 ms and 283 ms during the first Flash of Light.
- **After** (`data/diagnostics/firstload-2026-09-30/after-*.log`): the prefetch extracted 175 files on the workers after world entry. The first Flash of Light, Judgment and Hammer of Justice sounds all played with `late=0.000`. Across the loaded runs the largest spell-visual frame share during Flash of Light was 30.4 ms, and the precast lasted 1.493-1.573 s on the client clock for a 1.500 s cast. The final run after merging master (`after-final-merged.log`, load average about 20) showed a 45.0 ms pre-press median, a worst frame of 54.8 ms and at most 4.3 ms of spell visuals per frame. Its precast lasted 1.512 s for the 1.450 s left at first sight, and the fixture exited with `SPELLCAST_ANIM_DONE`. The CASC init ran on a worker (its first extraction was a prefetched kit model).
- **Other main-thread stalls** (not spell visuals; reported here, fixed in [world-entry stalls](../investigations/world-entry-stalls.md)). Timings are from the 8 A/B runs, as frame steps of 50 ms or more:
  - **"World objects" step** (ADT doodad/WMO spawning, budget `WORLD_OBJECT_BUDGET` 8 ms): 8-17 frames per run over 50 ms, a median of 73-158 ms and a maximum of 281-1018 ms. Earlier runs at load average 30 had 50-1074 ms, and `world_objects.pending` never reached 0 within 600-900 s in base or branch.
  - **"Account" step at world entry:** one frame of 17.3-86.6 s (A1 18.3 s, A2 30.1 s, B1 17.3 s, B2 24.3 s, C1 23.2 s, C2 86.6 s, B3 81.6 s, B4 27.7 s). This is the longest frame of every run. Other Account frames reached 0.1-1.5 s. It appears with and without the CASC gate.

**Historical first-use fixture (retired 2026-10-06).** The former `scripts/agent/first-use-data.py` isolate/reset recipe used slot-local assets. It now refuses both actions: fixed slots retain [shared canonical data links](../../remote-builds.md#shared-worktree-data), and reset through those links would delete canonical assets. The measurements below remain historical; do not use the old recipe on a warm slot. The Flash of Light kit assets are models 2467327, 2470733, 1237495-1237497 and textures 2062922, 2447763, 1114588, 942427, 1114590-1114592. `spellcast_anim.gd` with `SPELL_SCENARIO=paladin` then requires the following from the press through the loops stopping:
- no frame spends more than `SPELL_FRAME_SLACK_MS` (50) on spell visuals;
- when the world had settled, no frame is longer than the 120-frame pre-press median plus the slack;
- the precast lasts the replicated cast time within 0.1 s plus two median frames.

Run with `SPELL_WORLD_TIMEOUT_S=0` when doodads cannot finish streaming (only the spell share is then required). Passed on 2026-09-30: private game-server `b85943c` on UDP 5094, account `fb_firstload`/Fbfirstpal (level-10 Human paladin at `-8969.78 -154.5 81.6`).

## Proof (2026-09-29)

**Behavioral tests:**

- `godot/core/tests/spell_visual.rs`: Slam 1H/2H visuals, clips and impact model; Battle Shout roar, base and buff; Victory Rush by weapon; Frostbolt precast, hands, release and missile.
- `godot/core/tests/m2_particles.rs::keyframed_emission_follows_the_playing_sequence_time`.
- `godot/rust/src/animation/action_tests.rs` and `world_combat.rs` tests.
- `godot/core/tests/m2_events.rs`: SpellCastDirected `$CSL` at 200 ms on HumanMale/HumanFemale HD. `action_tests.rs`: `cast_clip_releases_missiles_at_its_release_event` (awaiting through frame 11 at 60 fps, released by frame 13) and `stopping_the_cast_clip_before_its_event_stops_awaiting_the_release`. `spell_effects_tests.rs`: travel time = distance / speed.
- Server test `spell_go_reaches_every_client_replicating_the_caster_with_its_hit_units`.

**Live fixture:** `godot/tests/spellcast_anim.gd`, run in a headless cage against a private server (UDP 5077). It covers a level-10 Human warrior (Worn Shortsword and shield) and `SPELL_SCENARIO=mage` (level-10 Human mage). Videos and stills are in `data/diagnostics/spellcast-anim-2026-09-29/`.

| Scenario | Observed |
|---|---|
| Warrior | Attack1H 17 swings, dummy CombatWound 9, Slam 818 with impact 1283017 on the dummy, Battle Shout BattleRoar 55 with 1138011 and 6194303 on the warrior |
| Mage | ReadySpellDirected 51 with hand models 1598571, SpellCastDirected 53, missile 1598570, impact 1599028 with the dummy's wound 9 |

**Auto-attack re-recording (2026-09-29b).** Before the fix, the server started auto-attack on every target change. Tab-cycling the mage swung unarmed (16) at each dummy it selected, which wounded them (9). With `AttackSwing`-only auto-attack, the fixture now:

- waits 4.5 s after Tab-targeting and requires no melee swing (16-19) by the player, no wound or crit (9/10) on any dummy it selected, and no auto-attack victim;
- has the warrior right-click the dummy in melee range (`AttackSwing`; the drawn-triangle pick chooses the dummy, and the warrior's own body still picks the warrior), stop with Escape (no swing for 4.5 s), reselect with a left-click (no attack), and restart with its Attack action (88163);
- requires the mage to show no swing and no dummy reaction until Frostbolt's impact.

Private server UDP 5079, game-server `23b9688`; mage at game-engine `f64ea296`, warrior at `9cb2d3a1`; both exit 0.

| Scenario | Observed |
|---|---|
| Warrior | Nothing during selection; right-click: Attack1H 17 and CombatWound 9; no swing after Escape; Attack 88163 swings again; Slam 818 with impact 1283017, Battle Shout 55 |
| Mage | Actions seen: player {51, 53}, dummy {9} only after the impact |

Videos (1x and half speed), stills and 2 fps contact sheets are in `data/diagnostics/spellcast-anim-2026-09-29b/`.

**Missile release timing (2026-09-29c).** Before this change the missile launched on `SpellGo`, while the hands were still at the chest, and hit before the arm thrust.

- The fixture now requires Frostbolt's `SpellGo`-to-release delay to be 200 ms (+1 frame at 15 fps) and its flight to be distance / 35 yd/s (+1 frame).
- Run: private server UDP 5083, game-server `23b9688`, fresh DB, account `fb_missile`, level-10 Human mage `Fbmissile` at (-8969.78, -154.5, 81.5). `SPELL_CAMERA_DISTANCE=9 SPELL_ORBIT=1.25`, `--write-movie --fixed-fps 30`. Exit 0.
- Result: `release_delay=0.233 distance=7.68 speed=35.0 flight=0.233 expected=0.219`. The 7.68 yd flight really lasts 0.22 s, so the fast-looking flight matched `SpellMisc.Speed`. The earlier problem was the launch time.
- Frames (30 fps, `release-sheet-1836-1859.png`):
  - 1845: `SpellGo`; the server's damage number 101 appears.
  - 1848: hands at the chest.
  - 1849-1850: the arm thrusts.
  - 1851: the missile leaves the hand, pointing at the dummy.
  - 1852-1857: flight.
  - 1858: impact 1599028 on the dummy.
- The damage number showing 13 frames before the impact was the server's same-tick damage at the time of this capture (fixed in game-server `fa5e689`; about 200 ms early remains, see Server timing). Not re-captured.
- Evidence is in `data/diagnostics/spellcast-anim-2026-09-29c/`: `mage-frostbolt-1x.mp4` (release at about 61.5 s), `mage-frostbolt-halfspeed.mp4` (about 123 s), `mage-fixture.log` and `stills-mage/`.
- Root `cargo test -p game-engine --lib m2_` passes 92/92, including `m2_event::tests::human_male_hd_cast_clips_fire_their_release_events` (`tests/unit/asset/m2_event_tests.rs`: 53 fires `$CSL` bone 209 and `$SCD` bone 215 at 200 ms, 54 fires `$CST` at 200 ms, 51 fires nothing). Log: `root-m2-tests.log`.
- The Godot-workspace tests later ran on Depot (see Frostbolt kit sounds).
- After merging master (`81a7ce02`), a real-time run (no movie, Depot build) passed with `release_delay=0.219 distance=7.71 flight=0.221 expected=0.220` (`final-merge/`).

**Frostbolt kit sounds (2026-09-29).** The mage fixture now requires Frostbolt's four SoundKits, with the right FDID range, unit and looping flag, at their events:
- the precast pair with the cast bar;
- 85502 at `SpellGo`;
- 85503 at the missile's landing;
- no precast-loop player left once the cast resolves.

Each time is checked within two of the longest frames since the press.

- **Real-time run** (`sounds/mage-fixture.log`, exit 0):
  - press at 197.533;
  - 85500/85501 (1631390 looping, 1631392) at 197.669;
  - 85502 (1631381) at `SpellGo` +0.000;
  - 85503 (1631386) on the dummy at +0.540, which is release 0.291 + flight 0.250.
- **`--fixed-fps 30` run** (`sounds-fixed30/mage-fixture.log`): cast sound exactly at `SpellGo` (108.224), impact exactly at release + flight (108.690).
  - That run failed the fixture's own "no dummy reaction before the impact" check. In movie mode the real-time server resolved the 1.75 s cast one movie frame after the precast, so the missile landed during the fixture's 20-frame precast wait.
- Real-time runs failed that same check 3 times out of 6. In those runs the client clock showed 0.03-0.14 s from the precast kit to `SpellGo`, against a 1.75 s cast. **Cause: a main-thread catalog build at the first cast** (2026-09-29, `data/diagnostics/spellcast-anim-2026-09-29c/`).
  - **Server timing is right.** The client logs the wall time at which it first sees `CastState` and `SpellGo`. When the catalog cache was fresh, `CastState` → `SpellGo` took 1.771 s wall (`elapsed` 0.000 at first sight).
  - **When the catalog cache was stale,** the same gap was 25.3, 26.3 and 29.8 s wall, but only 0.07-0.10 s on the client clock.
  - **eu-stack of the main thread** during that gap, sampled every ~4 s for 30 s, is in `SpellEffects::catalog` → `SpellVisualCatalog::load` → `build` (`Table::read`/`parse_csv_line`, `read_speeds`, `read_sound_kits`). The first `CastState` asked for the catalog, and the cache missed, so the client rebuilt it from the CSVs inside one frame while the whole cast resolved.
  - **The cache missed every run** because checkouts share `data/cache/spell_visuals-12.1.0.69933.bin`. This branch writes format 5 and master clients write format 4, so each rebuilt over the other: the file held format 4 (first byte `04`) right after a master client ran.
  - **The client clock shows ~0.1 s for a ~26 s frame** because Godot 4.7.2 drops time from the process delta past `max_physics_steps_per_frame` physics ticks (`main/main.cpp:4955-4958`: `process_step -= (advance.physics_steps - max_physics_steps) * physics_step`; the default of 8 gives 133 ms). That is why `longest_frame` read 0.13-0.15 s.
  - **Fix** (client):
    - The catalog loads on a worker thread from client start.
    - Its cache file is named per format (`spell_visuals-12.1.0.69933-v5.bin`), so branches no longer rebuild over each other.
  - A real player would also hit a multi-second hitch at their first cast after any CSV update (a cold cache), since the build ran on the main thread.
  - Sound playback costs 1-1.5 ms per start (instrumented run), so it is not the cause.
  - The fixture checks now use the effects clock, not frame counts:
    - Dummy reactions must come after the landing.
    - The precast sounds must start with the replicated `CastState`.
    - Every tolerance is two of the longest frames since the press.
- **Tests (Depot `--test -p game-engine-godot --lib`, `depot-godot-lib-tests.log`):** `action_tests.rs` (8, with the two release tests), `spell_effects_tests.rs` (2) and `spell_sounds_tests.rs` (2) pass. The library run has 64 other failures, all reading `data/` files the Depot snapshot does not stage (e.g. `Emotes.csv`, `NameGen.csv`). `--test -p game-engine-core --test spell_visual --test m2_events` passes 5/5 + 1/1 (`depot-core-tests.log`), including `frostbolt_kits_play_the_frostbolt_precast_cast_and_impact_sound_kits`, once SoundKit/SoundKitEntry are staged in `godot/test-assets.txt`.

## Polymorph (2026-09-29)

The server (game-server branch `polymorph`, see its auras wiki "Crowd control") turns a Polymorph 118 target into the Polymorphed Sheep by changing its replicated `ModelDisplay` (TRANSFORM 56 → template 16372, display 856 or 857) and restores it when the aura ends. The client needs no Polymorph-specific code:

- `world.rs` `sync_unit_visual` rebuilds only the visual under the same unit node, so position, facing, selection and nameplate stay; the sheep plays Stand 0 and Walk 4 from the replicated `CreatureMotion` (the server walks a confused creature within 2 yd).
- The target circle is resized when the target's pick box changes (`targeting.rs` `TargetCircle.shape`), so it fits the sheep and then the humanoid again.
- A creature model holds only the virtual items whose slot attachment it has (`assets/creature.rs` `held_items`): the sheep holds none of the spy's weapons (inferred from the retail client, which shows none), instead of logging missing-attachment errors.
- The poof is Polymorph's own impact kit: model 166650 on the target (and 166524, 1709417 on the caster), played from `SpellGo` like any kit. There is no separate transform effect in the data.
- Fixture API: `unit_display(id)` → `display_id`, `visual`, `animation`, and for an NPC `animation_rate`.
- Follow-up fixes (2026-09-29, branch `polyfix`):
  - Nameplate hostility: a non-friendly unit with the local player on its replicated `UnitThreatList` gets a (1, 0, 0) health fill, as `considerSelectionInCombatAsHostile` (Blizzard_NamePlateFrameOptions.lua:30, :53; CompactUnitFrame.lua:674). The neutral spy's plate turns red on the pull and stays red while it is a sheep (it keeps the mage on its threat list with no target). The list also counts as "fighting the player" for plate visibility (`in_combat_with_player`). The plate name and the TargetFrame reputation colour are not coloured.
  - Level scaling: the TargetFrame shows a tuned creature at its level for the viewer (`level_for_viewer`, as `UnitEffectiveLevel`; TargetFrame.lua:266-282 shows the skull only when the effective level is not positive) and its replicated native health pool times `GetHealthMultiplierForTarget` (ExpectedStat creature health at that level over the native level, `creature_health_scaling_data`, default-expansion rows only). The Blackrock Spy (ContentTuning 73, levels 1-30, native 30) showed "??" and 4379 to the level-10 mage; it now shows 10 and 377 / 377.
  - Clip pacing: an NPC's walk and run clips play at its replicated `MovementSpeed` over the M2 sequence `movespeed` (`movement_animation_data::locomotion_playback_rate`). The Chilled spy runs at 3 yd/s on a Run authored at 7 yd/s (949470.skel), rate 0.43; the sheep walks 2.5 yd/s on a Walk authored at 1.11 yd/s (1377131.m2), rate 2.25. Before, every clip played at 1: the chilled spy's legs moved 2.3× too fast, the sheep's 0.44× (sliding). The rate formula is inferred from the sequence `movespeed` field; no client source was checked.

**Live fixture:** `godot/tests/polymorph_mob.gd` (env `GODOT_TEST_SERVER`, `POLY_ACCOUNT`, `POLY_CHARACTER`, `POLY_SHOTS`, optional `POLY_GRAB`). Private server UDP 5081 (game-server `7742201`), a fresh level-10 Human mage at `-8966.63 -194.0 80.0`, 12 yd south of Blackrock Spy 20279977 (humanoid, level 1-30 scaled). Sequence, all asserted: Tab to the spy; Frostbolt pulls it and it swings (Attack1H 17, the mage's CombatWound 9); Polymorph shows its cast bar, then display 856/857 appears within 2.5 yd of the spy, still selected with its ring; for 10 s the sheep plays only Stand/Walk and never swings; a second Frostbolt breaks it: display 36654 returns and it swings again. Exit 0 at game-engine `8f9a2730`.

Recordings in `data/diagnostics/polymorph-2026-09-29/`:
- `polymorph-1x.mp4`, `polymorph-halfspeed.mp4`, `contact-sheet.png`, `stills-movie/`: Movie Maker (`--write-movie --fixed-fps 30`). The client renders about 8 fps here, and Movie Maker steps 1/30 s of game time per frame while the server runs on wall-clock time, so server events come about 3.6x early in the video: the 10 s sheep phase lasts about 3.7 s and the 1.7 s cast bar only partly fills.
- `polymorph-realtime-1x.mp4`, `polymorph-realtime-halfspeed.mp4`, `contact-sheet-realtime.png`, `stills-realtime-grab/`: the same fixture with `POLY_GRAB`, one JPEG per 100 ms of wall-clock time; timing is true, motion is choppy (about 8 fps).
- `stills-realtime/`: an earlier run with the camera behind trees, which shows the full Polymorph cast bar.

**Recording with audio (2026-10-01, `data/diagnostics/polymorph-2026-10-01/`).** `POLY_GRAB` now grabs the first frame of every 1/30 s wall-clock slot (JPEG encoding on `WorkerThreadPool`), records the Master bus with an `AudioEffectRecord` from the first frame on (`audio.wav`), and prints fixture events and spell sounds with `t=` on that timeline. `scripts/agent/grab-video.py` muxes it into a 30 fps H.264 + AAC MP4 and writes timing, per-event audio RMS and a contact sheet. The client needs a mixing audio driver: run Godot with `--audio-driver PulseAudio` and `PULSE_SINK` set to a `pactl load-module module-null-sink`, so nothing plays on the desktop. On game-server 40241f5, a level-10 mage with no chosen spec gets Arcane 62, which replaces Frostbolt with Arcane Blast. The fixture now sends `set_specialization(64)` (Frost) after entering the world. Findings:
- The grab keeps up with rendering, but in-world the client rendered only 5-7 fps in the headless cage while the machine had a load average of about 20. The main thread was CPU-bound and the network/grab threads were nearly idle. Building the `game-engine-godot` crate at opt-level 2 (an experiment, not committed) raised the rate from 5.2 to 6.7 fps.
- Main-thread stalls of over 10 s during streaming time out netcode, and the client re-enters the world with a new player entity.
- The spy chases along the ridge and then fights, turns into a sheep and wanders several yards up in the air above the mage. The 2026-09-30 video showed it on the ground.
- The breaking Frostbolt restores the spy's display (t=33.28) about 0.5 s before the client's impact sound (t=33.77).

**Sounds for every spell (2026-09-29, `data/diagnostics/spellcast-anim-2026-09-29c/sounds-all/`).** The fixture logs each spell's SoundKit, file, unit, source (`kit`, `missile`, `voice`) and start/stop times. Setup: game-server dd45440, shared-protocol d252965, fresh DB, UDP 5083. All three scenarios exit 0.

- **Paladin** (`paladin/`):
  - Flash of Light on self: the precast loop 349350 runs 100.184 → 101.760 (1.58 s; the cast is 1.5 s). At `SpellGo` 101.760 the cast sounds 349352 and 349351 and the impact sounds 349357 and 349355 play.
  - Judgment on the dummy: cast 218258 and 349488 at 111.308. The missile's travel sound 53649 starts at release 111.510 and is logged stopped at 111.744. The impact sounds 218257, 221597 and 224414 play at the landing, 111.718. The stop is logged one frame late: the player is freed with the missile node, and the next frame records it.
  - Hammer of Justice: cast 53854, impact 221582, and the stun aura's loop 349372 on the dummy from 113.518 to the aura's end at 118.553.
- **Mage** (`mage/`):
  - Frostbolt: precast loop 85500 from 53.234 until `SpellGo` 54.879, cast 85502, impact 85503 at 55.334 (flight 0.229 s).
  - Frost Nova: cast 350096. On each of the 8 rooted dummies, loop 350097 and 350098 run 56.414 → 61.394, then the aura-end sound 85938 plays at 61.394.
- **Warrior** (`warrior/`, Worn Shortsword and shield, 2 yd from the dummy):
  - Slam: 57845 on the warrior, 60935 on the dummy.
  - Battle Shout: 114049 and the warrior's voice 58088 (source `voice`).
- **First-use run** (`paladin-first-use/`): the precast lasted 0.58 s on the client clock. The first use of each model and sound file extracts it from local CASC on the main thread, and that frame froze.
- **Earlier "dummies missing" runs (19:05-19:45)** were a protocol split.
  - shared-protocol d252965 (18:47) registered a new replicated component, `UnitThreatList`. Clients built after it ran against a server built at 18:2x with 2cf99a1.
  - The connection passed lightyear's check, which reported only "message protocol" mismatches when it failed earlier. The server logged "Granted immediate visibility for 81 nearby entities", but the client kept 1-8 units.
  - The same client passed against servers 9b4d1bd and c542b6d once both sides were rebuilt on d252965.
  - Rebuilding server c542b6d on 2cf99a1 reproduced the failure against a d252965 client: 2 units, no protocol error.
  - The server ticked 20/s in the bad runs, so machine load was not the cause.
  - An unmatched component registry is not caught at connect.

## Local specialization selection (2026-10-07)

Contract: [spell visuals](../../specs/spell-visuals.md). DB2 evidence below is from local-CASC build `12.1.0.69933`; no downloaded tables or assets.

`SpellXSpellVisual.CasterPlayerConditionID` points to `PlayerCondition.ChrSpecializationIndex`. It is a signed index (`-1`: unrestricted), not a `ChrSpecialization.ID`. Match against the primary specialization's **zero-based `ChrSpecialization.OrderIndex`**. `SpellXSpellVisual` has no direct specialization column in this build; the condition selects the visual, whose `SpellVisualEvent.SpellVisualKitID` selects the kit.

Sources: [WoWDBDefs PlayerCondition](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/PlayerCondition.dbd), [ChrSpecialization](https://github.com/wowdev/WoWDBDefs/blob/master/definitions/ChrSpecialization.dbd), and [TrinityCore ConditionMgr::IsPlayerMeetingCondition](https://github.com/TrinityCore/TrinityCore/blob/master/src/server/game/Conditions/ConditionMgr.cpp#L2846-L2855) (checked 2026-10-07). The reference compares `spec->OrderIndex != condition->ChrSpecializationIndex` only when the primary-spec lookup succeeds. Therefore missing specialization **skips** the comparison; it does not imply OrderIndex 0. This is source-backed Retail-model inference, not a direct Retail login capture. [Whoa](https://github.com/whoahq/whoa#readme), listed in the [client reference catalog](../reference/open-source-wow-clients.md), targets 3.3.5a and supplies no Retail `ChrSpecializationIndex` behavior; it is not evidence for this condition.

Runtime: the account's existing `SpecializationChanged` updates `PlayerSpells.spec`. Before `SpellGo` and frame cast synchronization, the host supplies the local unit ID and specialization ID to `SpellEffects`. Its visual catalog maps the ID to DB2 OrderIndex; only that caster gets the index. Precast/channel, Cast/Impact, aura and missile resolution share this path. Changing local identity or specialization clears the prefetched-spell set so the next prefetch requests the newly selected kits. Known Initial specialization (warrior ID 1446, OrderIndex 4) is distinct from an absent snapshot. The metadata is cached with the visual catalog, avoiding a dependency on spellbook HUD loading.

### Slam 1464: same two-handed sword, different spec

`Item.SubclassID`8 is a two-handed sword. Current chain below is verified2026-10-15 against active local-CASC12.1.5.70391; it supersedes69933's51946/62428 expectation without changing specialization selection.

| Spec | ChrSpecialization ID / OrderIndex | SpellXSpellVisual ID / Priority / CasterPlayerConditionID | SpellVisual | Cast kit / animation |
|---|---|---|---|---|
| Arms | 71 / 0 | 1727 / 3 / 87160 | 190513 | 278884 / 812 |
| Fury | 72 / 1 | 313352 / 1 / 18183 | 97446 | 128672 / 818 CombatAbility1H01 |
| No snapshot | absent | 1727 / 3 / 87160 (spec check skipped) | 190513 | 278884 / 812 |

`PlayerCondition` 87160 requires class mask 1, spec index 0 and weapon mask 1312110; 87161 requires class mask 1, spec index 0 and weapon mask 768145 (one-handed weapons). Condition 18183 requires class mask 1 and spec index 1, without a weapon requirement. The unrestricted two-handed row 313354 (condition 64724, priority 0) loses to the matching specialization row. Both visuals now use impact kit278885: events561992/230297 target4, type2 kit effect789206→model attach638041→effect name25213/model1283017 at attachment15. Type1 effect789205 is not a model attachment; the initial refresh probe misclassified it and was corrected without changing runtime. Cast event561991 selects kit278884 for Arms; effect789202→SpellVisualAnim434904→AnimKit7583→segment14620 selects animation812. Fury's cast event230296/kit128672→effect320219→SpellVisualAnim373261→AnimKit8451/segment16259 still selects818. The known Initial OrderIndex 4 instead reaches unrestricted row 313354, producing the same two-handed kit as no snapshot by a different condition path.

Behavioral proof is in the [contract's tests](../../specs/spell-visuals.md#tests-asserting-this-spec): local spell state before the snapshot and Arms→Fury transitions, actual DB2 ID-to-index resolution, same-weapon kits, and remote identity rejection. Native raster/live proof is not claimed; the existing capture fixture requires a live server and no offline spec cast path was found.

## Area trigger ground visuals (2026-11-05)

A replicated `SpellAreaTrigger` carries the persistent ground art, not the cast kit. The art
is authored as a **display kit** (`SpellVisualEvent` `StartEvent` 9 -> `EndEvent` 10), which
the trigger holds for its whole lifetime:

| Spell | Display kit | Cast/burst kits | Effect model / `EffectRadius` field |
|---|---|---|---|
| Death and Decay 43265 | 243682 | 243680, 243681 | 36976 (1522961, field 0) |
| Consecration 26573 | 59234 | 59536 | 34171 (1248077, field 8) |
| Flamestrike 2120 | none authored | 265776, 265781 | 27593/27921 (1387770, 1387771) |

Consequences, all measured in the offline preview:

- Replaying only the burst kits (`end` = 13) is what made Consecration invisible: its burst
  kit 59536 is a small hand-scale model, and its golden circle is 59234.
- **One visual variant (2026-11-14):** Retail picks one `SpellXSpellVisual` row per cast. The
  trigger replica carries no caster, so `area_trigger_kits` shows the highest-priority
  unconditioned row (Consecration 49838, Death and Decay 169120). The conditional rows restyle
  the same disc: Consecration 134795 (kits 187938/189337, `PlayerCondition` 114442: Protection
  10.2 2pc or Sanctification x5) and Death and Decay 173378 (kit 230208, condition 148698:
  Contamination aura). Merging every variant drew 1248077 twice and 1522961 twice, at scale
  1.5 (attach 588913 x EffectName 36976) and 2.25 (AT-SIZE-3's attach 570339 x EffectName 29394,
  which is the Contamination variant's chain).
- DB2 events 9/10 must decode to `DisplayStart`/`DisplayEnd`; they are real
  `SpellVisualEvent` rows, not client-only states. A cached catalog built before that
  decode keeps the old `Other(9)` values, so the cache format has to move with it.
- **VERIFIED, AT-SIZE-3:** `EffectRadius` is stored separately from the creation scalar and allowed-scale range. The export gives field values 8 for Consecration and 0 for Death and Decay; the native effect updater floors the stored field at zero. The inspected chain verifies creation scalars 1/3, attachment factors 1/0.75, allowed ranges 0.5–1.5/1.5–4.5, and transform order, but not a shape radius or the local `trigger_radius / EffectRadius` mesh-scale factor. That ratio remains unsupported and parked until the live shape gate passes. Exact live `k`, `X`, `B`, parent transform, and AreaTrigger shape/curve behavior remain **UNKNOWN**. Evidence: `/syncthing/AgentShared/2026-11-14/wow-decomp/AT-SIZE-3-consecration-dnd.md`.
- The held kits are drape candidates like any other kit model, so they bend onto treads and
  carpets through `drape_ground_effects`; the drape log reports their batch span, discarded
  and steep triangle counts.
- A server pulse is not a re-cast: the burst plays once on first sight and the display kit
  is held from then on (`AreaTriggerVisuals::replays` returns a trigger only when new). This
  matches retail's per-message rule: the force-one-shot (3->13) pass runs only when a server
  `ClientAreaTrigger` message (opcode 0x460002) arrives, and each such message creates a
  fresh burst instance with no cancellation, while per-frame work is only the
  channel/display pass, which de-duplicates on the live instance id so 9->10 rows never
  re-erupt. Our server sends no repeated area-trigger updates, so one burst per trigger is
  the correct client behaviour (decompilation: engine-3d/AT-PASS-CADENCE-AND-DISCS.md).

### Ground drape grid and option — 2026-12-06

The ground drape selects the lowest qualifying horizontal authored plane in each effect model. Plane and normal agreement use float32 precision in model space; world orientation must be horizontal. Godot stores ArrayMesh normals as two octahedral UNORM16 values (pinned Godot `servers/rendering/rendering_server.cpp`, `ARRAY_NORMAL` writer and reader). Recover the two encoded vertical directions before classification, rather than applying an angular threshold. The 0.25 yd grid and 0.02 yd depth bias are render-precision parameters. Barycentric samples are clamped to authored triangle bounds to eliminate float32 border misses. The 64 Ki vertex limit is a resource budget, not an eligibility threshold.

The shared collision query sets the receiver window to one `shared::ground::PLAYER_STEP_UP_HEIGHT` on either side of the collision floor; only a visible render surface inside that window can receive a vertex. This admits render treads below an invisible collision ramp without changing movement's ground-snap rule. The drape log reports signed render-minus-collision offsets in hundredths of a yard, before the bias, and distinguishes absent collision floors from absent visible receivers. A missing collision floor or visible sample removes the affected triangles. Triangles spanning more than one shared step or violating `min_walkable_normal_y()` are omitted. Empty batches have no rendered mesh and retry only when the ground epoch changes. The worker and main-thread paths use the same rules. Nonqualifying geometry and particles retain their authored representation. Graphics exposes `Ground Effect Draping`, default on; changes affect new casts.

Historical proof at pre-remediation commit `957ab728b` (superseded): 42 focused tests and eight private Forever captures passed, but claim 3 failed independent verification because of unsourced thresholds and collision-floor substitution. The strict lower-bound remediation also left visible holes at carpet edges and stairs. Neither historical result is current acceptance.

VERIFIED (private native proof, engine `f23f44155`, server `a4c8fa2d3e`, shared `0802568`): 47 focused tests passed (one fixture capture ignored); native extension, CLI and private server builds passed; eight Forever fixtures passed, and all eight selected screenshots were visually reviewed. Historical missing samples per ground batch, when the lower receiver bound was still `GROUND_SNAP_THRESHOLD` rather than player step height:

| Receiver | Death and Decay (2 × 2,450) | Consecration (12,432) |
| --- | ---: | ---: |
| Full carpet | 0 | 0 |
| Carpet edge | 0 | 167 |
| Steps | 272 | 501 |
| Wall | 29 | 237 |

All remaining misses had collision but no visible hit in the allowed window. The stairs show the effect on both landings and the intervening treads, with narrow gaps still visible; seamless tread coverage is not established. Both wall views show masonry occlusion, with horizontal rail caps inside the receiver window also receiving the effect. Zero entire batches were hidden during these eight cases. Three post-cast ten-frame samples had zero mesh builds; the other first counted sites were creature/scenery meshes or ribbons, not drape work. This is not a complete world-idle rebuild-guard pass.

Full per-batch signed offset histograms, missing counts, screenshot hashes and review notes are in `/syncthing/AgentShared/2026-12-06/ground-drape/snap-window/proof-ledger.txt` and the corresponding case logs and PNGs. The strict-window and rejected attempts remain in the sibling evidence directory. See [graphics contract](../../specs/graphics-effects.md).

#### Karazhan stair receiver window — 2026-12-07

**VERIFIED (asset geometry):** ADT FDID 831451 places WMO 108559 at placement 622229. Its group 4 (FDID 108564) has collision-only ramp faces (MOPY flag 8, material 255) over render-only horizontal tread faces. At reconstructed Death and Decay sample XZ `(-10935.52246, 1974.97998)`, collision face 22686 is at 93.66344 yd and render face 13601 is at 93.27710 yd, an offset of −0.38634 yd. An independent reconstruction using the two logged casts' M2/SKIN grids and WMO mesh bytes finds 273 and 485 missing columns, respectively, all with upward render treads 0.30–0.55 yd below collision. Live counts were 272 and 501; the reconstructed counts are not exact native replay.

**INFERRED:** The collision ramp sits at most one riser above the tread, and walkable stair risers are at most the shared player step height. The previous movement snap bound excluded the tread. A symmetric step-height receiver window addresses that geometric separation without adding a tuning constant or a collision fallback. Grid triangles that bridge risers still fail the existing slope/span rules. **VERIFIED (Retail 70688 decompilation, AT-DRAW-6/7):** `BatchProj` prepares and draws receiver geometry rather than this local sampled grid; exact live receiver selection and full parity remain open.

**VERIFIED (native Forever proof, engine `53d518178`, GS `6e5069947e`, shared `0802568`):** 17 focused core tests pass, native extension/CLI and private server builds pass, and both production stairs fixtures pass. Death and Decay misses fall from 272 to 0 per batch (2,450 samples), with kept triangles increasing from 3,574 to 4,106. Consecration misses fall from 501 to 3 (12,432 samples), with kept triangles increasing from 22,409 to 23,387. Offset buckets above −30 hundredths of a yard are identical to the previous proof, and exactly 272/498 additional receivers fall in the −30 boundary bucket or lower. The remaining three Consecration columns have collision but no visible hit in the new window; their exact cause is **UNVERIFIED**. Slope rejects increase from 170 to 502 and from 275 to 773; the inspected captures show additional tread coverage but not seamless edges. No claim of full Retail parity or a complete idle rebuild-guard pass. See `/syncthing/AgentShared/2026-12-07/drape-stairs/proof-ledger.txt` for the logs, all six reviewed screenshots, and detailed counts.

## Projected ground quads: corrected Retail evidence (2026-11-14)

The 2026-11-05 offline preview records the local renderer's then-current two-texture path. It did not
reproduce Retail's projected three-texture effect. The old claims that slot 2 is unused, authored UVs
supply Retail's projected coordinates, and no shader alpha cut exists are superseded.

1. **VERIFIED, LOCAL PREVIEW:** Hiding Death and Decay's two 4-vertex quads drops the preview from
   202,185 px to 217 px; the 42-vertex radial-texture disc contributes almost nothing. This does not
   describe Retail's draw.
2. **VERIFIED, ASSET:** Slots 0 and 1 do not provide the round alpha mask. Their measured alpha
   profiles are flat or non-radial; Consecration texture 1248078 is opaque across the image.
3. **VERIFIED, DECOMP:** The Retail 12.1.5.70688 resolver selects `Projected_Unlit_Three_Texture`
   for Consecration 1248077 batch 0 and Death and Decay 1522961 batches 0 and 1. **VERIFIED, ASSET:**
   Their slot-2 textures are 1248079, 1603903, and 1612964; all have transparent corners. Consecration
   texture 1248079 has a mottled radial alpha envelope.
4. **VERIFIED, DECOMP:** The inspected pixel payload samples and multiplies all three textures, then
   discards when the product alpha is below 0.1254902. The discard tests sampled alpha, not distance
   from the circle center. **INFERRED:** This payload is the registered effect's implementation; its
   interfaces match, but the decompilation does not directly map the registered IDs to these payloads
   or prove the selected permutations for these spells.
5. **VERIFIED, DECOMP:** The vertex payload takes position and normal inputs, not authored UVs, and
   generates projected coordinates from position with matrix constants. The local builder arm forms
   section coordinates from transformed section positions and the first three authored UVs. It also
   pads a bounds extent with an instance scalar. **UNKNOWN:** Whether the active callback selects that
   arm for every live draw, and the padding scalar's value or meaning.
6. **VERIFIED, DECOMP:** Slots 0 and 1 apply separate texture transforms; slot 2 samples projected
   X/Y directly, without a slot transform. Projected-Z weighting is zero at Z 0 and 1 and reaches one
   from about 1/6 through 5/6. It fades later colour and alpha independently of projected X/Y and does
   not enter the earlier texture-alpha discard.
7. **VERIFIED, CODE:** The local renderer reconstructs two affine rows per projected section from its
   mesh positions and the first three authored UVs. It applies the existing slot-0 and slot-1 matrices
   to projected X/Y and samples slot 2 at projected X/Y directly. This is a local implementation of
   the inspected coordinate behavior; it does not prove that Retail takes the local-builder callback
   arm on every draw. The renderer keeps projected batches out of the shared-material path because
   each section has its own coordinate rows.
8. **VERIFIED, CODE:** The local projected shader multiplies three samples and uses their product alpha for the discard. Its projected case does not use `texture_weights` in the discard and carries projected X/Y only; it has no projected-Z factor. **INFERRED:** If this shader is the inspected Retail payload's implementation, the later projected-Z RGB/alpha modulation is missing locally. The effect-to-payload association is **INFERRED**; the Z-constant upload remains **UNKNOWN**.
9. **VERIFIED, VULKAN TEST:** `projected_ground_mask_pixels.gd` loads the actual Consecration and both Death and Decay batches and their BLPs. Neutralized slot-2 mask renders pass the projected interior/rim and corner assertions. The loaded Consecration material changes 0.66% of fixture pixels; the normalized full-texture material changes 1.33%. These are RGB-threshold diagnostics, not alpha coverage or live acceptance.
10. **VERIFIED, ASSET/TEST:** All eight unique projected-slot BLPs are BLP2 compression 2, alphaDepth 8, alphaType 7 (DXT5), with mipmaps. CPU/GPU decoded RGBA differs by at most one level per texel. With `M2MaterialAnimation` frozen before diagnostic overrides, GPU mipmapped and mip-0 mask renders differ by at most 0.07 percentage points on the RGB-threshold metric; no mip-selection defect is established.
11. **VERIFIED, M2/CODE:** Consecration slot-1 texture weight comes from transparency track 1 and is 0.40000612 in sampled Stand times from 0–10 s. Slot 0 controls the separately sampled mesh opacity. The local projected shader ignores slot-1 weight in its discard; whether Retail applies 0.4 before that cutoff remains **UNKNOWN**.
12. **VERIFIED, M2/CODE:** Consecration's slot-1 texture matrix is animated: its track changes rotation and translation over sampled Stand times, and `WowMaterialAnimation.process` samples changing tracks each frame. A one-time matrix log is not a static effect constant.
13. **VERIFIED, CODE:** Local blend 13 uses `blend_premul_alpha`; the shader premultiplies output colour by computed alpha. The inspected Retail draw state does not establish this mapping for the effect. *Superseded for projected batches by item 16.*
14. **VERIFIED, VULKAN DIAGNOSTIC:** Changing the uniform to GX mode 3 with a `blend_add` render-state variant leaves the loaded-material threshold count nearly unchanged (0.66%→0.65%). Setting the `gx_blend` uniform to 0 while keeping the premultiplied render state sets post-discard output alpha to mesh opacity and removes shader-side premultiplication; the count rises to 2.16%. This shows output-alpha composition materially affects brightness, but it does not establish Retail's alpha formula.
15. **VERIFIED, PRIVATE LIVE:** Trigger 4294739370 remained replicated for 11.710096 s. During that interval, `dump-scene` showed `AreaTrigger4294739370`, displayed `SpellEffect1248077` batches 0/1, and model bounds about 41.34×35.81×41.34. The reviewed 3× crop at `/syncthing/AgentShared/2026-11-14/consecration-shape/forever-active-trigger-no-disc-3x.png` shows no round disc. Thus the trigger, model, and visible batches exist, but live shape acceptance fails. This does not identify the render-path cause.

16. **VERIFIED, DECOMP (AT-DRAW-2 §4, AT-DRAW-4) / CODE (2026-11-14):** The projected three-texture case now writes RGB = 4P·L = 2P·meshColor (the unlit vertex program's L is half the uploaded colour) and premultiplies it by the draw alpha h only, never by the texture-product alpha. Premultiplying by the product alpha as well dimmed the veins by Pα, mostly below 0.13: the scratch real-model scene showed them barely visible, and with this change they are bright. Entry 2's output alpha is not derived, so coverage stays the product alpha Pα·h as a port choice. A 4Pα coverage was tried and reverted: it made the coverage of dim vein segments reach 1 and painted them as dark brown cracks, which Retail does not show (live capture `live-4p-b-capture`). The opaque variants strip the `premultiplied = gx_blend == 13 ? ALPHA * premultiply_alpha : 1.0;` line by exact match (`assets/material.rs`). Tests: `m2_material_pixels.gd` (2P colour, draw-alpha premultiply) and `projected_ground_mask_pixels.gd`.

17. **VERIFIED, DECOMP (AT-DRAW-5, AT-DRAW-6) / CODE (2026-11-14):** Item 16 is superseded. Entry 2 for material mode 4 and lighting mode 0 is ported: S = 4 T0 T1 T2, X = |2 S.rgb C.rgb| + E, A0 = S.a C.a, Q = h (X, A0), blended ONE / ONE_MINUS_SRC_ALPHA.
    - **C (AT-DRAW-6 §2):** batch 0 is drawn by `BatchProj` onto receiver geometry. The receiver draw replaces the unlit material's zero vertex colour with B + D packed to bytes: each channel is clamped to 0..1, multiplied by 255 and converted to an integer, with alpha 255, then expanded by 1/255. The vertex program halves it. D is object RGB (1) times the colour track (`mesh_color`, 0.43-0.59 for Consecration); the port has no object tint, so B = 0. With the 0.588 hold key, X = S.rgb x 0.588. The port truncates in the integer conversion (a C cast); the doc does not name the rounding mode.
    - **E (AT-DRAW-6 §3):** the frame-effect vectors come from the weather `Lightning` records (FlashColor, Brightness, GroundBrightnessScalar, strike envelope) with k = 1, and they are zero without an active strike. The port models no lightning, so E = 0. The AT-DRAW-5 port that mapped E to the scene sun (7ed869479) was wrong and has been removed.
    - **Other inputs:** with k = 1, Q.a = h A0 (1 - d + d^2); the port takes t = 0 (d = 1), desaturation s = 0, projected-Z fz = 1 and the receiver query scalar 1. Material mode 4 scales Q by the region attenuation and adds no fog colour; the neutral attenuation is 1.
    - **Tests:** `m2_material_pixels.gd` `assert_entry2_terms` pins C from the colour track, the per-channel clamp, A0 darkening with a zero track, E = 0 under a bright sun, and h. `projected_ground_mask_pixels.gd` freezes the model's material animation, which otherwise overwrote the fixture inputs mid-case.
    - **Darkening (AT-DRAW-6 §6):** entry 2 darkens the ground only through 1 - As; where the material alpha is exactly zero it cannot darken. Retail's cell darkening remains **UNKNOWN**. The ranked candidates are receiver geometry and sample positions, another permutation or receiver submission, and particles.

18. **VERIFIED, DECOMP (AT-DRAW-7) / CODE (2026-11-14):** The port already follows AT-DRAW-7's receiver contract; no rendering change was needed.
    - **§1 projection:** the rows rebuild the authored section UVs from section positions, not from a radius. They return the authored UV of all four section vertices, and live they return the interpolated UV of all 1122 draped vertices within 0.00006. The 19.36 x 19.43 yd quad maps to the unit square with no height term.
    - **§2 transforms:** slot 0 rotates on global sequence 0, and slot 1 rotates on global sequence 1 with a constant (1.5, 1.5) scale. Both pivot on (0.5, 0.5): F(g) = c + R diag(s) (g - c). Slot 2 is untransformed. Quaternions interpolate normalised with a hemisphere check; the AT-DRAW-7 key pairs need no flip. Global sequences run on `/root/M2MaterialClock`, whose phase relative to Retail is unknown.
    - **§4 addresses:** slot 0 BORDER, slot 1 WRAP, slot 2 BORDER (`texture_address` 0o434).
    - **§5 blend:** the destination factor is 1 - h A0, unclipped below 1 (A0 = 0.063 still attenuates) and clamped at 1. The source factor is ONE.
    - **Tests:** `projected_ground_mask_pixels.gd` `assert_consecration_receiver_contract` loads the real model and drives its material animation to 64383 ms and 74027 ms. It reads back UV-coded textures through the real blend-7 variant.
    - **Blend space (UNVERIFIED for Retail):** the port blends in Godot's linear-light buffer. A gamma-space UNORM blend, like WebWowViewerCpp's, attenuates more: A0 = 0.5 over a 0.8 grey ground reads 0.397 sRGB, against 0.584 in the port. A scratch run (not committed) emulated gamma-space attenuation, (1 - A)^2.2 for the projected batch only. At noon, inside-disc p25 luminance went from 1% to 6% below the outside ground. The extra darkening sits in halos around the veins; cell interiors stay unchanged, since A0 = 0 there. Retail's world render-target format is not established by any decomp note.

**UNKNOWN:** The exact terrain/WMO receiver draw, active Retail callback and projected-Z inputs, hardware blend state, and reason the visible live mesh produces no accepted disc. Do not infer them from the M2 quad or mask image alone. Keep scale changes parked until the live shape gate passes; after that, remove only the unsupported radius ratio per AT-SIZE-3.


## Area-trigger target routing and ShadowyEffect — 2026-11-14

VERIFIED (local `data/db2/active` resolves to 12.1.5.70448): `SpellVisualEvent.TargetType` is the event-to-kit target field; `SpellVisualKit.csv` has no `TargetType` column. Consecration visual 49838 maps cast kit 59536 to target 1 and display kit 59234 to target 3; Death and Decay visual 169120 maps cast kit 243680 to target 1 and impact/display kits 243681/243682 to target 3. `SpellXSpellVisual` selects the visual first, then event target type routes the kit. The core test asserts these concrete rows and that caster kits do not replay on trigger anchors.

VERIFIED (read-only local input): `data/db2/active` resolves to 12.1.5.70448; `SpellVisualKitEffect` 267250 has type 7, effect 1402 and parent kit 59536. `ShadowyEffect` 1402 has primary `0xFFB300`, secondary `0xFFE49A`, duration 1 s, value 1, fade-in 0.1 s, fade-out 0.8 s, `AttachPos=1`, `Flags=1`, strengths 1/1, initial delay 0, `CurveID=106` and priority 0. This local row does not validate the `0xFFB400` value cited by the supplied run.

VERIFIED, CODE: `shadowy.rs` creates a per-unit `ShaderMaterial` from `shadowy_overlay.gdshader`, applies it only to that unit's M2 meshes while render strength is positive, updates regular material parameters only when values change, and removes the overlay on expiry, visual replacement or reset. The shared `m2.gdshader` has no ShadowyEffect instance uniforms. See the [instance-buffer overflow investigation](../investigations/m2-instance-uniform-buffer-overflow.md).

VERIFIED, TEST: The Vulkan capacity fixture created 4,100 mesh instances with the shared M2 shader and processed headless frames without the reported instance-buffer errors. It also loaded the live fixture and exercised the overlay shader; the live target-scope assertions were not run.

INFERRED (local render choice): the unshaded additive overlay reads colors as 24-bit RGB, blends them across a view-facing rim, and applies a linear fade envelope. This is not verified Retail pixel parity.

UNVERIFIED: no local `ShadowyEffect.dbd` or existing enum note establishes `AttachPos` or curve behavior. The catalog preserves `AttachPos` and `CurveID`, but the current whole-unit approximation does not interpret them or evaluate the curve. The 3× live capture is a client-side proof, not Retail pixel-parity proof; see the linked spell-visuals spec for its acceptance boundary.

## Gaps

- The action layer is full-body when standing and upper-body when moving (SpineLow subtree). `AnimKitSegment` conditions, per-segment bone sets and priorities, and `AnimKit` blend times are not applied.
- Camera shakes, procedural effects, and outline/dissolve effects are not played; ShadowyEffect uses the inferred approximation above.
- Aura (7/8) kits, area and destination kits, and positioner offsets for attachment -1 are not played.
- Remote players' and NPCs' specialization is not replicated. They still pass `ChrSpecializationIndex` checks without a spec; local specialization is never borrowed for another caster. Direct Retail fresh-login timing and both-spec raster fidelity remain unverified ([local selection evidence](#local-specialization-selection-2026-10-07)).
- Missiles fly straight: `SpellMissileMotion` is not applied. `SpellVisualMissile` `CastOffset`/`ImpactOffset`/`Flags` and `SpellVisual.Flags` are not applied (Frostbolt's offsets are 0).
- The missile starts at the missile attachment, not at the release event's bone and position. wowdev notes `$CSL/R/T are also used in CGUnit_C::ComputeDefaultMissileFirePos`, which is undocumented.
- Other events (`$SHK` camera shake, `$FSD` footfall, `$AH*`/`$BRT`/`$FD*` voice events) are parsed but not played. Type-10 unit sound values outside 34-40 are not played (mapping unknown).
- CASC initializes on the `casc-startup` worker before client steps run (see [CASC startup initialization](#casc-startup-initialization-source-audit-2026-09-30) and its live A/B). Terrain, creature and equipment extraction and parsing now run on workers too ([world-entry stalls](../investigations/world-entry-stalls.md)).
- Composite textures (a second texture or overlays on a non-effect batch) are still read and composited on the main thread by `build_model`. Spell effect batches are plain or effect textures.
- Timed casts show no precast kits for observers until `CastState` replicates. Creature casts get kits only through `SpellGo`/`CastState`, like players.

## Sources

- Retail 12.1.5.70688 projected-ground decompilation: `/syncthing/AgentShared/2026-11-14/wow-decomp/AT-SHAPE-consecration-dnd.md` and `AT-MATRIX-consecration-dnd.md` — shader behavior, coordinate flow, and unresolved upload mapping.
- Retail 12.1.5.70688 scale decompilation: `/syncthing/AgentShared/2026-11-14/wow-decomp/AT-SIZE-3-consecration-dnd.md` — verified creation/attachment/clamp/transform order and unknown final scale inputs.
- `godot/core/src/m2_material.rs`, `godot/core/src/m2_material_transition.rs`, `godot/rust/src/assets/uv_animation.rs`, `godot/rust/src/assets/material.rs`, `godot/shaders/m2.gdshader` — local M2 weights, animated transforms, blend mapping, and shader behavior.
- Vulkan and private live evidence: `/home/osso/.worktrees/logs/consecration-shape-run-20261114/logs/`; reviewed crops: `/syncthing/AgentShared/2026-11-14/consecration-shape/`.
- `godot/rust/src/asset_startup.rs`, `godot/rust/src/lib.rs`, `godot/rust/src/startup.rs` — explicit CASC startup worker and readiness/failure gate (`c0165d28`, source audit only)
- `godot/core/src/spell_visual.rs`, `godot/core/src/spell_visual/kits.rs`, `godot/core/tests/spell_visual.rs`, `spell_visual_melee.rs`, `godot/rust/src/spell_effects.rs`, `godot/rust/src/spell_effects/shadowy.rs`, `godot/shaders/m2.gdshader`, `godot/tests/shadowy_effect_live.gd`, `spell_melee.rs`, `godot/rust/src/spell_assets.rs`, `godot/core/src/asset_loader.rs`, `godot/rust/src/world_combat.rs`, `godot/rust/src/animation/action.rs`
- `godot/rust/src/spell_effects/models.rs`, `godot/rust/src/world_models.rs`, `godot/tests/spell_visual_model_scale.gd`, [spell-visuals spec](../../specs/spell-visuals.md#attached-model-scale-2026-11-13) — owner mesh measurement, reference-normalized placement and real-data fixture.
- `data/db2/active/SpellVisualKitModelAttach.csv`, `CreatureModelData.csv`, `data/db2/forever-1.60.1.70205/CreatureModelData.csv` — active kit scale and Human/Gnome/Zandalari model bounds.
- wowdev.wiki DB/WeaponSwingSounds2, DB/WeaponImpactSounds, DB/CreatureSoundData (archived 2025) — swing type, parry material, `s_creatureIpactSounds`
- WoWDBDefs (`~/Repos/wowless/vendor/dbdefs/definitions`) — layouts
- TrinityCore `ConditionMgr.cpp` `IsPlayerMeetingCondition`, `DBCEnums.h` `PlayerConditionFlags`
- WMVx `animation-names.csv` — animation ids
- wowdev.wiki [M2](https://wowdev.wiki/M2) "Events" and ".anim files", [M2/.skel](https://wowdev.wiki/M2/.skel); WebWowViewerCpp `M2FileHeader.h:97-104` (`M2Event`)
- TrinityCore `a352b1fa` `Spell.cpp:880-896, 2507-2515` — missile hit delay

## See Also

- [[animation]] — the action layer, melee clips and stance
- [[spellbook-action-bar]] — casting UI and messages
- [[m2-format]] — particle emitter tracks
- [[db2-format]] — WDC5 export

## Active Battle Shout sound chain — 2026-10-15

Active local-CASC12.1.5.70391 SpellXSpellVisual616/spell6673 selects visual190617. Cast event562175 selects kit279043, whose type5 effect789655 names SoundKit368264 (entries1692703–1692705, files2118812/2118811/2118810). Type10 effect789657 remains unit sound38/BattleShout, separate from the cast kit sound and unchanged caster-voice assertions. This replaces stale69933 kit43995/SoundKit114049 fixture values; no runtime sound or selection changes. Source receipt: class-completeness6-2026-10-12/battle-shout-active-source.json; [contract](../../specs/spell-visuals.md). Full-file helper probe reproduced the old114049 assertion against368264; corrected full core spell_visual17/17 and native specialization5/5 pass at4fe654f81. Core/native all-target check, workspace fmt and manual Rust readability pass, warning-free. No rendered/audio playback claim.
