# White NPC portrait after a world template is cached

VERIFIED (2026-11-16): Transient stays `UnitAppearance::Creature { display_id: 32816, items: ... }` across recruitment. Its white QuestFrame portrait came from a client model-cache boundary, not player customization data.

## Cause

VERIFIED: the server regression records the same `ModelDisplay(32816)`, absent `CharacterVisual`, `Player` and equipment, `UnitFlags(33024)`, `UnitFlags2(2048)`, absent `UnitFlags3`, and `NpcFlags(1)` before and after recruitment.

VERIFIED: `WorldModels::template_parts` omits the prepared NPC appearance because a world instance gets its textured materials from the cached template. A detached portrait instead calls `build_visual`, which builds a new body. Giving that call template-only parts removes its composed skin texture.

The independent render fixture first renders display 32816, builds its world template, then reopens the same QuestFrame portrait. It has no account, server or missions. VERIFIED: the old path changes the textured face to white, with mean absolute RGBA difference `0.401582`; the fixed path produces difference `0.000000`.

## Fix

World units, mounts and the world-template preview API use `WorldModels::request_world`. Detached visuals use `request`, which loads complete parts, including prepared NPC appearance. The world-only shortcut is not used for a newly built detached body. The portrait camera and mask are unchanged.

## Sources

- [World visual requests](../../../godot/rust/src/world_models.rs) — world-template and complete-parts request paths.
- [Unit attachment](../../../godot/rust/src/world.rs) — detached build and the Transient replica-path unit test.
- [Direct render fixture](../../../godot/tests/survival_npc_portrait.gd) — same-appearance cold/warm pixel comparison.
- `game-server/crates/server-survival/src/npcs/tests.rs`: `recruiting_transient_preserves_its_replicated_portrait_appearance` — server fields across recruitment.
- `data/diagnostics/survival-wp12-2026-11-16/portrait-boundary-before/` and `portrait-boundary-after/` — rendered heads; logs in `/home/osso/.worktrees/logs/survival-wp12/portrait-boundary-{before,after}.log`.

## See Also

- [[portrait-black]] — missing assets can prevent attachment; this white-head case has an attached model.
- [[character-rendering]] — character and NPC appearance composition.
