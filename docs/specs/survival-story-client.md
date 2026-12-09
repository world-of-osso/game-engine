# Survival story and prestige client

The client presents the world-shared survival story and prestige decisions from game-server `docs/specs/survival-mode.md` section 23. [The system page](../wiki/systems/survival-story.md) describes the native hosts and wire routing.

## What it must do

- [x] Present server story progress in the existing scenario tracker, approved radio lines in TalkingHead, and chapter rewards in the invasion alert toast.
- [x] During reclamation, show the server's Horde Pressure as a 0–100% bar in the story tracker, including at zero or maximum pressure. Outside reclamation, omit the bar. It is not a completion objective.
- [x] Show the server-authored Act II work title and Retail item icon on the existing player cast bar. Show the precise refusal in UIErrorsFrame; interrupt the cast on server cancellation.
- [ ] Wrap long scenario objective labels to two lines without covering the next objective.
- [ ] Replace the active chapter's area POIs on the world map and minimap, without showing another campaign's pins. The world map shows the place label on hover.
- [ ] A chapter with only experience still opens the invasion alert, using the Retail XP icon; the scenario stage end sound plays when its toast opens.
- [x] Use the Retail ContributionCollectionFrame layout, per-state artwork and state colours. Fit the complete project name within its banner without truncation; send only an available contribution ID and close the active collector by object identity.
- [x] Hover a building project's Contribute button to see its selected supply and carried/required count. Show the count even when the button is disabled for missing supplies. Do not include bank stock or a quest reward.
- [x] Page the offered legacy choices through PlayerChoiceFrame. Show each approved, value-filled effect description on the card body. Use lung/stamina artwork for Steady Breathing and boots/sprint artwork for Road Legs. A choice opens the approved reset confirmation; confirmation sends only an offered, selected legacy.
- [x] Show `Level N <race> <background>`, campaign and reset rank in character select, and reset rank in the player tooltip.
- [ ] In a survivor's Skills tab, show its earned legacy perks in a collapsible rank group. The perk tooltip shows its current cumulative effect. No other character or campaign may show the list.
- [x] Route story, prestige roster and replicated reset-rank data through the native account and replica codec paths. Standard characters do not receive survival presentation.
- [ ] In each Stormwind Countryside Survival campaign, show the original Valley of Heroes leaves closed before that campaign completes Act V and open after it completes. Local movement uses the same WMO pose. Joining or relinking starts with closed leaves until a fresh server phase matches the selected survivor and campaign. The current survival session identifies the campaign; before that session arrives, the selected survivor's roster identifies it. Never use another campaign’s phase or the chapter-end toast. Standard map 0 keeps the authored pose and collision.
- [x] A successful prestige reset uses the full host logout path: detach the character world, retain account authentication and remain at character select without auto-entry.

## How it works

- [Survival story](../wiki/systems/survival-story.md)
- [Survival hordes](../wiki/systems/survival-hordes.md) — shared TalkingHead host

## Implementation inventory

- `godot/ui-model/src/survival_story.rs` — collector and prestige state, offered-choice validation and server radio projection.
- `godot/ui-survival/src/story_component.rs` — collector, legacy choices, reset confirmation and chapter toast.
- `godot/rust/src/survival_story.rs` and `ui/survival_story.rs` — native state sync and input dispatch.
- `godot/rust/src/account.rs`, `talking_head.rs`, `tooltip_units.rs` — message routing and existing HUD integrations.
- `godot/session/src/game_modes.rs` and `godot/network/src/replica/codec.rs` — roster metadata and replicated reset rank.

## Tests asserting this spec

- `godot/ui-survival/tests/story.rs` — layouts, local child coordinates, state colours, selected supply and carried counts on hover, paging and popup actions.
- `godot/tests/survival_contribution_hover_capture.gd` — Forever hit test and rendered captures of the stocked and missing-supply tooltip.
- `godot/ui-model/tests/scenarios.rs` — a long Act I criterion stays above the next objective; the Forever Act II tracker changes the granary count from 0/6 through 5/6 to 6/6 and shows the check only at completion; the reclamation bar fills at the authoritative pressure, never shows a completion check, and disappears when absent from the snapshot.
- `godot/ui-model/src/survival_story.rs` tests — collector identity, approved server radio and offered legacy selection.
- `godot/rust/src/account_game_modes_tests.rs` — real decoded messages reach the correct client state.
- `godot/ui-model/tests/roster_mapping.rs` — campaign/reset card mapping.
- `godot/network/src/replica` tests — full fingerprint and missing/unknown codec errors.
- `godot/core/tests/survival_story_radio.rs` — the real Argent Healer 27305/display 24936 has an imported profile, ten authored choices and a decodable body bake.
- `godot/network/examples/native_input_fixture/logout.rs` and `godot/tests/world_logout_flow.gd` — actual UDP prestige result, token re-authentication and 18 seconds of detached character select.

## Known gaps (current cycle)

- [ ] Render and verify Act III–V objective places as their server chapters are authored.

## Out of scope

Acts III–V content, and new player magic. Story and prestige prose remains owned by the server's approved `story_strings.tsv` table.
