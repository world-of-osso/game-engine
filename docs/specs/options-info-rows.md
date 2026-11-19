# Options row descriptions

[Game Menu → Options](game-menu-settings.md) shows descriptions only while the pointer is over their row or control, in both Modern and Forever.

## What it must do

- The tooltip shows the row label as its title and the unchanged description as its body. Long descriptions wrap in the tooltip. It disappears when the pointer leaves the row and its controls.
- Descriptions are not drawn inline or counted toward row heights. Keep existing labels, controls, actions and category membership, including informational rows and rows with enabled or disabled buttons.
- Search still matches description text, case-insensitively. The Graphics options list still scrolls to Bloom Intensity and Particle Density.

## Retail reference

Gethe/wow-ui-source, `Interface/AddOns/Blizzard_Settings_Shared` at `ab5cb850a3f65e742959e379c4689353a2f4549f`:

- [`Blizzard_SettingControls.lua:301–303,331–341`](https://github.com/Gethe/wow-ui-source/blob/ab5cb850a3f65e742959e379c4689353a2f4549f/Interface/AddOns/Blizzard_Settings_Shared/Blizzard_SettingControls.lua#L301-L341): `SettingsListElementMixin` sets the list label from the initializer and registers `InitializeSettingTooltip` on the tooltip region.
- [`Blizzard_SettingControls.lua:26–51,60–62`](https://github.com/Gethe/wow-ui-source/blob/ab5cb850a3f65e742959e379c4689353a2f4549f/Interface/AddOns/Blizzard_Settings_Shared/Blizzard_SettingControls.lua#L26-L62): `DefaultTooltipMixin` owns, shows and hides the tooltip on pointer enter and leave. `InitializeSettingTooltip` passes the name and description to `Settings.InitTooltip`.
- [`Blizzard_Settings.lua:288–297`](https://github.com/Gethe/wow-ui-source/blob/ab5cb850a3f65e742959e379c4689353a2f4549f/Interface/AddOns/Blizzard_Settings_Shared/Blizzard_Settings.lua#L288-L297) adds the title and description to `SettingsTooltip`, declared in [`Blizzard_SettingsPanel.xml:115`](https://github.com/Gethe/wow-ui-source/blob/ab5cb850a3f65e742959e379c4689353a2f4549f/Interface/AddOns/Blizzard_Settings_Shared/Blizzard_SettingsPanel.xml#L115). The client matches this hover behavior, not Blizzard's wording.

## Tests asserting this spec

- `godot/tests/options_info_rows.gd` opens the offline Game Client's Options. It checks Graphics and AddOns information rows, enabled and disabled button hover, unchanged tooltip text, absence of an inline copy, and dismissal on pointer exit. Run once per skin (`GODOT_OPTIONS_INFO_SKIN=modern` for Modern; otherwise Forever). `GODOT_OPTIONS_INFO_SHOTS=<directory>` saves the optional Forever Graphics crop.
- `godot/ui-model/tests/options_views.rs` checks that description-only search still finds its row. `forever_quest_windows.rs` checks the Modern trees and Graphics scrolling in both skins.
