# Survival story and prestige

The server owns world progress, approved text, campaigns and resets. The native client displays its messages through the existing scenario tracker and TalkingHead host, plus the collector, legacy picker, confirmation and chapter toast. The [client spec](../../specs/survival-story-client.md) defines the surface contract.

## State and routing

`account.rs` decodes story messages into `SurvivalStoryState`. Its collector keeps the server object ID; the presentation contains only cards and viewport data. A choice must occur in the current offer before confirmation can send its key. `SurvivalPrestigeRoster` updates the game-mode roster; `SurvivorResets` is a registered replica component used by player tooltips. On entry and relink, `SurvivalLegacyJournal` sends the character's current perk effects and reset rank. Only the matching character and campaign can show the rank group and read-only tooltip rows in Skills.

`survival_story.rs` compares the current view with the last shown view before updating its RegistryUi. The chapter toast uses the existing timed alpha progression. Radio messages use the shared [[survival-hordes]] TalkingHead model host, not a second portrait implementation.

The scenario tracker renders a progress-bar criterion when `ScenarioProgress` carries the existing `ACHIEVEMENT_CRITERION_FLAG_PROGRESS_BAR`. The server sends Horde Pressure with that flag only during reclamation. The tracker displays the percentage of the authoritative maximum and does not mark the pressure as complete. A replacement scenario snapshot without the criterion removes the bar; no protocol layout changes.

## Act II: work at story objects

Using a granary or the signal-tower worksite starts the existing field-work cast. `SurvivalFieldWorkProgress` provides the approved title and a Retail item ID for the icon. `SurvivalFieldWorkFailed` carries the approved refusal to UIErrorsFrame. The client does not infer a title from the object entry. The server owns duration, eligibility, interruption and contribution; the client sends the same object-use and cancel requests it sends for the other field activities.

## Chapter completion and objective places

`SurvivalStoryPois` replaces a chapter's POIs for the receiving copy. `survival_story::story_map_pins` uses the canonical `UiMapAssignment` transform; the minimap uses its own rotation, projection and clipping. The world-map pin uses Retail `AreaPOIPinTemplate` and `BaseMapPoiPinMixin:SetTexture` (atlas dimensions), with `poi-town` from `UiTextureAtlasMember` 6050 (32 × 32 on atlas 647, FDID 1121272). The minimap uses the same art at the existing 16-pixel minimap POI size. Each pin uses its snapshot index for the frame key, since one Act II criterion has six farmsteads.

The toast queue plays `UI_SCENARIO_STAGE_END` (Retail `SoundKitConstants.lua`, kit 31757 and entry 61667, FDID 648557) on opening an alert. The Retail toast frame uses atlas member 5009 (`legioninvasion-toast-frame`, FDID 1243535). The XP-only alert uses `interface/icons/xp_icon.blp` (FDID 894556), the same asset used by `DungeonCompletionAlertFrameReward_SetRewardXP` in Retail `AlertFrameSystems.lua`. The alert does not wait for item catalog initialization unless its payload contains items.

## Valley of Heroes gate

`SurvivalStormwindGate` gives the selected survivor the campaign's current phase on entry and after Act V. The client uses the same group-32 leaf rotation as the server on ADT placement 5457395 only. `WmoBuild` keeps the original and posed render batches, and `WmoCollisionBodies` switches group 32 to the matching collision shape. Neither the Retail bytes nor the shared WMO cache changes. The other groups, placements and standard map 0 keep their authored state.

## Logout lifecycle

VERIFIED, SOURCE: a successful prestige result goes through `GameClient::finish_logout`, which ends the account transport, resets the host world and shows the account screen. Calling only `Account::logout_to_character_select` left the host world attached.

VERIFIED, SOURCE: scenario objectives lock their first world-copy ID and reject another copy until reset. Logout now clears both copy-scoped objective models before token authentication. The UDP fixture sends 13/30 in copy 4001, then requires 0/30 from copy 4002 after roster re-entry.

## Retail geometry and discovered defects

VERIFIED, SOURCE/TEST: ContributionCollectionFrame is 869×579 with 62 px top padding, 45 px left padding, 256 px cards and 8 px spacing. State colours come from ContributionStyle rows 1–4: yellow under construction, green active, red under attack and grey destroyed. A separate collector title and item row are not in the Retail template; the item belongs in the contribute button.

VERIFIED, PRIVATE LIVE/TEST: nested legacy artwork previously added its parent offset a second time. Child artwork now uses local coordinates. The confirmation previously used a higher strata than its buttons, which put the buttons behind the popup. PlayerChoice uses HIGH and the popup and its buttons use DIALOG. Captures and targeted tests cover both corrections.

## Final presentation corrections

VERIFIED, SOURCE/PRIVATE LIVE: legacy cards display the server-filled approved description on their parchment body. The collector banner measures its project name and reduces the font size when required; the complete `Supplies for the Lion's Pride` title is visible. Survivor cards show `Level N <race> <background>` without the carrier class.

VERIFIED, LOCAL RETAIL BYTES/PRIVATE LIVE: Steady Breathing uses lungs, FDID 134343 (`interface/icons/inv_misc_organ_06.blp`); Road Legs uses sprint, FDID 132307 (`interface/icons/ability_rogue_sprint.blp`). Their mappings are in `data/community-listfile.csv` rows 27651 and 25619. The approved descriptions show `Stamina regenerates 6% faster.` and `You move 2% faster.` in the final card render.

## Assets and evidence

VERIFIED, LOCAL CASC: newly required UI textures are FDIDs 1579862, 1579863, 2142239, 2142322, 2142370 and 4822549. The lead published them to the shared texture cache; bundle publication remains a separate integration step. Stage copies are under `/home/osso/.worktrees/logs/survival-wp15/assets/`.

VERIFIED, POST-WP16 PRIVATE LIVE: accepting Steady Breathing ended StoryWren's session. After selecting Survival again, its card showed `Level 1 Human Builder` and `Campaign 2 · Reset 3`; re-entry showed `Reset 3` in the player tooltip and Campaign 2's own tracker counts. The generic logout path first shows the standard roster; mode selection is explicit.

Live WebPs and native UI trees are under `/home/osso/.worktrees/logs/survival-wp15/captures/`. The seven selected nearest-neighbour 3× crops are in `accepted-3x/`; `accepted-crop-manifest.json` records source hashes, crop rectangles and output dimensions. These are local visual proof for lead review, not bundle-publication proof. The radio crop includes the real Argent Healer 27305/display 24936 with its loaded authored portrait and approved caption.

## Sources

- game-server `docs/specs/survival-mode.md`, section 22, and `crates/server-survival/data/story_strings.tsv` — requirements and approved prose.
- Local Retail `Blizzard_Contribution/Blizzard_Contribution.xml` and `.lua` — collector geometry and state colour application.
- Local Retail `Blizzard_PlayerChoice` XML and `Blizzard_StaticPopup_Game/GameDialog.xml` — legacy frame and confirmation sources.
- `godot/ui-survival/tests/story.rs`, `ui-model/src/survival_story.rs`, and `rust/src/account_game_modes_tests.rs` — client proof.

## See Also

- [[survival-hordes]] — shared radio portrait and timing.
- [[survival-bases]] — world structures and claims that a reset leaves behind.
