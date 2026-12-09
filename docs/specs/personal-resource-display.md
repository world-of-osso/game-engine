# Personal Resource Display

Retail `PersonalResourceDisplayFrame` in the Godot client: the player's health, power, alternate power and class resource bars in one HUD block, enabled by an option.

References (`~/.cache/wow-ui-sim/blizzard-ui/retail/AddOns/`): `Blizzard_SettingsDefinitions_Frame/Combat.lua:14-17`; `Blizzard_PersonalResourceDisplay/Blizzard_PersonalResourceDisplay.lua`, `.xml`, `AlternatePowerBars/ManaAlternatePower.lua`; `Blizzard_EditMode/Mainline/EditModePresetLayouts.lua:756-780`, `Shared/EditModeSettingDisplayInfo.lua:950-1060`; `/syncthing/Sync/Projects/wow/wow-ui-sim/src/cvars.yaml:1013` (`nameplateShowSelf: '0'`); GlobalColor 391.

Visibility reference (Gethe Retail mirror `440c243e015489ff216f2f57a92530ee10643c2d`): `EditModeSettingDisplayInfo.lua:1120–1131`, `EditModePresetLayouts.lua:883`, and `Blizzard_PersonalResourceDisplay.lua:186–203`.

## What it must do

- [x] Option "Personal Resource Display" (`nameplateShowSelf`), off by default, persisted in `options_settings.ron` as `nameplateShowSelf`. It sits in Options → HUD: the client's Options menu has no Combat category, and a fourteenth tab overflows the 454 px tab column.
- [x] Edit Mode → Personal Resource Display → Visibility offers Always (the preset default), In Combat, and Hidden. Outside Edit Mode, the option must be on: Always shows, In Combat follows the local player's combat flag, and Hidden never shows. Edit Mode previews the display so players can select it even when hidden during play. Save the choice with the active layout, not as a global option.
- [x] The authored default is 200 wide, BOTTOM at UIParent BOTTOM + (−410, 380), with 200×15 health and power bars, padding 4, opacity 100%, no bar text, and no class colour.
- [x] Health bar in `PERSONAL_RESOURCE_DISPLAY_DEFAULT_HEALTH_COLOR` (0, 0.8, 0); power bar 4 below in `MANA_BAR_COLOR` for mana, else `PowerBarColor`; both `UI-HUD-CoolDownManager-Bar` over `-Bar-BG` (TOPLEFT −2,3 / BOTTOMRIGHT 6,−7).
- [x] Bar text (`TextStatusBar`, shared `status_text_data`): no `statusText` lock and Show Bar Text off, so text shows only while the pointer is over a bar; health and power force Both (percentage left at x 5, value right at x −5, every power since the bars carry no `powerToken`); the alternate bar shows its value alone (`disableMaxValue`, Numeric). The bars take the pointer like the unit frame bars.
- [x] Alternate mana bar 4 below the power bar for Shadow priests (258) and Balance druids (102), in `PowerBarColor.MANA`.
- [x] `ClassFrameContainer` 200×15 for classes in `CLASS_FRAME_INFO_MAP`, TOP at the last bar's BOTTOM + (0, yOffset − 4) (Paladin −14, Rogue/DK −10, Evoker −12, others −8), with the display's own copy of the class bar (same bar objects as the PlayerFrame's) centred on it. The container counts toward the frame height unless the druid is out of cat form (`HasClassInfo`), so a Frost mage's frame is 61 tall with no points.
- [ ] Not built: Edit Mode settings (size, width, heights, padding, opacity, hide bars, class colour, bar text, hide class bar on the PlayerFrame); heal prediction, absorbs and temp max-health loss; mana cost prediction, builder/spender feedback and full-power pulse.

- [x] Brewmaster shows Stagger even with an empty pool. The fill is unpaid Stagger divided by maximum health, capped at full width. It is green below 30%, yellow at 30%, and red at 60% of maximum health. Other Monk specializations do not show it.
- [x] Augmentation shows Ebon Might even when inactive. Its fill counts down the remaining duration of self aura 395296 on a 0–20 second scale. Other Evoker specializations do not show it.

Retail source: Gethe `live`, `Blizzard_PersonalResourceDisplay/AlternatePowerBars/MonkAlternatePower.lua`, `EvokerAlternatePower.lua`, and `Blizzard_UnitFrame/Mainline/PowerBarColorUtil.lua`.

See [Personal Resource Display alternate bars](../wiki/systems/personal-resource-display.md) for the owner-state and aura timing paths.

## Tests asserting this spec

- `godot/ui-model/tests/personal_resource_display.rs`: rogue health/energy/5 combo points, paladin mana/Holy Power, Frost mage mana only, Shadow priest alternate mana, disabled draws nothing, hover-only Both text, alternate value-only text, three visibility modes and Edit Mode preview.
- `godot/rust/src/ui/hud_edit_polish_tests.rs`: select, save, reload, switch layouts, and revert Personal Resource Display visibility.
- `godot/ui-model/tests/options_policy.rs`: `personal_resource_display_toggle_persists`.
- `godot/ui-model/tests/personal_resource_display.rs`: Brewmaster Stagger width and threshold colors, specialization gating, and the Augmentation Ebon Might range and empty state.
- Live: `godot/tests/personal_resource_display_live.gd` covers Rogue visibility and combat; `godot/tests/personal_resource_stagger_live.gd` covers the empty and active Brewmaster bar in Forever.

## Known gaps (current cycle)

- [ ] Devourer Soul Fragments: the aura feed has stacks, and the client spell catalog has the Dark Heart cumulative cap. The in-form maximum still needs the server's effective Collapsing Star fragment cost; that cost comes from a script-adjusted effect, not a published power cost.
