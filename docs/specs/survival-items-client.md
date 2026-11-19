# Survival items on the client

A survivor (a character chosen from the survival mode's character list; game-server `docs/specs/survival-mode.md` section 6 "Carry weight") sees the survival stats of its items in their tooltips and watches its carried weight in the backpack. The server owns the numbers (`SurvivalItemInfo`, `SurvivalLoad`); the client only shows them. Standard characters see no change.

## What it must do

- [x] Play the server-confirmed Retail food/drink spell's cast and aura visuals on the survivor: seated consumables hold their prop and eating/drinking clip for the aura's lifetime. No client animation is predicted from a bag or HUD click. The plays are visual only; needs and inventory remain authoritative. See [consumption spell visuals](spell-visuals.md#consumption-visuals-2026-11-18).

- [x] While the player is a survivor, the client asks the server once for the survival stats of every item it carries (bags, equipment) and every item in an open loot window (`SurvivalItemInfoRequest` on `SurvivalChannel`, at most 256 IDs per request). An ID is never asked again, also when the server does not define it; a failed send leaves the IDs unasked.
- [x] A survivor's item tooltip shows `Weight: <kg>` (with `(<kg> each)` for a stack), worn clothing's `Warmth: +<°C> (wet +<°C>)` and `Water Resistance: <%>`, and a backpack's `Carry Capacity: +<kg>`, as white lines before the yellow flavor text. It shows no sell price: survivors have no vendors. Before the server's answer it shows the ordinary lines without the price.
- [x] The backpack shows the survivor's load like a watched currency in `BackpackTokenFrame` (Retail `BackpackTokenFrameTemplate`, Blizzard_TokenUI.xml:243-290; `ContainerFrameTokenWatcherMixin`, ContainerFrame.lua:2463-2497): the `common-currencybox` border 17 high at BOTTOMLEFT (8, 8) / BOTTOMRIGHT (-8, 8), the slots hanging from its TOPRIGHT (0, 4), and one 50×12 token at the tracker's RIGHT (-17, -1) with its 12×12 icon (`INV_Crate_01`, FDID 132761: a laden crate reads as carried weight at 12 px, where `INV_Stone_WeightStone_01` 135255 shrank to a grey square with a dark knob that read as a question mark) at RIGHT (4, 1) and the carried kilograms (`GameFontHighlightSmall`: Friz 10 with a (1, -1) black shadow in both skins, Forever's `SystemFont_Shadow_Small` being the same 10, right-justified) left of the icon. The count is white while Light, yellow (`NORMAL_FONT_COLOR`) Burdened, orange (`ORANGE_FONT_COLOR`) Overloaded and red (`RED_FONT_COLOR`) above the pickup limit.
- [x] A survivor has no currencies and trades by barter only (game-server survival spec sections 2 and 15), so its backpack has no money row. The hidden row takes no room, as Retail's hidden token tracker takes none (`GetTokenTrackerIfShown`, ContainerFrame.lua:2300-2303, 2478-2481): the window is the tracker's 17 taller and the money frame's 13 shorter than a standard backpack. Standard characters keep the money row.
- [x] Hovering the token shows `Carried Weight` at ANCHOR_RIGHT (`BackpackTokenMixin:OnEnter`): carried over capacity, the load state's name in its colour and what it does.
- [x] Entering the world drops the previous character's load; the entering survivor's `SurvivalLoad` follows. Standard characters show no token, no survival lines and keep their sell prices.

## How it works

- `game_engine_ui_model::survival_items::SurvivalItemsState` (`Account::survival_items`) keeps the received stats, the asked IDs and the load, and builds the tooltip lines, the `BackpackLoad` token and its tooltip.
- `Account::is_survivor` is `session.game_modes.current == GAME_MODE_SURVIVAL`: the character came from the survival list. `Account::request_survival_items` asks for the IDs not yet asked.
- `GameClient::update_bags` asks for carried and looted IDs each frame (only new IDs leave) and puts the token in `BagFrameState::load` and the survivor's `barter_only`; `bag_frame_component` draws the shown currency rows and sizes the backpack with `bag_dimensions(.., CurrencyRows)`.
- `tooltip_sources::item_tooltip` adds the survival lines to every item tooltip of a survivor; the `survival_load` provider answers the token.

## Implementation inventory

- `godot/ui-model/src/survival_items.rs` — state, tooltip lines, token and its tooltip.
- `godot/ui-model/src/ui/screens/bag_frame_component.rs` — `BackpackTokenFrame`, the barter-only backpack without its money row, and the backpack's height and grid insets for the shown currency rows.
- `godot/rust/src/account.rs` — `survival_items`, message routing, `is_survivor`, `request_survival_items`, load reset on enter world.
- `godot/rust/src/bags.rs` — requests and the backpack token.
- `godot/rust/src/tooltip_sources.rs` — item tooltip lines and the `survival_load` provider.
- `godot/network/src/lib.rs` — bridge subscriptions for `SurvivalItemInfo` and `SurvivalLoad`.

## Tests asserting this spec

- `godot/ui-model/src/survival_items_tests.rs` — asking once in chunks, tooltip lines and placement without sell price, token text/colour per load state and its tooltip.
- `godot/ui-model/tests/bag_window.rs` — `a_survivors_backpack_watches_its_load_in_the_token_tracker`: tracker, token, icon, count and border rects, window height, no money row and the slot shift, tooltip binding, both skins; no token for standard characters. `the_load_token_count_uses_game_font_highlight_small_under_both_skins`: Friz 10 with its shadow in both skins.
- `godot/rust/src/account_game_modes_tests.rs` — survival item messages reach the state; standard players ask nothing; an unsent request stays unasked.

## Current proof

- 2026-11-15, engine `1473a0f81` (with `feature/game-mode-select` merged) and shared-protocol `cb497c5`, against a private game-server `3199a5d420` on loopback UDP 5843 with a fresh redb and a read-only copy of `world.db`. The disposable account `fb_survivalwp3` switched character select to Survival in the drawer, created the Hunter survivor `Wpthree` through the background step (server: kit granted, character 30 in world 1), and entered Goldshire in the survival copy. A Soft Wool Vest and Resilient Poncho were equipped through the admin socket before entry. In the Forever skin the backpack showed the token row `4.3 kg` (Light, white) under the money row, its tooltip `Carried Weight 4.3 kg / 23 kg, Light, No penalty.`, and the survival lines on the waterskin, arrows (`0.4 kg (0.02 kg each)`), dagger, vest (`+3 °C (wet +1.5 °C)`, 30%), poncho (90%) and bow tooltips. `--run-js-ui-script` clicks and `game-engine-cli hover`/`screenshot` drove it. Crops (3x, nearest neighbour) are in `/syncthing/AgentShared/2026-11-15/survival-wp3/`; UI trees, driver and logs in game-engine `data/diagnostics/survival-wp3-2026-11-15/`.
- The first capture showed two defects, both fixed before the final pass: the survival lines sat above `Item Level` (fixed in `1473a0f81`, unit test reproduces it), and the token border was missing because `common-currencybox` (FDID 4701880) had never been extracted (now in `data/textures`, from local CASC).

## Known gaps (current cycle)

- [ ] The survival HUD crate (`godot/ui-survival`, WP2) does not exist yet; this state lives in ui-model and moves there with the needs HUD if the lead wants it.
- [ ] The protocol revision is shared-protocol `survival/wp3`; building needs `SIBLING_SHARED_PROTOCOL` pointing at it until it lands.

## Out of scope

- The needs HUD, waterskin sips and stamina bar — WP2.
- Vehicle and horse cargo — WP12.
