# Local footsteps

Local footfalls use the displayed model's authored animation markers and Retail DB2 sound data. See [Sound](../wiki/systems/sound.md#native-local-player-footsteps).

## What it must do

- [ ] Play one footstep per selected locomotion clip `$FSD` marker. Outgoing clips, `$FL0`/`$FR0` and half-cycle timers must not play a second step.
- [ ] Resolve the model's `CreatureSoundData.SoundFootstepID` and actual ground type through `TerrainType.SoundID` and `FootstepTerrainLookup`, using the splash column only at liquid contact. A missing terrain match retries TerrainType 0 for that creature, not an unrelated kit or filename.
- [ ] Select an available kit entry by authored frequency, without changing the odds based on local cache contents. Apply `SoundKit.VolumeFloat × SoundKitEntry.Volume × Effects × Master`, with mute honored. Music and ambience controls must not affect footstep gain.
- [ ] At Retail's default listener-at-character setting the survivor's own steps are non-positional. When playing through the camera listener, the kit's minimum distance and cutoff govern spatial playback.

## How it works

- [Native local-player footsteps and evidence](../wiki/systems/sound.md#native-local-player-footsteps)

## Implementation inventory

- `godot/core/src/sound/footstep_kits.rs` — DB2 lookup and mixer parameters.
- `godot/rust/src/sound_footsteps.rs` — frame observation, asset loading, emitter lifetime and playback.
- `godot/rust/src/terrain/{assets,streaming}.rs` — authored ground type under the mover.

## Tests asserting this spec

- `godot/core/src/sound/footstep_kits_tests.rs` — real Retail 70448 rows, including a non-unity SoundKitEntry and live option factors.

## Out of scope

- Remote units and mounted footsteps, armor foley, environmental mix/reverb, and changing the saved global volume settings.
