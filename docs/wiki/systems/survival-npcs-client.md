# Survival traders and missions

The native Survival client reuses the Retail MerchantFrame, TradeFrame and quest UI. The [client spec](../../specs/survival-npcs-client.md) defines the interactions. The server owns stock, quote values, mission progress and rescue outcomes.

## Stock and quote

`SurvivalBarterState` feeds two views in `godot/ui-survival/src/barter.rs`: the paged `MerchantFrameState` and the two offers in `TradeSnapshot`. The stock button sends a Survival request, not a vendor purchase. The last server quote determines the green accept highlight. The stock and quote close together; the session also releases the backpack it opened. The stock view uses `MerchantItemTemplate` and the alternate-cost anchor; the value is not copper. Neither buyback nor repair is exposed.

The native TradeFrame enables the shared bag/cursor queue. Both player-slot drops and requested-item returns enter through `trade_cursor_click`; the latter sends `SurvivalBarterAction::Return`. Consuming the return only in `pop_action` dropped the native click even though the portable registry showed an action. Standard player trade keeps its money rows and inert partner slots. When a barter is open, the quote follows the MerchantFrame's saved placement without moving or projecting again at the same position.

## Missions and rescue

`SurvivalMissionLog` becomes a tracked `QuestLogSnapshot` with a shared mission sort ID and the server's mission cap. `L` opens WorldMapFrame's Retail `QuestMapFrame` dock with the `Missions` header. Ordinary quest log snapshots and deltas cannot replace the mission log in Survival. The existing QuestFrame owns the offer and turn-in. The client never completes a rescue on its own.

`SurvivalRescueAlert` names the survivor and the place in the info line and chat. It is separate from the world-event radio on TalkingHead. Killing the four walkers ends the siege but does not finish an accepted rescue mission: the bot and its living escort must reach the destination in the same map copy. The approved radio names the place only; a replacement line that names the bot is a draft.

## November 18, 2026 receipt

**VERIFIED (private UDP 5874):** Forever, 1920×1080. Two spring waters offered for one Linen Bandage, both values 6, request returned and re-added, server confirmation, and the inventory update. The dock showed both accepted missions under `Missions`; its details showed objectives, trust and rewards. The rescue alert named Homeless Stormwind Citizen near Lakeshire. After an admin-staged siege and four fixture hits, the bot was rescued while the accepted mission remained at 0/1. Nothing set the mission state directly. A server test checks escort proximity, arrival and turn-in. No live run walked the whole route or turned in the rescue.

**VERIFIED (live-7 visual baseline):** the TradeFrame names were hidden by the title chrome. The expanded quest header stretched its minus to a square, and the quest rows showed placeholder dashes. The shared TradeFrame and QuestMapFrame now fix those defects for all modes. The live-7 alert capture showed the named system alert, not the radio panel.

- Captures and logs: `data/diagnostics/survival-traders-missions-2026-11-18/live-7/`; 3× PNGs in `/syncthing/AgentShared/2026-11-18/survival-traders-missions/`.
- Engine runtime: `6d7327e17aaab4db2677aae23a41d2aab163add9`; server: `7fc8eae34a2beb099565ea1fd3937c752d3c926e`; shared protocol unchanged.

## Sources

- [Client spec](../../specs/survival-npcs-client.md) and game-server `docs/specs/survival-mode.md` §§10, 15, 19.
- `godot/ui-survival/src/{barter,npc_dialogs}.rs`, `godot/rust/src/{trade,merchant_window,survival_npcs,quests}.rs`.
- Installed Retail `Blizzard_UIPanels_Game/Mainline/{MerchantFrame,TradeFrame,QuestMapFrame}.xml` and `MerchantFrame.lua`.

## See Also

- [[merchant-frame]] — the ordinary vendor and stock window.
- [[trade-and-mail]] — native player trade.
- [[quest-ui]] — the native dialog, dock and tracker.
- [[survival-environment]] — talking head and other event notices.
