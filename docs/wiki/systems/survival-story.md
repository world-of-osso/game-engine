# Survival story and prestige

The server owns world progress, approved text, campaigns and resets. The native client displays its messages through the existing scenario tracker and TalkingHead host, plus the collector, legacy picker, confirmation and chapter toast. The [client spec](../../specs/survival-story-client.md) defines the surface contract.

## State and routing

`account.rs` decodes story messages into `SurvivalStoryState`. Its collector keeps the server object ID; the presentation contains only cards and viewport data. A choice must occur in the current offer before confirmation can send its key. `SurvivalPrestigeRoster` updates the game-mode roster; `SurvivorResets` is a registered replica component used by player tooltips.

`survival_story.rs` compares the current view with the last shown view before updating its RegistryUi. The chapter toast uses the existing timed alpha progression. Radio messages use the shared [[survival-hordes]] TalkingHead model host, not a second portrait implementation.

## Logout lifecycle

VERIFIED, SOURCE: a successful prestige result goes through `GameClient::finish_logout`, which ends the account transport, resets the host world and shows the account screen. Calling only `Account::logout_to_character_select` left the host world attached.

VERIFIED, SOURCE: scenario objectives lock their first world-copy ID and reject another copy until reset. Logout now clears both copy-scoped objective models before token authentication. The UDP fixture sends 13/30 in copy 4001, then requires 0/30 from copy 4002 after roster re-entry.

## Retail geometry and discovered defects

VERIFIED, SOURCE/TEST: ContributionCollectionFrame is 869×579 with 62 px top padding, 45 px left padding, 256 px cards and 8 px spacing. State colours come from ContributionStyle rows 1–4: yellow under construction, green active, red under attack and grey destroyed. A separate collector title and item row are not in the Retail template; the item belongs in the contribute button.

VERIFIED, PRIVATE LIVE/TEST: nested legacy artwork previously added its parent offset a second time. Child artwork now uses local coordinates. The confirmation previously used a higher strata than its buttons, which put the buttons behind the popup. PlayerChoice uses HIGH and the popup and its buttons use DIALOG. Captures and targeted tests cover both corrections.

## Assets and evidence

VERIFIED, LOCAL CASC: newly required UI textures are FDIDs 1579862, 1579863, 2142239, 2142322, 2142370 and 4822549. The lead published them to the shared texture cache; bundle publication remains a separate integration step. Stage copies are under `/home/osso/.worktrees/logs/survival-wp15/assets/`.

VERIFIED, PRIVATE LIVE: accepting a legacy ended StoryWren's session. After selecting Survival again, its card showed `Campaign 1 · Reset 1`; re-entry showed level 1 and the player tooltip showed `Reset 1`. The generic logout path first shows the standard roster; mode selection is explicit.

Live PNG/WebP captures, native UI trees and crops are under `/home/osso/.worktrees/logs/survival-wp15/captures/`. Do not treat a visible tree entry or a pre-animation screenshot as visual proof. The radio capture must include the loaded portrait and readable caption.

## Sources

- game-server `docs/specs/survival-mode.md`, section 22, and `crates/server-survival/data/story_strings.tsv` — requirements and approved prose.
- Local Retail `Blizzard_Contribution/Blizzard_Contribution.xml` and `.lua` — collector geometry and state colour application.
- Local Retail `Blizzard_PlayerChoice` XML and `Blizzard_StaticPopup_Game/GameDialog.xml` — legacy frame and confirmation sources.
- `godot/ui-survival/tests/story.rs`, `ui-model/src/survival_story.rs`, and `rust/src/account_game_modes_tests.rs` — client proof.

## See Also

- [[survival-hordes]] — shared radio portrait and timing.
- [[survival-bases]] — world structures and claims that a reset leaves behind.
