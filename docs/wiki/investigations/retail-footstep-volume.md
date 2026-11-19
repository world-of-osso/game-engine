# Retail footstep volume

A Windows Production report at `c103f462c` heard loud footsteps while walking in rainy Survival Elwynn. The native footstep path used a filename-selected recording and uncalibrated gain; rain did not select its clip or mix.

## Root cause

- VERIFIED, engine source: client tick → selected local `WorldUnits` model's `footstep_phase()` → one `FootstepPhaseTracker` observation → catalog guessed from FDID path/race/terrain words → `AudioStreamPlayer3D`. The native animation sound dispatch accepted `$SCD`, `$CSS` and `$CAH`, not `$FSD` or `$FL0`/`$FR0`. There was no parallel animation footstep trigger. The observer could emit at the beginning of a gait (before contact) or advance in half-cycles, not at contacts.
- VERIFIED, engine source: voiced linear gain was `0.85 × Effects × Master` for Walk, `1.0 × Effects × Master` for Run. `SoundKit` and entry metadata were absent from this path. Godot applied default camera-dependent 3D attenuation, not the authored distance fields. The effects slider was not bypassed, and those same settings already govern melee effects.
- VERIFIED, Retail 12.1.5.70688 image: registration at `0x141aeb7a2`/`0x141aeb7d4` sends the same default string `1.0` to both Master and SFX, and Ambience is `0.6` (`0x141aeb85e`). Gethe `Blizzard_SettingsDefinitions_Shared/Audio.lua` binds the controls to the CVars but does not set the defaults. Native brand defaults in the reported engine were `1.0 / 0.8 / 0.3`, so the SFX default was already lower, not the cause. This fix does not rewrite players' volume settings.
- VERIFIED, Retail 70688: the local call chooses the SFX category (bus enum 0; `0x141aed7ef` → `0x141ad8715`); Master's callback sets enum 22, SFX's callback sets 0 (`0x141aea880`, `0x141aea8b0`). `Sound_ListenerAtCharacter` registers default `1` (`0x141aeb92d`); the local step uses no emitter position when enabled (`0x141aed84a`), not a distance multiplier at the foot. With the camera listener, positional playback has the step position and the kit's distance bounds. Retail's exact FMOD curves and bus/reverb processing are not asserted by the Godot comparison.
- VERIFIED, source rows from `data/db2/active` (12.1.5.70448) and the Elwynn tile: `GroundEffectTexture` 757 has `Sound=5`, which is **TerrainType 5** (Grass), not **TerrainTypeSounds 5** (Wood). `TerrainType.SoundID=6`; Human HD `CreatureSoundData` 49 and 50 select key 7, so `FootstepTerrainLookup` 163 chooses 42567 for dry contact or 42787 for splash. Terrain type 8 is Soggy and independently resolves to 43088 (same 0.2 kit gain); rain does not substitute that type. Retail reads the two-bit cell MCLY selection (`0x141c04c60`, `0x141bc7438`) and retries type 0 when the chosen kit ID is zero (`0x141aed770`).

## Corrected path

The selected M2 Walk 4 in the local Human Male HD asset has `$FSD` at 233 and 733 ms (1,000 ms cycle); `$FL0`/`$FR0` at 266/766 ms are not a second audio trigger. Only `$FSD` crossings in the selected movement clip feed local sound. The ADT cell's authored ground type, or the current WMO root material policy, joins with the model's `CreatureSoundData`; the kit selects one frequency-weighted file. Its linear gain is `VolumeFloat × entry Volume × Effects × Master`. Apply pitch variation only when SoundKit flag `0x400` is set. The kit's distance bounds apply to spatial playback; the default local path is 2D. Active WMO triangle selection and exact Retail liquid contact are not verified.

| 70448 reference | VolumeFloat × selected entry Volume | Distances |
| --- | ---: | --- |
| Human grass 42567 / entry 90563 / FDID 1010927 (19 variants) | 0.2 × 1 | 2–30 yd |
| Medium swing 235 / FDID 1302605 | 0.199526235 × 1 | 5–20 yd |
| Elwynn ambient 130140 / entry 410564 / FDID 2843062 | 0.1 × 1 | 8–45 yd as authored; reference clip rendered 2D |

At the engine's 1.0/0.8/0.3 Master/SFX/Ambience settings, near source and before distance/bus DSP, DB2 predicts grass gain 0.16, medium swing 0.15962 and ambience 0.03. This is a gain ratio, not a loudness ratio: asset PCM and event rate differ. Before/after emitter gains at identical sliders are 0.68 → 0.16 (−12.57 dB). The old position attenuation is not included in that figure.

The terrain adapter reads `GroundEffectTexture.Sound` from the same active DB2 projection as the other joins. The cached raw WDC5 shortcut accepted a different packed layout under a recognized hash and returned 0 for real Elwynn effect 505. The first patched client used default kit 42565 as a result. The active CSV gives 5 for that record; a regression reads the extracted Elwynn split ADT through the terrain adapter.

## Asset boundary

Native development may read local CASC; an extracted-only player needs `sounds/{FileDataID}.ogg`. Before the fix, the shared data had none of the 19 files in Human grass kit 42567. The local synced Retail 12.1.5.70961 install provided all 19 to private staging. The parent owns canonical publication; the code commit is not a deployment.

## Sources

- `Wow70688.decrypted.exe` and `work/evidence/db2-store-map-70688.tsv` in the local Retail decompile project. Static disassembly and A/B artifacts: `/syncthing/AgentShared/2026-11-19/footstep-volume/`.
- [Native footsteps contract](../../specs/footstep-sound.md), `godot/core/src/sound/footstep_kits_tests.rs`, `godot/rust/src/sound_footsteps.rs`.
- Gethe `Interface/AddOns/Blizzard_SettingsDefinitions_Shared/Audio.lua`; WoWDBDefs `CreatureSoundData`, `TerrainType`, `FootstepTerrainLookup`, `SoundKit`, `SoundKitEntry`.

## See Also

- [[sound]] — native routes, mixer and other SoundKit playback.
