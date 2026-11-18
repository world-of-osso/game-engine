# Survival environment (client)

A survivor's sky, light and weather follow its survival world's own clock and weather instead of the realm's game time, and lit light sources light the units that carry them. Rules and numbers: game-server `docs/specs/survival-mode.md` section 10 "Day/night, weather and seasons" and section 19 "Client presentation"; work package WP7 in game-server `docs/wiki/design/survival-architecture.md`. Protocol: shared-protocol `src/protocol/survival_wp7_messages.rs` (`SurvivalClock`, `SurvivalLight`, `SurvivalLightRequest`, `SurvivalLightStatus`, `SurvivalFootprints`). How it works: [survival environment](../wiki/systems/survival-environment.md).

## What it must do

### Clock
- [x] `SurvivalClock` replaces the realm's game time: the world time runs from its time of day at `minutes_per_second` (0.2, a game minute per 5 real seconds; 0 holds it). A standard character's `LoginSetTimeSpeed`, leaving the world or logging out drops the survival state.
- [x] The light is re-sampled once per real second of the world's clock (0.4 half-minutes); the realm's lit step (1/32 half-minute) is unchanged.
- [x] Daylight runs on from each message at its `daylight_per_minute` through dawn and dusk; a lit time just before the message never counts as a day later.
- [x] The minimap clock and its tooltip show the world's time; the tooltip adds the world's day and season, its weather and air temperature.

### Darkness
- [x] Survival night scales the scene light (ambient, horizon and ground ambient, direct), the fog colours, the sky dome stops and the liquid colours by 0.35 (spec section 10, TUNABLE), rising to 1 with daylight in 1/64 steps.

### Weather
- [x] Weather mixes the Light's Storm LightParams (Light.db2 `LightParamsID[2]`) over its Clear ones: overcast 0.5, fog 0.35, rain 0.8, storm 1, snow 0.6 (TUNABLE). At 0 the light is exactly the standard sample (Goldshire: Clear 6080, Storm 5456).
- [x] Fog weather starts the fog at the camera with legacy exponential density 40 (about half fogged at 35 yd); rain 0.15, storm 0.25, snow 0.2 of that (TUNABLE).
- [x] Rain (3000 drops, a storm 6000) and snow (2500 flakes) fall as GPU particles in a box over the camera, drawn additively from `textures/weather/raindrop01.blp` (186226, a 16 × 128 streak whose alpha peaks at 39/255) and `snowflake01.blp` (186228), each mask normalised by its peak alpha, keeping 0.4 of their brightness at night, faded within 4 yd of the eye and hidden while the camera is in a WMO interior or the server reports `SurvivalInteriorState.indoors`. Roof-only shelter does not hide the emitter; the flat roof top is outdoors.
- [x] A storm flashes lightning every 6-20 real seconds for 0.15 s (light scale 2.5; TUNABLE).

### Footprints in snow
- [x] The server prints a footprint per 0.75 yd step, left and right foot in turn 0.12 yd either side of the walker's path (`SurvivalFootprint::left`); a 10 yd jump starts a new trail.
- [x] Each print is the FootprintTextures.db2 print (`FootprintTextures.csv` row 1 → `textures/footsteps/basefootprint.blp`, 180055) sized 12 × 10 (CreatureModelData FootprintTextureLength/Width of the human models, read as inches: INFERRED), toe along the maker's facing, a left foot's mirrored (the texture is a right foot: INFERRED from its sole), on the client's own collision floor and tilted to the ground under its toe, heel and sides.
- [x] A print darkens the ground with the texture's own black at its own alpha (peak 136/255), like the client's `Footprint` pipeline: GxBlend 2, Alpha (VERIFIED in the Forever 1.60.1.70707 image, same bytes in Retail 70688; addresses in `footprints.rs`).
- [x] A print fades when its game hour is up at the world's clock speed; a held clock keeps it. The instances are rewritten only when prints arrive or fade.

### Snow cover
- [x] While it snows, and in winter at or below 0 °C, snow lies on the terrain, on WMO exteriors and on opaque world M2s: surfaces facing up (normal y from 0.5 to 0.8) take a cold white (TUNABLE) under the scene light, steep faces stay bare, terrain loses its specular; units and previews outside the scene light stay clean; grass is mostly buried (85%).
- [x] Snow covers bare ground over 30 game minutes of snowfall and melts over 120 (TUNABLE), in patches a few yards across while it settles; a held clock shows its weather's ground at once; the first clock after entering starts with its weather's ground.
- [x] The cover is the global shader parameter `survival_snow_cover`, project default 0, written in 1/32 steps only when the step changes (`shader_broadcast`), and back to 0 on leaving; every covered shader skips the snow at 0, so standard play draws as before.

### Light sources
- [x] A replicated `SurvivalLight` lights its unit: torch, lantern and campfire as an omni light, the flashlight as a forward spot of its cone, at hand height, range = the light's radius, in the M2 point-light convention the world shaders decode; the node changes only when the replicated light changes.
- [x] `/light torch|flashlight|lantern|off` sends `SurvivalLightRequest`; outside a survival world it is an unknown command. A refused request shows its reason in the error frame.

### World events
Rules and numbers: game-server `docs/specs/survival-mode.md` section 10 "World events" (WP7b). Protocol: shared-protocol `src/protocol/survival_wp7b_messages.rs` (`WorldEventForecast`, `WorldEventState`, `WorldEventNews`, `SurvivalFlood`, `SurvivalDouseRefused`, `SurvivalWorldEvent`, `SurvivalEventNotice`, `SurvivalShelter`, `SurvivalLightningStrike`, `WORLD_EVENT_*` ids). The server sends every player-facing line; `WorldEventNews` carries a new mid-event report.
- [x] A radio forecast plays in the TalkingHead frame, spoken by its speaker on the Neutral parchment like a horde report and up as long (3 s + 1 s per 3.5 words, 8-20 s); it replaces a playing horde report.
- [x] When the events under way change, each new event's arrival shows once: a `RaidWarningFrame` line in `RAID_WARNING` colour with Retail's `SOUNDKIT.RAID_WARNING` (kit 8959, `raidwarning.ogg` 567397 from local CASC) and a chat line, or a radio report in the TalkingHead frame; each ended event's end line is a system line. An hourly repeat of the same events shows nothing; news that comes while the world loads waits for it. The weather kinds' warnings fit one raid warning line.
- [x] A blizzard (`WORLD_EVENT_BLIZZARD`): the Storm LightParams at 0.75, a whiteout that fogs the scene from the camera at density 120 (half fogged at about 12 yd) and turns the fog and the sky dome a cold grey-white (0.78, 0.81, 0.85) under the scene light, and 9000 flakes driven at 5 yd/s on a (6, 3.5) yd/s wind in a 16 yd box. Inside a WMO interior the camera sees no whiteout and no flakes. Snow covers bare ground in 5 game minutes, and footprints already on the ground fill within the state's `footprint_minutes` (10).
- [x] A blood moon (`WORLD_EVENT_BLOOD_MOON`): the sky dome and the fog turn 60% of the way to a deep red (0.42, 0.06, 0.05) and the ambient light reddens (×1, 0.55, 0.5), outdoors and in.
- [x] Thunderstorms and heat waves look like their weather (storm, clear); other kinds change nothing of the sky. The events' look is part of the sampled sky input, so the world light relights only when it changes.
- [x] Lightning that strikes within 300 yd flashes the sky at once; a strike on the survivor is a raid warning (`You are struck by lightning!`).
- [x] The needs HUD's warmth tooltip shows the shelter status ([needs HUD spec](survival-needs-hud.md)).
- [x] A migration or fire report (`WorldEventNews`) uses the notice it carries: radio reports play in TalkingHead; raid warnings show and sound like event arrivals.
- [x] Flood zones (`WORLD_EVENT_FLOOD`, `SurvivalFlood`) use the map's river LiquidType 5 material and shader, with terrain world-space texture coordinates and terrain-derived MH2O depth inputs instead of full-depth WMO inputs, and clip the surface at sampled terrain above the maximum flood level, so the shoreline follows terrain instead of a flat rectangle. The shoreline reaches a Goldshire road or building; geometry rebuilds only when streamed terrain changes, while the server clock changes only the surface transform. Zones draw only on their map; no mesh or material rebuild runs per frame.
- [ ] Fire patches use replicated game objects with Retail GameObjectDisplayInfo 200 (FileDataID 189118, `world/azeroth/burningsteppes/passivedoodads/bonfire/orcbonfire.m2`). Show 3–6 distinguishable burning patches at about 15 yd with an alive survivor, and play the associated SoundKit 3244 loop (FileDataID 566129, 8–30 yd); the fire effect does not tint the full scene. A failed douse displays the server's `SurvivalDouseRefused.text` in the UI error frame.

### Rebuild guard
- [x] Darkness and weather go through the change-driven world light (`environment`, `sky_cubemap`, `shader_broadcast` counters); the precipitation's materials are built when the precipitation changes and its tint written when the light scale changes (`shader_material`, `material_rebind`); each frame only moves the emitter. Footprint instances count `mesh_build` when rewritten.

## How it works

- [Survival environment](../wiki/systems/survival-environment.md)
- [Retail lighting](../wiki/systems/retail-lighting.md) — the LightParams blend the storm mix extends.
- [Rebuild guard](../wiki/systems/rebuild-guard.md)

## Implementation inventory

- `godot/core/src/survival_sky.rs` — darkness scale, lit step, daylight extrapolation, scene/fog/dome scaling.
- `godot/core/src/world_time.rs` — `light_half_minutes_by`.
- `godot/rust/src/survival_environment/mod.rs` — clock state, weather looks, lightning, `/light`, clock tooltip lines, frame hooks.
- `godot/rust/src/survival_environment/precipitation.rs` — rain and snow particles.
- `godot/rust/src/survival_environment/footprints.rs`, `godot/shaders/footprint.gdshader` — footprints in snow.
- `godot/rust/src/survival_environment/snow_cover.rs`, `godot/shaders/survival_snow.gdshaderinc` (in `terrain`, `wmo`, `m2`, `ground_detail.gdshader`), `godot/project.godot` `survival_snow_cover` — snow cover.
- `godot/rust/src/survival_environment/unit_lights.rs` — unit light nodes.
- `godot/rust/src/survival_environment/world_events.rs`, `godot/ui-model/src/survival_world_events.rs` — event arrivals, ends and mid-event reports, strike warnings and shelter wording; `godot/rust/src/talking_head.rs` the forecast and radio reports; `godot/core/src/ui_sound_kits.rs` `RAID_WARNING`.
- `godot/core/src/survival_flood.rs`, `godot/core/tests/survival_flood.rs` — terrain-clipped, chunk-UV Slow Water geometry for a flood zone; `godot/rust/src/survival_environment/flood.rs` — sample streamed terrain and rebuild the shoreline only when its data epoch changes, then clock the surface; `godot/rust/src/terrain/{objects.rs,wmo_liquid.rs}` — reuse the terrain LiquidType material.
- `godot/shaders/precipitation_process.gdshader`, `godot/shaders/precipitation_draw.gdshader` — drop placement and drawing.
- `godot/rust/src/lighting/assets.rs` — `sample_weather`, Storm LightParams blend, `WaterLight::scale`.
- `godot/rust/src/lighting/mod.rs` — `WorldLighting::sync` survival input.
- `godot/rust/src/world.rs` — unit light sync in `upsert`.
- `godot/rust/src/account.rs`, `godot/network/src/lib.rs`, `godot/network/src/replica/codec.rs` — messages, component codec, `send_survival_light`.
- `godot/rust/src/chat.rs`, `godot/rust/src/minimap.rs`, `godot/rust/src/tooltip_sources.rs` — `/light`, clock and tooltip.

## Tests asserting this spec

- `godot/core/tests/survival_sky.rs` — clock speed and lit step, darkness and dusk, scene/fog/dome scaling.
- `godot/core/tests/world_time.rs` — the realm's lit step unchanged.
- `godot/rust/src/survival_environment/mod.rs` (tests) — weather looks, lightning timing, `/light` parsing, clock tooltip lines, time of day.
- `godot/rust/src/survival_environment/footprints.rs` (tests) — print lifetime at the world's speed and when held, toe-forward placement on level and sloped ground, print size and FootprintTextures row.
- `godot/rust/src/survival_environment/snow_cover.rs` (tests) — settling and melting at the clock speed, winter frost, held clock, steps written once, bare ground on leaving, every covered shader guarded at the project default 0.
- `godot/network/src/replica/coverage_tests.rs` (`full_wire_fingerprint_matches_stock_client_including_layout_hashes`) — the `SurvivalLight` codec.
- `godot/rust/src/lighting/assets_tests.rs` (`storm_weather_mixes_elwynns_storm_light_params_over_its_clear_ones`) — storm 0 equals the standard sample, the Storm mix and its bounds.
- `godot/core/tests/survival_sky.rs` (`a_whiteout_thickens_the_fog_and_whitens_fog_and_sky_outdoors_only`, `a_blood_moon_reddens_the_night_sky_fog_and_ambient_light`), `godot/core/tests/survival_flood.rs` (flood-zone mesh geometry), `godot/rust/src/survival_environment/mod.rs` (event looks, events relook the sky, strike flash), `survival_environment/flood.rs` (clocked water surfaces), `snow_cover.rs` (blizzard settling), `footprints.rs` (blizzard fill), `godot/ui-model/tests/survival_world_events.rs` (forecast, arrivals, reports, ends, warnings, shelter), `godot/rust/src/account_game_modes_tests.rs` (event news, flood and douse wire messages), `godot/core/tests/raid_warning_sound.rs` (kit 8959).

## Current proof

- 2026-11-15, engine `survival/wp7` with shared-protocol `survival/wp7` (b26689c), private game-server `survival/wp7` on loopback UDP 5847, Forever skin, 1280 × 720 headless Vulkan. A Human Builder survivor, created through the game mode drawer and the background step, at the Goldshire start point; time and weather held by `GAME_SERVER_SURVIVAL_ENVIRONMENT`.
  - Day clear (12:00) and day rain (12:00): the Storm LightParams turn the noon grey and misty, rain streaks fall.
  - Night rain (22:30): the scene is dark with rain streaks against the foliage; `/light torch` from a granted Flickering Torch lights a warm 12 yd pool on the cobbles, the tree trunk and the inn steps (`SurvivalLightTorch` OmniLight3D in the scene dump). The minimap clock reads 10:30.
  - Snow (13:00): the ground, tree tops, fence rails and the cart lie under snow, steep roofs bare, the grass buried; flakes fall. A 14 yd walk leaves a trail of alternating dark foot-shaped prints (ball and heel) toe-first along the walk, a sidestep's print turned across it; the close-up is from a top-down camera zoomed to 2 yd (`survival-snow.js` wheel).
  - Shots, scene dumps and drivers: game-engine `data/diagnostics/survival-wp7-2026-11-15/`; 3× crops in `/syncthing/AgentShared/2026-11-15/survival-wp7/`.

## Known gaps (current cycle)

- [ ] A carried torch or lantern model in the hand; the light is shown without a held prop.
- [ ] Weather sound (rain ambience, thunder).
- [ ] The print size's units are INFERRED (inches); the client's draw takes precomputed quads through virtual calls, not traced.

## Out of scope

- The survival HUD clock frame with day, season and weather (spec section 19) — the `ui-survival` crate (WP2 lane); this client shows them in the clock tooltip.
- Zombie sight and hearing changes from light and weather — WP8 on the server.
