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

Fog weather pulls `fog_scaler` to 0 (fog from the camera), `legacy_fog_scalar` to 1 and the density to 40 (×0.0005 per yard). Precipitation is a `GpuParticles3D` per kind: `precipitation_process.gdshader` places each drop at a random point in a box over the emitter and lets Godot integrate its velocity in world space (`local_coords` off); `precipitation_draw.gdshader` draws a camera-facing quad about the up axis (rain streaks stay vertical; snow faces the camera fully), additively, tinted by the light scale with a 0.4 night floor and faded within 4 yd of the eye. `raindrop01.blp` is a faint mask (16 × 128, black, alpha peaking at 39/255): alpha-blended at its own alpha the first live run showed no rain at all, so the mask is divided by its peak alpha, computed once when the texture loads. The node is built when the precipitation kind changes and freed when it stops; each frame moves it to the camera and hides it while `WorldObjects::camera_fog` finds the camera in a WMO interior. Lightning is a seeded wait of 6-20 s and a 0.15 s flash that sets the light scale to 2.5 for that time: two light applications per flash.

### Footprints

The server (`environment/tracks.rs`) prints a footprint per 1.5 yd walked by any unit of a snowing world and sends each survivor the prints within 60 yd it has not seen (`SurvivalFootprints`, with age). `footprints.rs` keeps one `MultiMeshInstance3D` per FootprintTextures print (row 1, `basefootprint.blp` 180055, DXT3, uploaded in its GPU format through `shared_texture`), each instance a 1 × 1 `PlaneMesh` scaled to 12 × 10 inches along the maker's facing on the client's `TerrainGround::collision_floor` under the print plus 0.05 yd. The texture is a black mask whose alpha peaks at 136/255: drawn black at that alpha the prints vanished on dark cobbles, so the shader uses only the alpha, normalised by the peak read from the decompressed image, in a pale packed-snow colour. A red solid-colour bisect showed the instances placed correctly on every trail, which isolated the texture. Prints fade at `expires`, computed from the world's clock speed; the instances are rewritten only when prints arrive or fade (one timestamp checked per frame).

### Light sources

`WorldUnits::upsert` calls `unit_lights::sync` with the unit's replicated `SurvivalLight`. It builds an `OmniLight3D` (torch, lantern, campfire) or a `SpotLight3D` turned to the unit's +Z facing (flashlight, spot angle = the cone half-angle) at 1.5 yd height, 0.4 yd forward; range is the light's radius, attenuation exponent 0, no shadow, and the specular parameter holds the full-brightness start (0.2), the convention `m2_point_light.gdshaderinc` decodes into Retail's squared linear ramp. The node is rebuilt only when the replicated light changes.

`/light torch|flashlight|lantern|off` (chat, before the slash parser) sends `SurvivalLightRequest`; the server answers `SurvivalLightStatus`, whose refusal goes to the error frame.

## Sources

- game-server `docs/specs/survival-mode.md` sections 10 and 19 — clock, darkness ×0.35, weather states, light radii.
- Light.db2 / `data/Light.csv` — `LightParamsID_2` storm slot (Light 12786: 6080 clear, 5456 storm).
- community listfile — `textures/weather/raindrop01.blp` 186226 (16 × 128), `snowflake01.blp` 186228.
- Godot 4.7.2 `servers/rendering/renderer_rd/shaders/particles.glsl` — velocity integration after `process()`.

## See Also

- [[retail-lighting]] — LightParams blend and scene light the weather mix extends.
- [[rebuild-guard]] — counters the darkness, weather and precipitation changes go through.
- [[skybox]] — sky dome and cubemap rebuilt when the stops change.
