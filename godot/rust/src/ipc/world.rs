//! World and combat requests in the original response text: `map target` and `map
//! waypoint add|clear` (src/ipc/plugin.rs, src/ipc/format.rs `format_map_target`),
//! `quest interact` and `loot take-all` (src/ipc/plugin.rs `handle_quest_interact`,
//! `handle_loot_take_all`),
//! `group roster|status|invite|uninvite`, `emote`, `spell cast|stop`
//! (src/ipc/plugin/combat.rs, src/ipc/format.rs). The native client has no client-side
//! entity IDs: `map target` reports the target's server entity.
use game_engine_core::spell_catalog::SpellCatalogData;
use game_engine_network::ipc_wire::{Request, Response};
use game_engine_session::SessionScreen;
use game_engine_ui_model::{
    group_state::GroupCommand,
    ipc_format::{format_group_roster, format_group_status, resolve_spell_identifier},
    loot_data::{NpcRightClick, loot_chat_text, npc_right_click},
};
use shared::{
    components::{Health, Npc, Player, Position},
    protocol::{EmoteIntent, GAMEOBJECT_TYPE_MAILBOX, GameObjectInfo},
};

pub(crate) fn send_death_ipc(
    account: &crate::account::Account,
    request: Request,
) -> Result<String, String> {
    use game_engine_ui_model::death_flow::DeathRequest;
    let request = match request {
        Request::DeathReleaseSpirit => DeathRequest::Release,
        Request::DeathResurrectAtCorpse => DeathRequest::Corpse,
        Request::DeathStuckEscape => DeathRequest::Stuck,
        _ => return Err("unsupported death request".into()),
    };
    account
        .send_death(request)
        .map_err(|error| error.to_string())?;
    Ok("death request submitted".into())
}

impl crate::GameClient {
    /// A world request's response, or the request when the client does not serve it.
    pub(crate) fn world_request(&mut self, request: Request) -> Result<Response, Request> {
        let answer = match request {
            Request::DeathStatus => format_death_snapshot(self.death_flow.snapshot.as_ref()),
            request @ (Request::DeathReleaseSpirit
            | Request::DeathResurrectAtCorpse
            | Request::DeathStuckEscape) => send_death_ipc(&self.account, request),
            Request::CurrenciesStatus => {
                serde_json::to_string(&self.account.currencies).map_err(|error| error.to_string())
            }
            Request::PvpStatus => self
                .account
                .send_pvp(game_engine_ui_pvp::battleground::PvpAction::Query)
                .map_err(|e| e.to_string())
                .and_then(|()| {
                    serde_json::to_string(&self.battleground.view.snapshot)
                        .map_err(|e| e.to_string())
                }),
            Request::PvpOpen => self
                .toggle_pvp()
                .map(|()| "PvP window toggled".into())
                .map_err(|e| e.to_string()),
            Request::PvpQueueBattleground { battleground_id } => self.pvp_ipc(
                game_engine_ui_pvp::battleground::PvpAction::Queue(battleground_id),
            ),
            Request::PvpDequeue => {
                self.pvp_ipc(game_engine_ui_pvp::battleground::PvpAction::Dequeue)
            }
            Request::PvpRespond { match_id, accepted } => {
                self.pvp_ipc(game_engine_ui_pvp::battleground::PvpAction::Respond {
                    match_id,
                    accepted,
                })
            }
            Request::PvpLeave { match_id } => {
                self.pvp_ipc(game_engine_ui_pvp::battleground::PvpAction::Leave(match_id))
            }
            Request::CollectionPets { missing } => Ok(self.pet_journal_text(missing)),
            Request::CollectionSummonPet { pet_id } => self
                .account
                .send_pet_request(game_engine_ui_collections::pet_journal::PetRequest::Summon(
                    pet_id,
                ))
                .map(|()| format!("companion summon submitted: {pet_id}"))
                .map_err(|error| error.to_string()),
            Request::CollectionDismissPet => self
                .account
                .send_pet_request(game_engine_ui_collections::pet_journal::PetRequest::Dismiss)
                .map(|()| "companion dismiss submitted".into())
                .map_err(|error| error.to_string()),
            Request::MapTarget => self.map_target(),
            Request::MapWaypointAdd { x, y } => {
                self.map_waypoint = Some((x, y));
                self.map_position()
            }
            Request::MapWaypointClear => {
                self.map_waypoint = None;
                self.map_position()
            }
            Request::GroupRoster => Ok(format_group_roster(&self.account.group)),
            Request::GroupStatus => Ok(format_group_status(&self.account.group)),
            Request::FriendsStatus => self
                .account
                .query_friends()
                .map_err(|error| error.to_string())
                .and_then(|()| {
                    serde_json::to_string(&self.account.friends).map_err(|error| error.to_string())
                }),
            Request::WhoStatus => {
                serde_json::to_string(&self.account.who).map_err(|error| error.to_string())
            }
            Request::WhoQuery { query } => self
                .account
                .query_who(query.clone())
                .map(|()| format!("Who query submitted: {query}"))
                .map_err(|error| error.to_string()),
            Request::FriendAdd { name } => self
                .account
                .add_friend(name.clone())
                .map(|()| format!("Friend add submitted: {name}"))
                .map_err(|error| error.to_string()),
            Request::FriendRemove { name } => self
                .account
                .remove_friend(name.clone())
                .map(|()| format!("Friend removal submitted: {name}"))
                .map_err(|error| error.to_string()),
            Request::GroupSubgroup { name, subgroup } => self.group_ipc(
                "group subgroup",
                GroupCommand::SetSubgroup {
                    name: name.clone(),
                    subgroup,
                },
                format!("group subgroup submitted for {name}: {subgroup}"),
            ),
            Request::GroupInvite { name } => self.group_ipc(
                "group invite",
                GroupCommand::Invite(name.clone()),
                format!("group invite submitted for {name}"),
            ),
            Request::GroupUninvite { name } => self.group_ipc(
                "group uninvite",
                GroupCommand::Uninvite(name.clone()),
                format!("group uninvite submitted for {name}"),
            ),
            Request::Emote { emote } => self.emote_ipc(emote),
            Request::SpellCast { spell, target } => self.spell_cast_ipc(&spell, target.as_deref()),
            Request::SpellStop => self.spell_stop_ipc(),
            Request::QuestInteract { npc } => self.quest_interact(&npc),
            Request::QuestInteractGameObject { entry } => self.quest_interact_gameobject(entry),
            Request::LootTakeAll => self.loot_take_all(),
            request => return self.item_request(request),
        };
        Ok(match answer {
            Ok(text) => Response::Text(text),
            Err(error) => Response::Error(error),
        })
    }

    fn pvp_ipc(
        &self,
        action: game_engine_ui_pvp::battleground::PvpAction,
    ) -> Result<String, String> {
        self.account
            .send_pvp(action)
            .map(|()| "PvP request submitted".into())
            .map_err(|e| e.to_string())
    }

    fn pet_journal_text(&self, missing: bool) -> String {
        let view = &self.pet_journal.view;
        let mut lines: Vec<_> = view
            .journal
            .pets
            .iter()
            .map(|pet| {
                let name = view
                    .catalog
                    .get(&pet.species_id)
                    .map_or("", |species| species.name.as_str());
                format!(
                    "guid={} species={} name={} level={} breed={} quality={:?} active={}",
                    pet.id,
                    pet.species_id,
                    name,
                    pet.level,
                    pet.breed_id,
                    pet.quality,
                    view.summoned == Some(pet.id)
                )
            })
            .collect();
        if missing {
            lines.extend(
                view.catalog
                    .values()
                    .filter(|species| view.journal.count_species(species.pet_id) == 0)
                    .map(|species| {
                        format!(
                            "species={} name={} collected=false",
                            species.pet_id, species.name
                        )
                    }),
            );
        }
        lines.join("\n")
    }

    fn connected(&self) -> bool {
        self.account
            .link
            .as_ref()
            .is_some_and(|link| link.connected)
    }

    /// The original `format_map_target` (src/ipc/format.rs:465, over Bevy queries): the
    /// target's name, server entity, position and ground distance from the local player.
    fn map_target(&self) -> Result<String, String> {
        let Some(target) = self.targeting_target() else {
            return Ok("map_target: none\ndistance: -".into());
        };
        let player = self
            .world
            .local_player_transform()
            .ok_or("map target requires a local player")?
            .origin;
        let (Some(node), Some(name)) = (self.world.unit_node(target), self.world.unit_name(target))
        else {
            return Ok("map_target: missing\ndistance: -".into());
        };
        let position = node.get_global_position();
        let distance = ((position.x - player.x).powi(2) + (position.z - player.z).powi(2)).sqrt();
        Ok(format!(
            "map_target: {name}\nentity: {target}\nposition: {:.2},{:.2}\ndistance: {distance:.2}",
            position.x, position.z
        ))
    }

    /// The original `handle_quest_interact` (src/ipc/plugin.rs:761, over Bevy queries):
    /// a right-click on the nearest NPC named `name` (auto-loot off; the server checks
    /// range), else a use of the nearest game object of that name, else targeting the
    /// player of that name.
    fn quest_interact(&mut self, name: &str) -> Result<String, String> {
        let player = self
            .world
            .local_player_transform()
            .ok_or("quest interact requires a local player")?
            .origin;
        let distance = |position: godot::prelude::Vector3| {
            (position.x - player.x).powi(2) + (position.z - player.z).powi(2)
        };
        let npc = self
            .replica
            .units()
            .filter_map(|unit| {
                let npc = unit.get::<Npc>()?;
                let node = self.world.unit_node(unit.server_id)?;
                npc.name.eq_ignore_ascii_case(name).then(|| {
                    let dead = unit
                        .get::<Health>()
                        .is_some_and(|health| health.current <= 0.0);
                    (
                        unit.server_id,
                        npc.name.clone(),
                        dead,
                        distance(node.get_global_position()),
                    )
                })
            })
            .min_by(|a, b| a.3.total_cmp(&b.3));
        if let Some((id, npc, dead, _)) = npc {
            if self
                .replica
                .unit(id)
                .is_some_and(|unit| unit.has::<shared::protocol::GatherableResource>())
            {
                self.interact_unit(id).map_err(|error| error.to_string())?;
                return Ok(format!("gather {npc}"));
            }
            self.set_target(Some(id));
            let lootable = self.loot.lootable.contains(&id);
            return match npc_right_click(dead, lootable, false) {
                NpcRightClick::Loot { auto } => self
                    .account
                    .send_loot_unit(id, auto)
                    .map(|()| format!("loot {npc}")),
                NpcRightClick::Target => Ok(format!("target {npc}")),
                NpcRightClick::Interact => self
                    .account
                    .send_interact(id)
                    .map(|()| format!("interact {npc}")),
            }
            .map_err(|error| error.to_string());
        }
        let object = self
            .replica
            .units()
            .filter_map(|unit| {
                let info = unit.get::<GameObjectInfo>()?;
                let position = self.game_objects.position(unit.server_id)?;
                info.name
                    .eq_ignore_ascii_case(name)
                    .then(|| (unit.server_id, info.clone(), distance(position)))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        if let Some((id, info, _)) = object {
            self.account
                .send_use_game_object(id)
                .map_err(|error| error.to_string())?;
            if info.go_type == GAMEOBJECT_TYPE_MAILBOX {
                self.mailbox.session.expect_open(id);
            }
            return Ok(format!("use {}", info.name));
        }
        let player = self.replica.units().find_map(|unit| {
            let player = unit.get::<Player>()?;
            player
                .name
                .eq_ignore_ascii_case(name)
                .then(|| (unit.server_id, player.name.clone()))
        });
        let (id, player) =
            player.ok_or_else(|| format!("no NPC, game object or player named {name}"))?;
        self.set_target(Some(id));
        Ok(format!("target {player}"))
    }

    /// Use the nearest replicated game object of an explicit template entry.
    fn quest_interact_gameobject(&mut self, entry: u32) -> Result<String, String> {
        let player = self
            .world
            .local_player_transform()
            .ok_or("quest interact requires a local player")?
            .origin;
        let object = self
            .replica
            .units()
            .filter_map(|unit| {
                let info = unit.get::<GameObjectInfo>()?;
                if info.entry != entry {
                    return None;
                }
                // Felling trees have no GameObjects node; their Unit carries the position.
                let position = match self.game_objects.position(unit.server_id) {
                    Some(position) => position,
                    None if self.survival_wood.is_tree(unit.server_id) => {
                        let position = unit.get::<Position>()?;
                        godot::prelude::Vector3::new(position.x, position.y, position.z)
                    }
                    None => return None,
                };
                let distance = (position.x - player.x).powi(2) + (position.z - player.z).powi(2);
                Some((unit.server_id, info.clone(), distance))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let (id, info, _) = object.ok_or_else(|| format!("no game object with entry {entry}"))?;
        // A survival workbench or campfire opens the crafting window, as a right-click does.
        if self.use_survival_station(id) {
            return Ok(format!("use {} (entry {entry})", info.name));
        }
        self.account
            .send_use_game_object(id)
            .map_err(|error| error.to_string())?;
        if info.go_type == GAMEOBJECT_TYPE_MAILBOX {
            self.mailbox.session.expect_open(id);
        }
        Ok(format!("use {} (entry {entry})", info.name))
    }

    /// The original `handle_loot_take_all` (src/ipc/plugin.rs:742): takes every slot of
    /// the open loot window; the answer lists what was on them.
    fn loot_take_all(&self) -> Result<String, String> {
        let corpse = self.loot.state.corpse.ok_or("no loot window open")?;
        for slot in &self.loot.state.slots {
            self.account
                .send_loot_slot(corpse, slot.slot)
                .map_err(|error| error.to_string())?;
        }
        Ok(self
            .loot
            .state
            .slots
            .iter()
            .map(|slot| loot_chat_text(&slot.content))
            .collect::<Vec<_>>()
            .join("\n"))
    }

    fn group_ipc(&self, what: &str, command: GroupCommand, sent: String) -> Result<String, String> {
        if !self.connected() {
            return Err(format!("{what} is unavailable: not connected"));
        }
        self.account
            .send_group(command)
            .map(|()| sent)
            .map_err(|_| format!("{what} sender unavailable"))
    }

    fn emote_ipc(&self, emote: shared::protocol::EmoteKind) -> Result<String, String> {
        if !self.connected() {
            return Err("emote is unavailable: not connected".into());
        }
        self.account
            .send_emote(EmoteIntent {
                emote,
                target_entity: self.targeting_target(),
            })
            .map(|()| format!("emote submitted {emote:?}"))
            .map_err(|_| "emote sender unavailable".into())
    }

    fn spell_cast_ipc(&mut self, spell: &str, target: Option<&str>) -> Result<String, String> {
        if !self.connected() {
            return Err("spell cast is unavailable: not connected".into());
        }
        if self.account.session.screen != SessionScreen::InWorld
            || !self.account.session.gameplay_input_allowed()
        {
            return Err("spell cast is unavailable: gameplay input is not allowed".into());
        }
        let target_entity = resolve_spell_target(target, self.targeting_target())?;
        let (spell_id, spell) = resolve_spell_identifier(spell)?;
        let target_text = target_entity.map_or_else(|| "-".into(), |id| id.to_string());
        let native_id = resolve_native_spell_id(
            spell_id,
            &spell,
            self.account.spells.known(),
            self.spells.catalog(),
        )?;
        self.cast_spell_on_target(native_id, target_entity)
            .map_err(|error| error.to_string())?;
        Ok(format!(
            "spell cast submitted spell={spell} target={target_text}"
        ))
    }

    fn spell_stop_ipc(&self) -> Result<String, String> {
        if !self.connected() {
            return Err("spell stop is unavailable: not connected".into());
        }
        self.account
            .send_stop_cast()
            .map(|()| "spell stop submitted".into())
            .map_err(|_| "spell stop is unavailable: not connected".into())
    }
}

fn resolve_native_spell_id(
    explicit_id: Option<u32>,
    token: &str,
    known: &[u32],
    catalog: Option<&SpellCatalogData>,
) -> Result<u32, String> {
    if let Some(id) = explicit_id {
        return Ok(id);
    }
    let catalog = catalog.ok_or("Native spell catalog is unavailable for a named cast")?;
    let mut matches = known
        .iter()
        .filter_map(|id| catalog.get(*id))
        .filter(|spell| spell.name.eq_ignore_ascii_case(token))
        .map(|spell| spell.id);
    let id = matches
        .next()
        .ok_or_else(|| format!("No natively known spell named {token:?}"))?;
    if matches.next().is_some() {
        return Err(format!(
            "Ambiguous native spell name {token:?}; use an explicit SpellID"
        ));
    }
    Ok(id)
}

#[cfg(test)]
mod native_cast_tests {
    use super::resolve_native_spell_id;
    use game_engine_core::spell_catalog::{CatalogSpell, SpellCatalogData};

    #[test]
    fn native_cast_ipc_resolves_explicit_ids_and_unambiguous_known_names() {
        let catalog = SpellCatalogData::from_parts(
            vec![
                CatalogSpell {
                    id: 1464,
                    name: "Slam".into(),
                    ..Default::default()
                },
                CatalogSpell {
                    id: 133,
                    name: "Fireball".into(),
                    ..Default::default()
                },
            ],
            Default::default(),
        );
        assert_eq!(
            resolve_native_spell_id(Some(1464), "1464", &[], None),
            Ok(1464)
        );
        assert_eq!(
            resolve_native_spell_id(None, "sLaM", &[1464], Some(&catalog)),
            Ok(1464)
        );
        assert!(resolve_native_spell_id(None, "Fireball", &[1464], Some(&catalog)).is_err());
        assert!(resolve_native_spell_id(None, "Slam", &[1464], None).is_err());
    }

    #[test]
    fn native_cast_ipc_refuses_ambiguous_known_names() {
        let catalog = SpellCatalogData::from_parts(
            vec![
                CatalogSpell {
                    id: 133,
                    name: "Shared fixture name".into(),
                    ..Default::default()
                },
                CatalogSpell {
                    id: 1464,
                    name: "Shared fixture name".into(),
                    ..Default::default()
                },
            ],
            Default::default(),
        );
        assert!(
            matches!(resolve_native_spell_id(None, "Shared fixture name", &[133, 1464], Some(&catalog)),
                         Err(error) if error.contains("Ambiguous"))
        );
    }
}

fn format_death_snapshot(
    snapshot: Option<&shared::protocol::DeathSnapshot>,
) -> Result<String, String> {
    let snapshot = snapshot.ok_or("No authoritative death snapshot received")?;
    serde_json::to_string_pretty(snapshot)
        .map_err(|error| format!("Serialize authoritative death snapshot: {error}"))
}

#[cfg(test)]
mod death_status_tests {
    use super::format_death_snapshot;
    use shared::protocol::{DeathPositionSnapshot, DeathSnapshot, DeathStateSnapshot};

    #[test]
    fn deathstate_ipc_status_preserves_authoritative_phase_and_positions() {
        let snapshot = DeathSnapshot {
            state: DeathStateSnapshot::Ghost,
            corpse: Some(DeathPositionSnapshot {
                map_id: 0,
                x: -9464.0,
                y: 56.0,
                z: -62.0,
            }),
            graveyard: None,
            can_resurrect_at_corpse: false,
            spirit_healer_available: true,
        };
        let json: serde_json::Value =
            serde_json::from_str(&format_death_snapshot(Some(&snapshot)).unwrap()).unwrap();
        assert_eq!(json["state"], "Ghost");
        assert_eq!(json["corpse"]["x"], -9464.0);
        assert_eq!(json["corpse"]["y"], 56.0);
        assert_eq!(json["corpse"]["z"], -62.0);
        assert_eq!(json["corpse"]["map_id"], 0);
        assert_eq!(json["graveyard"], serde_json::Value::Null);
        assert_eq!(json["can_resurrect_at_corpse"], false);
        assert_eq!(json["spirit_healer_available"], true);
        assert!(format_death_snapshot(None).is_err());
    }
}

/// The original `resolve_spell_target` (src/ipc/format.rs:622), which reads the
/// Bevy `CurrentTarget` entity: the current target (default or `current`), `none`, or a
/// server entity.
fn resolve_spell_target(
    selector: Option<&str>,
    current: Option<u64>,
) -> Result<Option<u64>, String> {
    match selector {
        None => current
            .map(Some)
            .ok_or_else(|| "no current target selected".into()),
        Some(selector) if selector.eq_ignore_ascii_case("current") => current
            .map(Some)
            .ok_or_else(|| "no current target selected".into()),
        Some(selector) if selector.eq_ignore_ascii_case("none") => Ok(None),
        Some(selector) => selector
            .parse::<u64>()
            .map(Some)
            .map_err(|_| format!("invalid target selector '{selector}'")),
    }
}
