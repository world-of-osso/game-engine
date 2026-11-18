# Survival environment

How a survivor's client renders its survival world's clock, night, weather and light sources (game-server survival work package WP7). The server runs each world's clock, seasons, Markov weather and air temperature and sends survivors `SurvivalClock` instead of the realm's `LoginSetTimeSpeed`; the client lights the scene from it through the same change-driven world light the standard game uses.

## Content

### Clock

`AccountEvent::SurvivalClock` stores the message (`SurvivalEnvironment::receive_clock`) and points `GameClient::world_clock` at its time of day and `minutes_per_second` (0.2), so `world_minutes` runs twelve times real time. The core `SurvivalSkyClock` (`godot/core/src/survival_sky.rs`) keeps the message's half-minute, daylight and `daylight_per_minute`; `daylight_at` runs daylight on to a lit time, taking the signed distance to the message so a lit time floored just before the message is not a day later. A standard character's `GameTime`, `reset_world` and logout reset the survival state.

The world light normally re-samples once per 1/32 half-minute (one real second of the realm's clock). At the survival speed that would be 13 samples a second, so `WorldLighting::sync` takes the survival clock and floors to `SurvivalSkyClock::light_step` = one real second of the world's clock (0.4 half-minutes). LightData colours move under one 8-bit level within it.

### Darkness

`SurvivalSkyClock::sky` gives a `SurvivalSky`: `light_scale` = 0.35 + 0.65 × daylight, in 1/64 steps (dusk relights the scene about 43 times over its game hour, every 7 real seconds), plus the weather's storm weight and fog. `SurvivalSky::apply` scales the RetailLightData colours, the FogResult colours and the seven sky dome stops; `WaterLight::scale` the liquid colours. Colours are in LightData's authored (display) space, so the displayed scene is 0.35 as bright. The survival sky is part of the sample key, so a light changes only when the lit time, map position, WMO fog or survival sky changes.

### Weather

`LightingCatalog::sample_weather` mixes the Light's Storm LightParams (Light.db2 `LightParamsID[2]`, the slot wowdev documents as storm weather) over the Clear blend: the Storm slot's `light_params_blend` skips LightParams without keyframes, its sky colour set and fog are lerped into the Clear ones by the storm weight (`lerp_color_sets`, `mix_fog`) before the scene light and fog band are derived. Stars, skyboxes and planets stay the Clear blend's. At Goldshire the Clear LightParams is 6080 and the Storm one 5456 (six keyframes). Storm 0 is the plain `sample`.

Fog weather pulls `fog_scaler` to 0 (fog from the camera), `legacy_fog_scalar` to 1 and the density to 40 (×0.0005 per yard). Precipitation is a `GpuParticles3D` per kind: `precipitation_process.gdshader` places each drop at a random point in a box over the emitter and lets Godot integrate its velocity in world space (`local_coords` off); `precipitation_draw.gdshader` draws a camera-facing quad about the up axis (rain streaks stay vertical; snow faces the camera fully), additively, tinted by the light scale with a 0.4 night floor and faded within 4 yd of the eye. `raindrop01.blp` is a faint mask (16 × 128, black, alpha peaking at 39/255): alpha-blended at its own alpha the first live run showed no rain at all, so the mask is divided by its peak alpha, computed once when the texture loads. The node is built when the precipitation kind changes and freed when it stops; each frame moves it to the camera. `precipitation_is_hidden` hides it when `WorldObjects::camera_fog` finds a WMO interior or when the local `SurvivalInteriorState` reports Indoors. `SurvivalShelter` drives the tooltip, not a second particle rule. Lightning is a seeded wait of 6-20 s and a 0.15 s flash that sets the light scale to 2.5 for that time: two light applications per flash.

### Footprints

The server (`environment/tracks.rs`) walks each unit of a snowing world along its path in 0.75 yd steps, printing left and right foot in turn 0.12 yd either side, and sends each survivor the prints within 60 yd it has not seen (`SurvivalFootprints`, with age and foot). `footprints.rs` keeps one `MultiMeshInstance3D` per FootprintTextures print (row 1, `basefootprint.blp` 180055, DXT3, uploaded in its GPU format through `shared_texture`), each instance a 1 × 1 `PlaneMesh` scaled to 12 × 10 inches, its +Z (the texture's top, the toe) along the maker's facing and +X to its left, fitted to the collision floor under its toe, heel and sides (a side more than a yard off the centre counts as level) plus 0.03 yd; custom data `x` = 1 mirrors a left foot in `footprint.gdshader`, which takes its UV from the plane's local vertex.

The draw follows the client's: Forever 1.60.1.70707 builds the `Footprint` and `FootprintMultiTex` pipelines in fn 0x141c230a0 with descriptor word +0x3e = 0xf002. The pipeline builder 0x1433c5ff0 copies that word to the API descriptor's +0x4a/+0x4b, the render target's blend byte and write mask, and 0x1433db348 reads the blend byte through the GxBlend → D3D tables at 0x143f8bfb0 (source) and 0x143f8bea0 (destination): blend 2 is SRC_ALPHA / INV_SRC_ALPHA, GxBlend Alpha. (The tables' rows 0-13 are the classic GxBlend list; the M2 blend → GxBlend byte table is at 0x144188fd8.) Retail 70688 stores the same 0x02/0xf0 bytes in fn 0x141c2d0c0. So the black mask darkens the ground at its own alpha. The first version normalised that alpha and drew it in packed-snow white, which read as glowing dots; the lead's review rejected it. Prints fade at `expires`, computed from the world's clock speed; the instances are rewritten only when prints arrive or fade (one timestamp checked per frame).

### Snow cover

`snow_cover.rs` keeps the cover 0..1: the first `SurvivalClock` sets it to its weather's ground (snowing, or winter at or below 0 °C), then it settles over 30 game minutes and melts over 120 at the clock's speed (at once on a held clock). Its 1/32 step goes to the global shader parameter `survival_snow_cover` (declared in `project.godot`, default 0) only when the step changes, and back to 0 on reset if anything was written; a standard character never writes it. `survival_snow.gdshaderinc` weights a surface by `smoothstep(0.5, 0.8, normal.y)` and a two-octave value noise of world xz (Dave Hoskins' hash, stable at coordinates in the thousands) so partial cover lies in patches, then mixes the authored pre-light colour toward a cold white keeping a quarter of its luminance. Terrain also drops its specular under snow; WMO weights by the exterior weight (interiors stay bare) and only for `scene_light`, non-blended, lit batches; M2 skips units (`unit_shadow_fade`, set when a unit is admitted), previews (no `scene_light`), unlit and blended batches, and weights by `exterior_blend`; `ground_detail` thins grass by 85% of the cover through its alpha test. Each shader's snow sits in one `if (survival_snow_cover > 0.0)` (a test asserts it), so at 0 the shaders take their old path.

### Light sources

`WorldUnits::upsert` calls `unit_lights::sync` with the unit's replicated `SurvivalLight`. It builds an `OmniLight3D` (torch, lantern, campfire) or a `SpotLight3D` turned to the unit's +Z facing (flashlight, spot angle = the cone half-angle) at 1.5 yd height, 0.4 yd forward; range is the light's radius, attenuation exponent 0, no shadow, and the specular parameter holds the full-brightness start (0.2), the convention `m2_point_light.gdshaderinc` decodes into Retail's squared linear ramp. The node is rebuilt only when the replicated light changes.

`/light torch|flashlight|lantern|off` (chat, before the slash parser) sends `SurvivalLightRequest`; the server answers `SurvivalLightStatus`, whose refusal goes to the error frame.

### World events

VERIFIED (code): The server sends the forecast, arrival, end and mid-event news; the client queues these until it enters the world. Radio news becomes a Neutral TalkingHead line. Raid warnings use the warning frame, sound and chat line; end notices use system chat. UNVERIFIED (live): the centered warning still needs a fresh capture.

VERIFIED (code/test): A flood sends low-ground zones and its clock rate. `survival_environment/flood.rs` samples a `TerrainHeights` snapshot, clips each Slow Water mesh at the maximum flood contour, and reuses terrain LiquidType 5's liquid material. VERIFIED (source, 2026-11-17): the rejected sheet used WMO UV mode and constant full-depth vertices; flood surfaces now use terrain world UVs, terrain-derived depth at nine MH2O units per yard, and the same CPU depth curve as rivers. Flood materials have a separate cache from WMO materials so WMO UV/interior flags cannot change them. VERIFIED (live, 2026-11-17): the flood and a real map river match all 13 inspected shader/material inputs, including world UV mode, the normal-map pixels, river colours and shore scale; noon reference/flood crops at the Goldshire brook are in `/syncthing/AgentShared/2026-11-17/survival-act1-siege/`. The raised flood shows refracted reeds and submerged grass. VERIFIED (lead review, 2026-11-17): the daytime flood beside the real river is accepted. It rebuilds a zone mesh only when `StreamedTerrain::data_epoch` changes; the clock changes only surface height. A terrain hole uses an authored MH2O height when one exists. The client frees surfaces when the flood ends or the map's liquid-material cache resets. VERIFIED (code/local Retail DB2): fire patches use GameObjectDisplayInfo 200 / FileDataID 189118 (`world/azeroth/burningsteppes/passivedoodads/bonfire/orcbonfire.m2`); the client adds a looping 3D player for SoundKit 3244 / FileDataID 566129 at 8–30 yd and applies master/effects/mute settings. VERIFIED (prior test): a failed douse refusal goes to the UI error frame. UNVERIFIED (live): flame readability, the shoreline at a Goldshire road/building, the centered warning and audible output still need acceptance captures.

## Sources

- [game-server survival spec](../../specs/survival-mode.md) sections 10 and 19 — world events, clock, darkness ×0.35, weather states, light radii, flood zones and fire behavior.
- [Flood geometry](../../../godot/core/src/survival_flood.rs), `godot/rust/src/survival_environment/flood.rs`, `godot/rust/src/terrain/streaming.rs` and `godot/rust/src/terrain/{objects.rs,wmo_liquid.rs}` — terrain-height snapshot, clipped zone mesh, shared map material and clocked water height.
- game-server (separate repo) `crates/server-survival/data/world_event_lines.tsv` — approved client-visible world-event lines.
- VERIFIED (local Retail data): [GameObjectDisplayInfo.csv](../../../data/db2/12.1.5.70448/GameObjectDisplayInfo.csv) entry ID 200 maps to FileDataID 189118, and [community-listfile.csv](../../../data/community-listfile.csv) maps that FDID to `world/azeroth/burningsteppes/passivedoodads/bonfire/orcbonfire.m2`.
- VERIFIED (local Retail data): [GameObjectDisplayInfoXSoundKit.csv](../../../data/db2/12.1.5.70448/GameObjectDisplayInfoXSoundKit.csv) entry ID 1247 maps display 200 / EventIndex 2 to SoundKit 3244; [SoundKit.csv](../../../data/db2/12.1.5.70448/SoundKit.csv) entry ID 3244 gives VolumeFloat 0.4, minimum distance 8 and cutoff 30; [SoundKitEntry.csv](../../../data/db2/12.1.5.70448/SoundKitEntry.csv) entry ID 4526 maps SoundKit 3244 to FileDataID 566129. Live audio output is not claimed.
- Light.db2 / `data/Light.csv` — `LightParamsID_2` storm slot (Light 12786: 6080 clear, 5456 storm).
- community listfile — `textures/weather/raindrop01.blp` 186226 (16 × 128), `snowflake01.blp` 186228.
- Godot 4.7.2 `servers/rendering/renderer_rd/shaders/particles.glsl` — velocity integration after `process()`.

## See Also

- [[retail-lighting]] — LightParams blend and scene light the weather mix extends.
- [[rebuild-guard]] — counters the darkness, weather and precipitation changes go through.
- [[skybox]] — sky dome and cubemap rebuilt when the stops change.
- [[survival-hordes]] — horde radio warnings and reports use the same TalkingHead surface.
