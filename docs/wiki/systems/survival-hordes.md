# Survival hordes (client)

How a survival world's horde warnings reach the screen: the server's `HordeWarning`, `HordeNearby` and `HordeEnded` (shared-protocol `survival_wp8_messages.rs`, game-server WP8) become a radio report in the native TalkingHead frame, a boss emote with chat line and moan, and a system line. The contract is [docs/specs/survival-hordes-client.md](../../specs/survival-hordes-client.md).

## Content

### Message path

`NetworkBridge` receives the three messages on the survival channel (`network/src/lib.rs`), `Account` decodes them into `AccountEvent::HordeWarning`/`HordeNearby`/`HordeEnded` (`rust/src/account.rs`), and `GameClient` hands them to `rust/src/talking_head.rs`:

- `HordeWarning` → `survival_horde::radio_line` → `TalkingHead::play`. The hud remembers the horde id so `HordeEnded` closes that report only.
- `HordeNearby` → a `ChatMessage` on `ChatType::RaidBossEmote`, which `receive_chat` routes to both the encounter warnings (`RaidWarningFrame`) and the chat log, plus `HORDE_MOAN` through `UiKits::play_world` (files at `sounds/{fdid}.ogg`, unpositioned). Retail plays the `RAID_BOSS_EMOTE_WARNING` sound only on request, so the moan is the only cue.
- `HordeEnded` → `add_system_line(HORDE_ENDED_TEXT)`.

### TalkingHead

Art: every region names a `TalkingHeads-*` member of UiTextureAtlas 604 (FileDataID 1111217). The Forever 1.60.1 export lists that atlas in set 0 only, and ui-toolkit takes only Forever's set-1 members, so both skins resolve the Retail members on the Retail sheet. Retail's no-kit text background (member 4450) is a borderless dark rounded panel; the bordered parchments are the Alliance/Horde/Neutral kits, which a line selects with `TextureKit` (the survival radio uses Neutral). A decode of the sheet (`blp_dxt5.py`, survival-wp8 logs) shows the rows: Alliance, Horde, Neutral parchments at y 1/158/315, the default panel at 472, housing at 629, portrait frames and backgrounds at x 573+.

The state machine and timeline live in ui-model (`TalkingHead`: `play`, `advance`, `close`, `close_immediately`, `view`), so its fade/glow timings are tested without Godot. The host keeps one `RegistryUi` (`TalkingHeadUI`, shown through `show_viewport_screen`) and sets its view every frame; `RegistryUi::set_state` compares views, so steady frames rebuild nothing.

The speaker is a detached creature visual (`WorldUnits::request_detached_visual` with `UnitAppearance::Creature`) in a transparent own-world `SubViewport` under `TalkingHeadFrameModel`, framed by the M2 portrait camera (`unit_portraits::frame_portrait`) and lit by `character_frame::preview::bind_preview_light`. Its `WowAnimationPlayer`s loop AnimID 60 while the line plays and stand (0) once it closes, both through `play_plain_clip` and `WorldUnits::animation_fallbacks`: Marshal Dughan's display 1985 has no EmoteTalk, so `AnimationData` row 60's fallback (0, Stand) plays, as Retail's ModelScene does. The viewport renders only while the frame shows.

The frame's screen stage follows the session screen: it plays in the world, holds (hidden, not advancing) during `Loading` and before the world is entered, and clears when the session leaves the world. The hold matters for survival: the server sends the report on the survival channel when the survivor spawns, which can arrive before the auth channel's `EnterWorldResponse` switches the session to `Loading`. That ordering is possible, not observed: in the live runs the report arrived during `Loading`.

Docking: `bottom_action_bars_top` (shared with the vehicle leave button) plus 15. When the survival needs HUD shows bottom-centred under it, `GameClient::survival_needs_dock` passes its rect (UIParent units from the bottom centre, `RegistryUi::shown_frame_from_bottom_centre`) and the frame stacks 15 above it. Both canvases must share the HUD's UI scale: the TalkingHead canvas is in `for_each_registry_ui`, so `sync_registry_ui_scale` keeps it there.

### Live proof (2026-11-15)

Private server UDP 5848, clock held at 20:00: report on entering (late wording), moans at 190, 110, 40, 100 and 30 yd as the horde passed, the horde's ~40 undead marching along the Lakeridge Highway and overrunning a survivor in its path. Captures in `data/diagnostics/survival-wp8-2026-11-15/shots/`.

## Sources

- Retail `Blizzard_FrameXML/TalkingHeadUI.xml`, `TalkingHeadUI.lua`; `UIParentPanelManager.lua:797-811`; `Mainline/UIParentPanelManagerOverrides.lua:3`.
- `data/db2/active/Emotes.csv` row 1 (`ONESHOT_TALK`), `SoundKit.csv` 1472, `SoundKitEntry.csv` 2164.

## See Also

- [Retail footstep volume](../investigations/retail-footstep-volume.md#other-units-and-the-survival-horde-cue) — isolated horde cue and footstep mixer capture on the unchanged baseline.
- [[survival-environment]] — the other survival client systems (clock, weather, lights).
- [[survival-story]] — world-story radio lines share this TalkingHead host.
- [[rebuild-guard]] — change-driven UI updates.
