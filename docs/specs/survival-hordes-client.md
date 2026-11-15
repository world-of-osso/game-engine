# Survival hordes (client) and the TalkingHead frame

A survival world's hordes reach the client as a radio report in Retail's TalkingHead frame, a boss emote with its chat line and the zombies' moan while a horde is within earshot, and a system line when it ends. The TalkingHead is a native port of Retail's `TalkingHeadFrame` (Blizzard_FrameXML/TalkingHeadUI.xml and .lua), usable by any game system. Rules and numbers: game-server `docs/specs/survival-mode.md` section 9 "Zombies and hordes" (Hordes) and section 19 "Client presentation"; work package WP8 in game-server `docs/wiki/design/survival-architecture.md`. Protocol: shared-protocol `src/protocol/survival_wp8_messages.rs` (`HordeWarning`, `HordeNearby`, `HordeEnded`). How it works: [survival hordes](../wiki/systems/survival-hordes.md).

## What it must do

### TalkingHead frame
- [x] The frame is 570 × 155 with Retail's regions: text background, the speaker's model (115 × 115 at 21, 21) in its portrait background and frame (143 × 143 at 5, 6), the name (Morpheus 22, gold) and line (Friz Quadrata 16, white, shadowed) right of the portrait, the close button (24 × 24, 12 in from the top right), drawn from the `TalkingHeads-*` members of UiTextureAtlas 604 (`interface/talkingheads/talkingheads`, FileDataID 1111217 in `data/textures`; Forever's export has no set-1 members, so both skins draw the Retail ones).
- [x] A line's texture kit picks its art and colours as `TalkingHeadFrameMixin:PlayCurrent`: no kit draws `talkingHeadDefaultAtlases` (TextBackground member 4450, a dark rounded panel; Alliance-PortraitFrame 4451; PortraitBg 4449) with a gold name and white shadowed text; the Alliance, Horde and Neutral kits draw `%s-TextBackground` and `%s-PortraitFrame` (7751/4451, 7752/7750, 7802/7801 parchments) with the default PortraitBg and `talkingHeadFontColor`'s dark name, black text and no shadow.
- [x] A line fades and glows in on Retail's `FadeinFrames` timeline (text background from 0.4 s over 0.75 s, portrait and model over 0.75 s, name at 0.5 s, text at 0.75 s, the top, left and right glow bars) and fades out over 1 s when its duration ends (`Close`, `FadeoutFrames`).
- [x] Long lines shrink from 16 to no less than 12 to fit (`AutoScalingFontStringMixin`).
- [x] It docks bottom-centred `BOTTOM_FRAME_CONTAINER_MARGIN` (15) above the shown bottom action bars in both skins, and 15 above another frame docked in its place (the survival needs HUD), not above one moved elsewhere.
- [x] The close button and a right click on the frame close it at once (`CloseImmediately`); a left click does not.
- [ ] The speaker's model plays its talk animation (`Emotes.db2` 1 `ONESHOT_TALK`: AnimID 60), or the first clip of its `AnimationData` fallback chain the model has (60 falls back to Stand), looped while the line shows, and stands once it closes (seen live, no automated test).
- [x] A line that comes while the world loads, or just before it (a survival report sent as the survivor spawns can beat the world entry response), waits hidden and plays once the world shows; leaving the world drops it.
- [x] Hidden, the frame's text keeps its 16 font size (the projection refuses a 0 one).
- [ ] The frame follows the HUD's UI scale like the other in-world canvases (seen live: it docked far above the needs HUD while it laid out at UIParent scale).

### Horde warnings
- [x] The radio report names the horde's rounded size (tens), where it gathers, its route, its destination, and its departure and arrival as `day N at HH:MM` on the world's clock (days from 1 at midnight); a report sent after the horde set out (`sent_at` past `departs_at`) says when it left. It is spoken by the report's speaker (Marshal Dughan, display 1985) on the Neutral parchment (a survival world holds survivors of every race; the kit carries no faction crest) and stays up 3 s plus 1 s per 3.5 words, from 8 to 20 s.
- [x] A horde within earshot (`HordeNearby`) is a raid boss emote and its chat line naming the compass point and rounded distance (tens of yards), short enough for one `RaidWarningFrame` line.
- [x] With the emote the client plays the zombie's pre-aggro moan: SoundKit 1472 (VolumeFloat 0.689999998), its one SoundKitEntry 2164, `zombiepreaggro.ogg` (FileDataID 565186) from local CASC.
- [ ] `HordeEnded` adds the system line "The radio goes quiet: the horde has dispersed." and closes that horde's report (no automated test).

## How it works

- [Survival hordes](../wiki/systems/survival-hordes.md)
- [Rebuild guard](../wiki/systems/rebuild-guard.md) — the TalkingHead canvas rebuilds only when its view changes (`RegistryUi::set_state` compares the view).

## Implementation inventory

- `godot/ui-model/src/talking_head.rs` — TalkingHead state, timeline, view and screen.
- `godot/ui-model/src/survival_horde.rs` — report, emote and world-time wording.
- `godot/ui-model/src/ui/screens/main_action_bar_component.rs` — `bottom_action_bars_top`, shared with the vehicle leave button.
- `godot/rust/src/talking_head.rs` — TalkingHead canvas, speaker model and talk animation, horde message handling.
- `godot/rust/src/survival_hud.rs` — `survival_needs_dock` for the TalkingHead's stacking.
- `godot/rust/src/ui/mod.rs` — `show_talking_head`, `shown_frame_from_bottom_centre`.
- `godot/rust/src/unit_portraits.rs` — `frame_portrait` (the speaker's M2 portrait camera).
- `godot/rust/src/sound_ui_kits.rs`, `godot/rust/src/sound_client.rs` — `play_world`, `play_world_sound_kit`.
- `godot/core/src/survival_sounds.rs` — `HORDE_MOAN`.
- `godot/rust/src/account.rs`, `godot/network/src/lib.rs`, `godot/rust/src/lib.rs` — message routing and the canvas's UI scale.

## Tests asserting this spec

- `godot/ui-model/tests/talking_head.rs` — regions, timeline, fade out, text shrinking, docking and stacking, clicks.
- `godot/ui-model/tests/survival_horde.rs` — report wording and duration, late report, world time, compass and emote, emote width.
- `godot/core/tests/survival_sounds.rs` — the moan kit against the DB2 rows and the Ogg copy.
- `godot/rust/src/talking_head.rs` `a_line_plays_in_the_world_waits_while_it_loads_and_ends_outside_it`.

## Known gaps (current cycle)

- [ ] Retail talking heads from quests and dungeons (`TALKINGHEAD_REQUESTED`, voice lines) are not wired; only the survival radio uses the frame.
- [ ] In the Forever HUD preset the docked frame overlaps the right edge of the bottom-left player frame by about 60 px; Retail's bottom container does not avoid unit frames.

## Out of scope

- The horde's simulation, schedule and messages: game-server WP8.
- Infection from bites: WP6.
