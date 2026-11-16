//! UI projection and staged allocations over the local Retail DB2 graph.
#[path = "talent_search.rs"]
pub mod search;
#[path = "talent_editor.rs"]
mod talent_editor;
use game_engine_core::spell_catalog::{SPELL_DB2_BUILD, SpellCatalogData};
use game_engine_core::talent_data::{TalentNode, TalentPage, load_talent_page_and_rules, survival};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
const HIDE_MAX_RANK: u32 = 64;
const TALENT_ERROR_COLOR: [f32; 4] = [1.0, 0.1, 0.1, 1.0];
pub use talent_editor::{LoadoutDialog, TalentEditor};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TalentView {
    pub graph: TalentPage,
    pub editor: TalentEditor,
    pub level: u8,
    pub war_mode: Option<shared::protocol::WarModeSnapshot>,
    pub pvp_pending: bool,
    pub pvp: Option<shared::protocol::PvpTalentsSnapshot>,
    pub pvp_slot: Option<u8>,
    pub pvp_error: Option<String>,
    pub names: BTreeMap<u32, String>,
    pub descriptions: BTreeMap<u32, String>,
    pub replaced_names: BTreeMap<u32, String>,
    pub on_action_bar: BTreeSet<u32>,
    pub rules: Option<game_engine_core::talent_data::rule_data::TraitTree>,
    /// Entry ID -> actual definition override or spell icon FDID.
    pub icons: BTreeMap<u32, u32>,
    /// These retain graph/spell metadata, but never reach the placeholder-art loader.
    pub missing_icons: BTreeSet<u32>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalentVisualState {
    Locked,
    Gated,
    Selectable,
    Maxed,
    Purchased,
}
#[derive(Clone, Debug)]
pub struct TalentGate {
    pub condition_id: u32,
    pub node_id: u32,
    pub required: u32,
    pub remaining: u32,
}
impl TalentView {
    pub fn visual_state(&self, node: &TalentNode) -> TalentVisualState {
        let maxed = |entry: &game_engine_core::talent_data::TalentEntry| {
            self.entry_rank(node, entry.id) >= entry.max_ranks
        };
        let filled = if matches!(node.node_type, 2 | 3) {
            node.entries.iter().any(maxed)
        } else {
            node.entries.iter().all(maxed)
        };
        if filled {
            return TalentVisualState::Maxed;
        }
        if node.entries.iter().any(|entry| {
            self.editor
                .can_purchase(self, self.level, node.id, entry.id)
        }) {
            return TalentVisualState::Selectable;
        }
        if self.node_rank(node) > 0 {
            return TalentVisualState::Purchased;
        }
        if !self.gates_for_nodes(std::slice::from_ref(node)).is_empty() {
            return TalentVisualState::Gated;
        }
        TalentVisualState::Locked
    }
    pub fn gates_for_nodes(&self, nodes: &[TalentNode]) -> Vec<TalentGate> {
        use game_engine_core::talent_data::{rule_data::COND_FLAG_GATE, rules::gate_progress};
        let Some(tree) = &self.rules else {
            return Vec::new();
        };
        let entries = self.editor.rule_entries(self);
        let mut gates = BTreeMap::new();
        for node in nodes {
            let Some(rule) = tree.node(node.id) else {
                continue;
            };
            let conditions = rule
                .conds
                .iter()
                .chain(
                    rule.groups
                        .iter()
                        .filter_map(|&id| tree.group(id))
                        .flat_map(|group| &group.conds),
                )
                .chain(rule.entries.iter().flat_map(|entry| &entry.conds));
            for cond in conditions.filter(|cond| cond.flags & COND_FLAG_GATE != 0) {
                let remaining = cond
                    .spent_amount_required
                    .saturating_sub(gate_progress(tree, &entries, cond));
                if remaining == 0 {
                    continue;
                }
                let gate = gates.entry(cond.id).or_insert(TalentGate {
                    condition_id: cond.id,
                    node_id: node.id,
                    required: cond.spent_amount_required,
                    remaining,
                });
                let first = nodes
                    .iter()
                    .find(|first| first.id == gate.node_id)
                    .expect("gate node");
                if (node.position[1], node.position[0]) < (first.position[1], first.position[0]) {
                    gate.node_id = node.id;
                }
            }
        }
        gates.into_values().collect()
    }
    /// Retail shows the selected subtree's currency, or the highest eligible
    /// subtree amount before selection. Currency identity comes from real costs.
    pub fn hero_points(&self) -> i32 {
        let selected = self.graph.hero_selection.as_ref().and_then(|node| {
            node.entries
                .iter()
                .find(|entry| self.entry_rank(node, entry.id) > 0)
                .map(|entry| entry.subtree_id)
        });
        self.graph
            .heroes
            .iter()
            .filter(|tree| selected.is_none_or(|id| id == tree.id))
            .map(|tree| self.hero_points_for(tree))
            .max()
            .unwrap_or(0)
    }
    pub fn hero_points_for(&self, tree: &game_engine_core::talent_data::TalentTree) -> i32 {
        let Some(rules) = &self.rules else { return 0 };
        let currencies: BTreeSet<_> = tree
            .nodes
            .iter()
            .filter_map(|node| rules.node(node.id))
            .flat_map(|node| {
                let group_costs = node
                    .groups
                    .iter()
                    .filter_map(|&id| rules.group(id))
                    .flat_map(|group| &group.costs);
                let entry_costs = node.entries.iter().flat_map(|entry| &entry.costs);
                node.costs.iter().chain(entry_costs).chain(group_costs)
            })
            .map(|cost| cost.currency_id)
            .collect();
        self.editor
            .unspent(self)
            .into_iter()
            .filter(|(id, _)| currencies.contains(id))
            .map(|(_, amount)| amount)
            .sum()
    }
    pub fn gate_tooltip(&self, condition: u32) -> Option<crate::game_tooltip::GameTooltip> {
        let gate = [&self.graph.class, &self.graph.spec]
            .into_iter()
            .chain(&self.graph.heroes)
            .find_map(|tree| {
                self.gates_for_nodes(&tree.nodes)
                    .into_iter()
                    .find(|gate| gate.condition_id == condition)
            })?;
        let noun = if gate.remaining == 1 {
            "point"
        } else {
            "points"
        };
        Some(crate::game_tooltip::GameTooltip::new(
            crate::tooltip_presentation::TooltipPresentation {
                lines: vec![crate::tooltip_presentation::TooltipLineState::colored(
                    format!("Spend {} more {noun} to unlock this row", gate.remaining),
                    TALENT_ERROR_COLOR,
                )],
                ..crate::tooltip_presentation::TooltipPresentation::hidden()
            },
            None,
        ))
    }
    pub fn entry_tooltip(
        &self,
        node_id: u32,
        entry_id: u32,
        mut tooltip: crate::game_tooltip::GameTooltip,
    ) -> Option<crate::game_tooltip::GameTooltip> {
        let node = self.nodes().find(|node| node.id == node_id)?;
        let entry = node.entries.iter().find(|entry| entry.id == entry_id)?;
        let rank = if node.node_type == 2 {
            self.entry_rank(node, entry_id)
        } else {
            self.node_rank(node)
        };
        let max = if node.node_type == 1 {
            node.entries.iter().map(|entry| entry.max_ranks).sum()
        } else {
            entry.max_ranks
        };
        // TraitNodeFlag.HideMaxRank64 and SharedTalentUI AddTooltipInfo.
        let text = if node.flags & HIDE_MAX_RANK != 0 {
            format!("Rank {rank}")
        } else {
            format!("Rank {rank}/{max}")
        };
        tooltip.content.lines.insert(
            0,
            crate::tooltip_presentation::TooltipLineState::colored(text, [1.0; 4]),
        );
        if let Some(gate) = self
            .gates_for_nodes(std::slice::from_ref(node))
            .into_iter()
            .max_by_key(|gate| gate.required)
        {
            tooltip
                .content
                .lines
                .extend(self.gate_tooltip(gate.condition_id)?.content.lines);
        }
        Some(tooltip)
    }
    /// The tooltip of a definition without a spell: its name and description
    /// (`TalentDisplayMixin:AddTooltipTitle`/`AddTooltipDescription`).
    pub fn definition_tooltip(&self, entry_id: u32) -> Option<crate::game_tooltip::GameTooltip> {
        use crate::tooltip_presentation::{
            TOOLTIP_DESCRIPTION_COLOR, TOOLTIP_WHITE, TooltipPresentation, description_lines,
        };
        let name = self.names.get(&entry_id).filter(|name| !name.is_empty())?;
        let description = self
            .descriptions
            .get(&entry_id)
            .cloned()
            .unwrap_or_default();
        Some(crate::game_tooltip::GameTooltip::new(
            TooltipPresentation {
                title: name.clone(),
                title_color: TOOLTIP_WHITE,
                lines: description_lines(&description, TOOLTIP_DESCRIPTION_COLOR),
                ..TooltipPresentation::hidden()
            },
            None,
        ))
    }
    pub fn node_rank(&self, node: &TalentNode) -> u32 {
        if self.editor.snapshot.is_some() {
            self.editor.node_rank(node.id)
        } else {
            node.granted_ranks
        }
    }
    pub fn entry_rank(&self, node: &TalentNode, entry: u32) -> u32 {
        if self.editor.snapshot.is_some() {
            u32::from(self.editor.rank(node.id, entry))
        } else {
            node.granted_ranks
        }
    }
    pub fn nodes(&self) -> impl Iterator<Item = &TalentNode> {
        self.graph
            .class
            .nodes
            .iter()
            .chain(&self.graph.spec.nodes)
            .chain(self.graph.heroes.iter().flat_map(|tree| &tree.nodes))
            .chain(self.graph.hero_selection.iter())
    }
}

pub fn is_initial_specialization(catalog: &SpellCatalogData, spec: u32) -> Result<bool, String> {
    catalog
        .tabs
        .specs
        .get(&spec)
        .map(|specialization| specialization.initial)
        .ok_or_else(|| format!("Unknown specialization {spec}"))
}

pub fn load_talent_view(
    data: &Path,
    class: u32,
    spec: u32,
    catalog: &SpellCatalogData,
) -> Result<TalentView, String> {
    if is_initial_specialization(catalog, spec)? {
        return Err(format!("Initial specialization {spec} has no talent tree"));
    }
    let (graph, rules) =
        load_talent_page_and_rules(&data.join("db2").join(SPELL_DB2_BUILD), class, spec)?;
    describe_talent_view(data, graph, rules, catalog, Some(spec))
}

/// The talent view of a survival background tree (game-server spec "Background talent
/// trees"): definition-only perks named, described and drawn from their `TraitDefinition`.
pub fn load_survival_talent_view(
    data: &Path,
    tree_id: u32,
    catalog: &SpellCatalogData,
) -> Result<TalentView, String> {
    let (graph, rules) = survival::load_survival_talent_page_and_rules(tree_id)?;
    describe_talent_view(data, graph, rules, catalog, None)
}

/// Names, descriptions and icons of a loaded page. A definition without a spell uses its
/// `TraitDefinition` overrides (`TalentUtil.GetTalentName`/`GetTalentDescription`).
fn describe_talent_view(
    data: &Path,
    graph: TalentPage,
    rules: game_engine_core::talent_data::rule_data::TraitTree,
    catalog: &SpellCatalogData,
    spec: Option<u32>,
) -> Result<TalentView, String> {
    let mut view = TalentView {
        graph,
        rules: Some(rules),
        ..Default::default()
    };
    view.icons = collect_talent_icons(&view, catalog)?;
    view.names = view
        .nodes()
        .flat_map(|node| &node.entries)
        .map(|entry| {
            let name = if entry.subtree_id != 0 {
                view.graph
                    .heroes
                    .iter()
                    .find(|tree| tree.id == entry.subtree_id)
                    .map(|tree| tree.name.clone())
                    .ok_or_else(|| {
                        format!(
                            "Talent entry {} has no visible hero tree {}",
                            entry.id, entry.subtree_id
                        )
                    })?
            } else if entry.spell_id == 0 {
                // Local Mainline contains undefined Monk entries. Keep their
                // graph identity/ranks, but do not invent a spell name or art.
                entry.override_name.clone()
            } else {
                catalog
                    .get(entry.spell_id)
                    .map(|spell| spell.name.to_string())
                    .ok_or_else(|| {
                        format!("Talent entry {} has no spell {}", entry.id, entry.spell_id)
                    })?
            };
            Ok((entry.id, name))
        })
        .collect::<Result<_, String>>()?;
    let context = game_engine_core::spell_catalog::SpellTextContext {
        spec_id: spec,
        ..Default::default()
    };
    view.descriptions = view
        .nodes()
        .flat_map(|node| &node.entries)
        .filter_map(|entry| {
            let description = if entry.subtree_id != 0 {
                view.graph
                    .heroes
                    .iter()
                    .find(|tree| tree.id == entry.subtree_id)
                    .map(|tree| tree.description.clone())
            } else if entry.spell_id == 0 {
                Some(entry.override_description.clone()).filter(|text| !text.is_empty())
            } else {
                catalog.render_description(entry.spell_id, &context)
            };
            description.map(|text| (entry.id, text))
        })
        .collect();
    view.replaced_names = view
        .rules
        .as_ref()
        .unwrap()
        .nodes
        .iter()
        .flat_map(|node| &node.entries)
        .filter_map(|entry| {
            catalog
                .get(entry.overrides_spell_id)
                .map(|spell| (entry.id, spell.name.to_string()))
        })
        .collect();
    view.missing_icons = read_missing_icons(data, &view.icons)?;
    if !view.missing_icons.is_empty() {
        eprintln!(
            "Talents missing local icon FDIDs (no substitute art): {:?}",
            view.missing_icons
        );
    }
    Ok(view)
}
fn collect_talent_icons(
    view: &TalentView,
    catalog: &SpellCatalogData,
) -> Result<BTreeMap<u32, u32>, String> {
    view.nodes()
        .flat_map(|node| &node.entries)
        .map(|entry| {
            let fdid = if entry.spell_id == 0 && entry.override_icon == 0 {
                0
            } else if entry.override_icon != 0 {
                entry.override_icon
            } else {
                catalog
                    .get(entry.spell_id)
                    .ok_or_else(|| {
                        format!(
                            "Talent entry {}: missing local spell {}",
                            entry.id, entry.spell_id
                        )
                    })?
                    .icon_fdid
            };
            Ok((entry.id, fdid))
        })
        .collect()
}
fn read_missing_icons(data: &Path, icons: &BTreeMap<u32, u32>) -> Result<BTreeSet<u32>, String> {
    let mut missing = BTreeSet::new();
    for &fdid in icons.values() {
        if fdid == 0 {
            continue;
        }
        let path = data.join(format!("textures/{fdid}.blp"));
        match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => (),
            Ok(_) => return Err(format!("Talent icon {} is not a file", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing.insert(fdid);
            }
            Err(error) => return Err(format!("Read talent icon {}: {error}", path.display())),
        }
    }
    Ok(missing)
}

/// Shared entry identity for the live spell tooltip source.
pub fn talent_button_node(name: &str) -> Option<u32> {
    name.strip_prefix("TalentNode")
        .or_else(|| name.strip_prefix("TalentChoiceNode"))?
        .split_once("Entry")?
        .0
        .parse()
        .ok()
}

pub fn talent_button_entry(name: &str) -> Option<u32> {
    name.strip_prefix("TalentNode")
        .or_else(|| name.strip_prefix("TalentChoiceNode"))?
        .split_once("Entry")?
        .1
        .split_once("Spell")?
        .0
        .parse()
        .ok()
}
pub fn talent_button_spell(name: &str) -> Option<u32> {
    let node = name
        .strip_prefix("TalentNode")
        .or_else(|| name.strip_prefix("TalentChoiceNode"))?;
    let (_, spell) = node.rsplit_once("Spell")?;
    spell
        .strip_suffix("Button")?
        .parse()
        .ok()
        .filter(|&spell| spell != 0)
}
