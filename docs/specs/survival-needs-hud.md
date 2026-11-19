# Survival needs HUD

The survival needs HUD shows a survivor's heartbeat, hunger, thirst and warmth rings, waterskin and timed comforts bottom-centred above the action bars, a thirst blur, a frost or warm screen edge, and the group's ring fills on party frames. The server owns every value: game-server `docs/specs/survival-mode.md` section 19 "Needs HUD" is the design (layout and behaviour of the Gnomnom addon, art our own or Retail), section 5 the needs it shows. The client turns `SurvivalStatus` and `SurvivalPartyNeeds` into `SurvivalNeedsHud` state (ui-model) and draws it with the `game-engine-ui-survival` frame plus native shader overlays.

## What it must do

- [x] `SurvivalStatus` and `SurvivalPartyNeeds` reach the host as account events; the network bridge receives both.
- [x] Without a status the HUD is hidden; leaving the world forgets the status.
- [x] Place: bottom-centred, 4 units above the topmost bottom action bar (Forever: Action Bar 3; Modern: the third bottom row, which also clears the cast bar), from the active HUD preset (`HudLayout::survival_needs`; lead decision 2026-11-15 after the Gnomnom reference, replacing "90 above the screen centre"). The rings stay below the screen centre and clear of the action bars and the cast bar. Live: engine `survival/wave1` on a private server (UDP 5850), Goldshire, 1920 × 1080 Forever: the frame sat at (796, 787, 328 × 150), its bottom 4 px above Action Bar 3 (y 941), and HUD Edit Mode drew its "Survival Needs" mover on the same rect (`data/diagnostics/survival-wave1-2026-11-15/shots-w/`, crops in `/syncthing/AgentShared/2026-11-15/survival-wave1/`).
- [x] Layout at UI scale 1: one frame, bottom row heart 48 px, hunger, thirst and warmth rings 64 px, waterskin 48 px, 10 px apart, the 48 px elements centred on the rings; a value label under each; the comforts row (44 px) centred over the rings and hidden while no comfort is active.
- [x] Ring fills: hunger `(100 − Hunger)/100`, thirst `(100 − Thirst)/100`, warmth `(T − 34 °C)/3 °C` clamped; labels satiety `NN%` (until body weight is in the design), body water `(100 − Thirst) × 20` ml, body temperature `36.6°`, red above Hot (38.5 °C); the heart label is the shown bpm.
- [x] The player's hunger, thirst and warmth rings ease from the currently visible fill to each new server target. The first snapshot shows immediately; labels and tooltips show the latest server values. Passive drift retargets without a snap or a new feedback flash.
- [x] Food, drink and waterskin sips display the server-reported duration on the existing Forever player cast bar, with the draining [Forever player channel style](../wiki/systems/player-cast-feedback.md#source-contract) and the consumed item's name and icon, independent of building or repair art. Escape requests field-action cancellation; the server result gives the usual Interrupted feedback. The hunger/thirst rings follow the received portions during the channel and settle at the last authoritative values after interruption, subject to passive needs drift. The client does not predict or apply item yield.
- [x] A hunger or thirst gain of more than 10% of the full ring briefly highlights the newly filled arc for up to 0.5 seconds. Warmth does not flash: a higher temperature is not necessarily an improvement. No spender or full-resource pulse plays.
- [x] The thirst arc animates without replacing its node or material. The November 18 pre-channel private Forever proof below measures moving pixels and rebuild counts separately from the shared shader clock.
- [x] Ring tooltips: value and state name, net change per game hour and each server contributor with its share; warmth shows the felt temperature, rising/falling trend, each contributor, fever and the temperature the body moves toward.
- [x] The warmth tooltip's second line is the shelter status from `SurvivalShelter` (game-server spec section 10 "World events"): `Sheltered: indoors, under a roof, by a fire` (the ones that hold) in `GREEN_FONT_COLOR`, `Exposed to the blizzard` (or thunderstorm, heat wave) in `RED_FONT_COLOR` while an event under way reaches the survivor (its name from the server), else `Exposed` in white; the breakdown names the `Blizzard` chill and the thirst ring the `Heat wave` share (`godot/ui-model/tests/survival_world_events.rs`).
- [x] The waterskin shows its water level and greys out when empty or missing; a left-click drinks a sip (`UseItem` on its bag slot) or, at open water, fills it (`FillWaterskin`); its tooltip says which.
- [ ] A waterskin with unboiled water shows the approved right-click hint. Right-click asks the server to boil that waterskin (`BoilWaterskin`). The server owns campfire reach and reports the cast bar, refusals, and the boiled state. Escape interrupts the cast as field work.
- [x] Screen edge: frost below 36 °C, stronger below 35 °C; warm glow above 38.5 °C, stronger above 39.5 °C; off with the `survivalScreenEdge` HUD option. It shares one change-driven shader overlay with the thirst blur.
- [x] Thirsty and Parched blur the world view; the screen overlay changes only when these states or the edge tint change.
- [x] Party: each group-mate with ring values gets three small ring fills on its portrait and compact party frames.
- [x] The frame is a HUD Edit Mode element ("Survival Needs") so it moves and locks like the other HUD frames; its placement is saved relative to the bottom centre and Reset Selected returns it to the preset place.
- [ ] Ring frames, fills, the waterskin level and the heart's beat are shader overlays whose uniforms change only when a shown value changes (rebuild guard); the heart beats at the shown rate on the shader clock. Live: rebuild guard idle check in a survival world.
- [x] Live proof: a Forever capture of the HUD in Stormwind Countryside with 3× crops of every ring, label, the heart, the waterskin and a breakdown tooltip. Goldshire, 1920×1080, survivor at 35.6 °C: `data/diagnostics/survival-wp2-2026-11-15/live5/` (also `/syncthing/AgentShared/2026-11-15/survival-wp2/`) — HUD and per-element 3× crops, side by side with the reference, thirst and warmth tooltips, the waterskin before and after a sip (626 → 853 ml) and the frost edge against a 36.6 °C run.

## How it works

- game-server `docs/wiki/design/survival-architecture.md` — client split and WP2.
- Retail [`SmoothStatusBar.lua`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_SharedXML/SmoothStatusBar.lua#L3-L23) uses `FrameDeltaLerp(..., 0.25)` and stops when the remaining error is `< 0.00001` of the range. [`MathUtil.lua`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_SharedXMLBase/MathUtil.lua#L56-L62) scales the lerp weight by elapsed seconds × `60.0`, clamped to 1. There is no fixed Retail fill timer. The HUD uses its frame-rate-independent 60 Hz equivalent: remaining error × `0.75^(60 × elapsed seconds)`, then snaps the last `< 0.00001`. A 12.5-point sip settles at about 547 ms (550 ms on the 33rd 60 Hz frame); a full-range change takes at most 41 reference frames (683 ms).
- Retail [`PlayerFrame.xml`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_UnitFrame/Mainline/PlayerFrame.xml#L149-L165) uses loss and heal-prediction layers for health; it attaches `BuilderSpenderFrame` to [power](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_UnitFrame/Mainline/PlayerFrame.xml#L237-L254). [`UnitFrame.lua`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_UnitFrame/Mainline/UnitFrame.lua#L836-L856) gates it at `> 0.1` of the range. [`BuilderSpenderFrame.lua`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_UnitFrame/Mainline/BuilderSpenderFrame.lua#L26-L62) sweeps the gain edge linearly over `0.5` seconds at authored [alpha `0.75`](https://github.com/Gethe/wow-ui-source/blob/live/Interface/AddOns/Blizzard_UnitFrame/Mainline/BuilderSpenderFrame.xml#L2-L12). The HUD adapts this gain cue to the filling arc of the two supplies; it does not copy combat-only feedback.
- The existing [shared material clock](shared-material-clock.md) advances the ring shader. Target changes and one-time span retirement write the existing material through the [rebuild guard](../wiki/systems/rebuild-guard.md); interpolation does not resync the registry or write materials each frame.
- Art: `inv_misc_bowl_01` (133748), `spell_fire_fire` (135805), `inv_drink_waterskin_01` (132820) are Retail icons; the heart and the drop are drawn by `scripts/survival_hud_art.py` (`godot/ui/survival/`); the bronze rings and fills are drawn by the overlay shader. No addon image is used.

## Implementation inventory

- `godot/ui-model/src/survival_needs_hud.rs` — `SurvivalNeedsHud`: fills, labels, tooltips, waterskin, screen edge, comfort labels, party ring fills.
- `godot/ui-survival/src/needs_hud_component.rs` — the rsx! frame and its layout.
- `godot/rust/src/ui/survival_needs.rs` — HUD canvas, ring/heart/waterskin shader overlays.
- `godot/rust/src/survival_hud/ring_motion.rs` — ring targets, continuous retargeting and gain feedback.
- `godot/ui-model/src/survival_fields.rs` and `godot/rust/src/spells/casting.rs` — consumption field-action progress, item name/icon and standard player channel/cancel path.
- `godot/rust/src/survival_hud.rs` — host: status/party events, waterskin click, thirst blur and temperature edge overlay, party frame rings.
- `godot/rust/src/account.rs` — message routing, `send_fill_waterskin`.
- `godot/network/src/lib.rs` — bridge subscriptions.
- `godot/ui-model/src/hud_edit_elements.rs` — Edit Mode element.
- `godot/ui-model/src/ui/hud_layout.rs` — `HudLayout::survival_needs`, the preset places.
- `godot/core/src/client_options_data.rs` — `survivalScreenEdge` option.
- `scripts/survival_hud_art.py`, `godot/ui/survival/{heart,drop}.png` — own art.

## Tests asserting this spec

- `godot/ui-model/src/survival_needs_hud_tests.rs` — fills, labels, red hot label, tooltips, waterskin, thirst blur, screen edge, heart/comfort labels, party fills.
- `godot/ui-survival/tests/needs_hud.rs` — hidden without status, row layout and labels, tooltips, waterskin click/desaturation, comforts row, overlay frames.
- `godot/rust/src/survival_hud.rs` tests — waterskin click target, party frame rings.
- `godot/rust/src/survival_hud/ring_motion.rs` tests — interpolation timing, consecutive channel targets, drain and duplicate retargets, resource-only feedback, and cooling/warming from the current fill.
- `godot/ui-model/src/survival_fields_tests.rs` — survival consumption channel, icon item, Escape eligibility and interrupted fade data.
- `godot/ui-model/src/survival_bases_tests.rs` — build drawer art does not replace a field action's item icon.
- `godot/rust/src/account_game_modes_tests.rs` — survival condition messages reach the host.
- `godot/rust/src/ui/hud_layout_tests.rs` `survival_needs_hud_sits_bottom_centre_above_the_action_bars` — both presets: centred, 4 above the top bar, rings clear of bars and cast bar; `survival_needs_hud_moves_in_hud_edit_mode` — the real frame gets its mover and a saved placement moves it with its rings.

## Private Forever sip proof — 2026-11-18

VERIFIED (1920×1080, real waterskin click): the server reduced the waterskin by 250 ml and raised the thirst fill target by 12.5 percentage points, within passive drift. The rendered blue arc covered 261, 273, 288, then 305 of 360 angular samples: before, at 45 and 68 ms on the material clock, and after 550 ms. Both mid-fill frames show the gain highlight at the advancing edge. The capture used a 1/8-speed local client clock to retain intermediate draws on a host with intermittent frame stalls. The private server ran at its ordinary rate; these crops do not certify wall-clock timing.

VERIFIED (rebuild guard): across 259 frames covering that sip, the ring node and material identities did not change. There were no UI tree, layout, theme or mesh rebuilds, eight uniform changes, and two shader-material creations from the spell-effect models. The 259 shader broadcasts were the existing shared clock. A separate 1×-clock real-sip window had no UI tree rebuilds, seven uniform changes, and two spell-material creations over 89 frames; it missed the initial draw interval. Crops and both receipts: `/syncthing/AgentShared/2026-11-18/needs-gauge-anim/`.

## Private Forever channel proof — 2026-11-19

VERIFIED on UDP 5984 with a real bag right-click and HUD waterskin click at 1920×1080. Tough Jerky and the Filled Blue Waterskin showed their own name and Retail icon and used seated animation 61. The Jerky bar drained from 288 to 169 px before Escape showed `Interrupted` with the Jerky icon. The food was not refunded. The hunger fill target rose from 59.7% to 67.0% during the channel and retained 71.3% after the interrupt faded; a full Jerky would add 20 points, before passive drift. Rendered hunger arc samples: 216 → 242 → 258 of 360. The 3 s sip drained from 280 to 172 px at the mid-channel sample, spent 250 ml up front, and raised the thirst fill from 59.5% to 72.0%, within passive drift. Rendered thirst arc samples: 216 → 231 → 261 of 360. Crops and receipts: `/syncthing/AgentShared/2026-11-19/eat-channel/`.

## Known gaps (current cycle)

- [ ] The separate long idle-world rebuild guard (`godot/tests/rebuild_guard_live.gd`) is not part of the sip proof.

- [ ] Body weight label (candidate C1) and comforts (candidate C3) wait for design changes on the server; the comforts row is ready but nothing adds a comfort.
- [ ] The protocol revision is shared-protocol `survival/wave1`; building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands.
- [ ] With a comfort shown, the Forever comforts row (60 units above the rings) reaches the cast bar at BOTTOM (0, 268); nothing adds a comfort yet. The pet action bar slot (4 above Action Bar 3) overlaps the frame; survivors have no pet bar.
- [x] The Forever PlayerFrame keeps the survivor's health and labels its stamina current and maximum in place of the class resource. Fatigue, wetness and last-noise readouts sit below it. Carry weight stays in the backpack, injuries and infection in the conditions row, and day, season and weather in the minimap clock tooltip (§19). `forever_survivor_power_uses_stamina_and_renders_its_condition_readouts` checks the frame; the lead accepted both private Forever crops in `AgentShared/2026-11-18/survival-spec-gaps-5/`.

## Out of scope

- The addon's own images — user decision: copy layout and behaviour, never the images.
- Heartbeat gameplay effects (candidate C6).
