# Survival background talents on the client

A survivor's background is its class for talents (game-server `docs/specs/survival-mode.md` section 21 "Background talent trees"). The server sends the survivor's configuration of its background tree through the standard talent messages (`TraitConfigSnapshot`, `TraitLoadoutsSnapshot`, `TraitCommitResult`) with the tree ID (900001 Medic ... 900006 Militia) as `spec_id` and `tree_id`; the client shows that tree in the Retail talent frame from its own copy of the tree's DB2 rows and commits through `CommitTraitConfig`/`TraitLoadoutRequest` like a class tree. Standard characters see no change.

## What it must do

- [x] The client has the six survival trees as DB2 trait rows (`godot/core/src/talent_data/survival_talents/*.csv`, the game-server's `scripts/survival_talent_trees.py --engine` copy) and projects them through the Retail talent page and rule loaders: the left half "Survivor" on class points and the background's half on spec points, 25 nodes each with three choice nodes, every perk a definition without a spell named, described and drawn from `TraitDefinition` `OverrideName_lang`, `OverrideDescription_lang` and `OverrideIcon`.
- [x] A talent snapshot whose tree ID is in the survival range (900000+) puts the survivor's background tree in the PlayerSpellsFrame Talents tab in place of a class tree; the point headers read `Survivor` and the background with their unspent points.
- [x] The survivor has no Specialization tab (`PlayerSpellsFrameMixin:IsTabAvailable` with `CanPlayerUseTalentSpecUI` false, Blizzard_PlayerSpellsFrame.lua:189-201); asking for it opens the Talents tab (`SetToDefaultAvailableTab`).
- [x] A perk's tooltip shows its name, `Rank n/m` and its description with the value per rank (`TalentDisplayMixin`, `TalentUtil.GetTalentName`/`GetTalentDescription` with the definition's overrides).
- [x] A choice node opens its flyout of two perks and buys the chosen one; purchases, gates, Apply, Undo, Reset and loadouts are the class tree's.
- [x] The page background is a Retail spec background chosen per background (Medic `talents-background-priest-holy`, Mechanic `-hunter-marksmanship`, Hunter `-hunter-survival`, Builder `-warrior-protection`, Farmer `-druid-restoration`, Militia `-warrior-arms`; chosen here, survival has no art of its own) and the trees use the Warrior `ClassVisuals` pan offset (survivors' carrier class, whose grid the trees use).
- [x] The needs breakdown tooltip names the server's `Talents` contributor `Talents`.
- [ ] Live Forever proof with 3x crops of the tree, a choice node and a perk's effect (pending lead review: `data/diagnostics/survival-wp13-2026-11-15/`).

## How it works

- `game_engine_core::talent_data::survival` embeds the rows, loads them as `Tables` with every other talent table empty, and builds the `TalentPage` (with `background_atlas` and `layout_class`) and the rule tree.
- `game_engine_ui_model::talents::load_survival_talent_view` names, describes and draws the perks (`describe_talent_view` shares this with class trees: a definition without a spell uses its overrides); `TalentView::definition_tooltip` is the perk tooltip.
- `GameClient::load_spellbook_talents` (`godot/rust/src/spells/spellbook.rs`) loads the survival view when the snapshot's tree is a survival tree, and sets `SpellbookFrameState::spec_tab_hidden`.
- `talents_page.rs` draws the page with `background_atlas`/`layout_class` when set; `player_spells_pages.rs` leaves the Specialization tab out when hidden; `tooltip_sources.rs` `definition_talent_tooltip` serves perk buttons (`TalentNode<n>Entry<e>Spell0Button`).

## Implementation inventory

- `godot/core/src/talent_data.rs`, `godot/core/src/talent_data/survival.rs`, `godot/core/src/talent_data/survival_talents/` — rows, embedded tables, survival page and rules.
- `godot/ui-model/src/talents.rs` — survival view, definition names/descriptions, perk tooltip.
- `godot/ui-model/src/survival_needs_hud.rs` — `Talents` contributor name.
- `godot/ui-player-spells/src/ui/screens/spellbook_frame_component.rs`, `.../player_spells_pages.rs`, `.../talents_page.rs` — hidden Specialization tab, background and pan.
- `godot/rust/src/spells/spellbook.rs`, `godot/rust/src/tooltip_sources.rs` — loading and tooltips.

## Tests asserting this spec

- `godot/core/src/talent_data/survival.rs` tests — the six trees project two named halves with their perks and currencies.
- `godot/ui-player-spells/tests/survival_talents.rs` — the Medic tree in the Forever talent frame with its headers, nodes, icons and no Specialization tab; a perk tooltip with rank and value; a choice node's flyout and purchase.

## Known gaps (current cycle)

- [ ] Live proof with crops (lead review).

## Out of scope

- Survival art of its own for the trees — the user has not asked for it; Retail backgrounds stand in.
