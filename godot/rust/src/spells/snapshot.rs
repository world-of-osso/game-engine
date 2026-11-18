//! Spell automation snapshot projection.

use crate::GameClient;
use game_engine_ui_model::main_action_bar_component::MAIN_BAR_BUTTONS;
use godot::prelude::*;
use shared::components::{Health, UnitLevel, UnitPowers};
use shared::protocol::{ActionRef, CombatLogKind};

fn packed_ids(values: &[u32]) -> PackedInt64Array {
    values.iter().map(|&id| i64::from(id)).collect()
}

fn packed_strings(values: &[String]) -> PackedStringArray {
    values
        .iter()
        .map(|value| GString::from(value.as_str()))
        .collect()
}

impl GameClient {
    /// Spell state for automation.
    pub(crate) fn spells_snapshot(&self) -> VarDictionary {
        let mut state = VarDictionary::new();
        let bar = self.write_action_snapshot(&mut state);
        self.write_cooldown_snapshot(&mut state, &bar);
        self.write_cast_snapshot(&mut state);
        self.write_spell_ui_snapshot(&mut state);
        self.write_spell_unit_snapshot(&mut state);
        state.set("spellbook", &self.spellbook_snapshot());
        state
    }

    fn write_action_snapshot(&self, state: &mut VarDictionary) -> Vec<u32> {
        let spells = &self.account.spells;
        state.set("catalog_ready", self.spells.catalog().is_some());
        state.set("known", &packed_ids(spells.known()));
        state.set("spec", i64::from(spells.spec().unwrap_or(0)));
        let bar: Vec<u32> = (0..MAIN_BAR_BUTTONS)
            .map(|index| match self.action_slot(self.main_bar_slot(index)) {
                Some(ActionRef::Spell(id)) => id,
                _ => 0,
            })
            .collect();
        state.set("bar", &packed_ids(&bar));
        let vigor = self
            .vigor_bar_state()
            .shown
            .map_or([0, 0], |frames| [frames.total, frames.full]);
        state.set("vigor", &packed_ids(&vigor.map(u32::from)));
        bar
    }

    fn write_cooldown_snapshot(&self, state: &mut VarDictionary, bar: &[u32]) {
        let spells = &self.account.spells;
        let cooldowns: Vec<u32> = bar
            .iter()
            .map(|&id| {
                let timer = (id != 0)
                    .then(|| spells.button_cooldown(id, self.spell_triggers_gcd(id)))
                    .flatten();
                timer.map_or(0, |timer| (timer.remaining * 1000.0) as u32)
            })
            .collect();
        state.set("cooldown_ms", &packed_ids(&cooldowns));
        state.set(
            "gcd_ms",
            spells
                .gcd()
                .map_or(0, |timer| (timer.remaining * 1000.0) as i64),
        );
    }

    fn write_cast_snapshot(&self, state: &mut VarDictionary) {
        state.set("sent", &packed_ids(&self.spells.sent));
        state.set("errors", &packed_strings(&self.spells.errors));
        self.write_cast_failure_snapshot(state);
        state.set(
            "casting",
            self.world
                .local_player_id()
                .and_then(|player| self.cast_bars.get(player))
                .filter(|bar| bar.casting || bar.channeling)
                .map_or(0, |bar| i64::from(bar.spell_id)),
        );
        let damage: Vec<u32> = self
            .account
            .combat_log
            .iter()
            .filter(|event| {
                event.kind == CombatLogKind::Damage && event.source == self.world.local_player_id()
            })
            .map(|event| event.amount.max(0) as u32)
            .collect();
        state.set("damage_dealt", &packed_ids(&damage));
        let successes: Vec<_> = self
            .account
            .combat_log
            .iter()
            .filter(|event| {
                event.kind == CombatLogKind::CastSuccess
                    && event.source == self.world.local_player_id()
            })
            .filter_map(|event| event.spell_id)
            .collect();
        state.set("cast_success", &packed_ids(&successes));
        state.set("combat_log_seq", self.account.combat_log_seq as i64);
        state.set("combat_log_count", self.account.combat_log.len() as i64);
        let mut events = Array::<VarDictionary>::new();
        for event in self
            .account
            .combat_log
            .iter()
            .filter(|event| event.kind == CombatLogKind::CastSuccess)
        {
            let mut row = VarDictionary::new();
            row.set("source", event.source.map_or(0, |id| id as i64));
            row.set("spell_id", event.spell_id.unwrap_or(0));
            row.set("at_ms", event.timestamp_unix_ms as i64);
            events.push(&row);
        }
        state.set("cast_success_events", &events);
    }

    fn write_cast_failure_snapshot(&self, state: &mut VarDictionary) {
        state.set("cast_failure_seq", self.account.cast_failure_seq as i64);
        let first_sequence =
            self.account.cast_failure_seq - self.account.cast_failures.len() as u64;
        let mut failures = Array::<VarDictionary>::new();
        for (index, failure) in self.account.cast_failures.iter().enumerate() {
            let mut row = VarDictionary::new();
            row.set("sequence", (first_sequence + index as u64 + 1) as i64);
            row.set("spell_id", failure.spell_id);
            row.set("reason", format!("{:?}", failure.reason));
            let detail = failure
                .detail
                .as_deref()
                .map_or(Variant::nil(), |text| text.to_variant());
            row.set("detail", &detail);
            failures.push(&row);
        }
        state.set("cast_failure_events", &failures);
    }

    fn write_spell_ui_snapshot(&self, state: &mut VarDictionary) {
        state.set("spellbook_open", self.spellbook_open());
        state.set("tooltip", &packed_strings(&self.tooltip_text_lines()));
        state.set("combat_text", self.spells.floating.len() as i64);
    }

    fn write_spell_unit_snapshot(&self, state: &mut VarDictionary) {
        let player = self
            .world
            .local_player_id()
            .and_then(|id| self.replica.unit(id));
        let power = player
            .and_then(|unit| unit.get::<UnitPowers>()?.entries.first().cloned())
            .map_or(-1, |entry| i64::from(entry.current));
        state.set("power", power);
        state.set(
            "level",
            player
                .and_then(|unit| unit.get::<UnitLevel>())
                .map_or(0, |level| i64::from(level.0)),
        );
        let target_health = self
            .targeting_target()
            .and_then(|id| self.replica.unit(id)?.get::<Health>())
            .map_or(-1.0, |health| f64::from(health.current));
        state.set("target_health", target_health);
    }

    fn spellbook_snapshot(&self) -> VarArray {
        let book: Vec<VarDictionary> = self
            .spells
            .book
            .categories
            .iter()
            .flat_map(|category| &category.groups)
            .flat_map(|group| &group.items)
            .map(|item| {
                let mut entry = VarDictionary::new();
                match item.id {
                    game_engine_ui_model::player_spells_data::SpellbookItemId::Spell(id) => {
                        entry.set("id", i64::from(id));
                    }
                    game_engine_ui_model::player_spells_data::SpellbookItemId::Survival(
                        ability,
                    ) => {
                        entry.set("ability", format!("{ability:?}"));
                    }
                }
                entry.set("name", item.name.as_str());
                entry.set("available_at", i64::from(item.available_at.unwrap_or(0)));
                entry
            })
            .collect();
        let mut book_array = VarArray::new();
        for entry in book {
            book_array.push(&entry.to_variant());
        }
        book_array
    }
}
