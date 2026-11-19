# Local footsteps

Local footfalls use the displayed model's authored animation markers and Retail DB2 sound data. See [Sound](../wiki/systems/sound.md#native-local-player-footsteps).

## What it must do

- [x] Use the selected locomotion clip's `$FSD` contacts, not half-cycle timing. Ignore outgoing clips and `$FL0`/`$FR0` as footstep sources.
- [x] Resolve the model's `CreatureSoundData.SoundFootstepID` and the ADT cell's ground type through `TerrainType.SoundID` and `FootstepTerrainLookup`. A missing terrain match retries TerrainType 0 for that creature, not an unrelated kit or filename.
- [ ] Select the splash column only at liquid contact. Rain alone does not change the terrain to a wet type.
- [x] Apply `SoundKit.VolumeFloat × SoundKitEntry.Volume × Effects × Master`, with mute honored.
- [ ] Select a kit entry by authored frequency without changing the odds based on local cache contents. Music and ambience controls must not affect footstep gain.
- [x] At Retail's default listener-at-character setting the survivor's own footsteps are non-positional.
- [ ] When playing through the camera listener, the kit's minimum distance and cutoff govern spatial playback.

## How it works

- [Native local-player footsteps and evidence](../wiki/systems/sound.md#native-local-player-footsteps)

## Implementation inventory

- `godot/core/src/sound/footstep_kits.rs` — DB2 lookup and mixer parameters.
- `godot/rust/src/animation/footfall.rs` — selected animation contact timing.
- `godot/rust/src/sound_footsteps.rs` — frame observation, asset loading, emitter lifetime and playback.
- `godot/rust/src/terrain/{assets,streaming}.rs` — authored ground type under the mover.

## Tests asserting this spec

- `godot/core/src/sound/footstep_kits_tests.rs` — real Retail 70448 rows, including a non-unity SoundKitEntry, mute and both volume factors.
- `godot/rust/src/animation/footfall_tests.rs` — one contact per marker, a loop boundary, and no replay on model replacement.
- `godot/rust/src/terrain/{assets,streaming}.rs` — extracted Elwynn ADT/DB2 join, cell selection and missing metadata.
- [Private Survival A/B](../wiki/investigations/retail-footstep-volume.md#matched-10-second-audio-captures) — the native local output, two camera distances and the measured mixer stems.

## Known gaps (current cycle)

- [ ] Verify loudness on Windows Production with the reported camera and saved sound settings. The Linux mixer comparison measured a decrease at the close camera and an increase at the default camera.

## Out of scope

- Remote units and mounted footsteps, armor foley, environmental mix/reverb, and changing the saved global volume settings.
