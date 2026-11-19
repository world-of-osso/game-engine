# Survival dual-weapon presentation

Survival adds a physical Ranged equipment slot alongside Main Hand. The server chooses what the survivor attacks with. The client never estimates the attack from target distance.

## Content

- The Forever Character frame renders slot 18 with the existing item-button, cursor and tooltip code. Its third button follows Classic's right-of-Off-Hand anchor, at one Forever weapon-slot step. The paper doll still shows equipped items, not the current grip.
- Replicated `UnitPose.sheath_state` drives item attachment and the ready pose. A `CombatEvent.ranged_weapon` from the swing pipeline declares the actual firing grip and release sound even for a miss. During a Survival attack, the chosen hand placement follows the action clip, so an older pose packet cannot put the other weapon in that hand. Item meshes are reattached, not rebuilt.
- `world_combat.rs` selects the M2 AttackBow or AttackRifle clip (crossbows use the rifle grip); the existing action player crossfades it. Gun, bow and crossbow release use the M2 `$BWR` event and native `SoundKitEntry` kits 39329, 15926 and 40010 respectively. The melee attack retains its existing `$CSS` and `$CAH` cues.

## Sources

- [Vanilla PaperDollFrame in Gethe's Blizzard UI mirror](https://github.com/Gethe/wow-ui-source/blob/classic_era/Interface/AddOns/Blizzard_CharacterFrame/Vanilla/PaperDollFrame.xml#L621-L634) — `CharacterRangedSlot` after `CharacterSecondaryHandSlot`.
- [Blizzard 5.0.4 survival guide](https://worldofwarcraft.blizzard.com/en-us/news/7045643/504-and-mists-of-pandaria-survival-guide) — Standard retains the removal of the Ranged slot.
- Local `AnimationData.csv`, `Item.csv`, `SoundKitEntry.csv`, HumanMale HD M2 action events and `community-listfile.csv` — clips, attachments and weapon release assets.

## See Also

- [Survival combat on the client](../../specs/survival-combat-client.md)
- [[npc-appearance]] — virtual weapon attachments
