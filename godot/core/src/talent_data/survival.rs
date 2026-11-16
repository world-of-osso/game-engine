//! Survival background talent trees (game-server `docs/specs/survival-mode.md`
//! "Background talent trees"): DB2 trait rows in the survival ID range, written by
//! game-server `scripts/survival_talent_trees.py --engine` into `survival_talents/` here.
//! They project through the Retail talent page and rule loaders like a class tree: the
//! Survivor half on class points, the background's half on spec points.

use super::{
    CLASS_CURRENCY, Projection, SPEC_CURRENCY, Tables, TalentPage, infer_main_sides, project_nodes,
    read_edges, rule_data, rule_loader, select_tree,
};

/// Survival trait rows have IDs from here (above every Retail trait ID).
pub const SURVIVAL_TRAIT_ID_MIN: u32 = 900_000;
const SURVIVAL_TRAIT_ID_END: u32 = 1_000_000;
/// The name of every tree's left half.
const SURVIVOR_HALF: &str = "Survivor";
/// Survivors are stored as Warriors where their race allows; the trees use the Warrior
/// tree's grid, so its `ClassVisuals` pan offset centres them.
const LAYOUT_CLASS: &str = "Warrior";

macro_rules! table {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("survival_talents/", $name, ".csv")),
        )
    };
}

const TABLES: [(&str, &str); 15] = [
    table!("TraitTree"),
    table!("TraitNode"),
    table!("TraitNodeEntry"),
    table!("TraitDefinition"),
    table!("TraitEdge"),
    table!("TraitNodeXTraitNodeEntry"),
    table!("TraitCurrency"),
    table!("TraitCurrencySource"),
    table!("TraitTreeXTraitCurrency"),
    table!("TraitCost"),
    table!("TraitNodeGroup"),
    table!("TraitNodeGroupXTraitNode"),
    table!("TraitNodeGroupXTraitCost"),
    table!("TraitNodeGroupXTraitCond"),
    table!("TraitCond"),
];

/// Each background's page background: a Retail spec background of a fitting theme
/// (chosen here; survival has no art of its own).
const BACKGROUNDS: [(u32, &str); 6] = [
    (900_001, "talents-background-priest-holy"),
    (900_002, "talents-background-hunter-marksmanship"),
    (900_003, "talents-background-hunter-survival"),
    (900_004, "talents-background-warrior-protection"),
    (900_005, "talents-background-druid-restoration"),
    (900_006, "talents-background-warrior-arms"),
];

/// Whether `tree_id` is a survival background tree.
pub fn is_survival_tree(tree_id: u32) -> bool {
    (SURVIVAL_TRAIT_ID_MIN..SURVIVAL_TRAIT_ID_END).contains(&tree_id)
}

/// The talent page and rule graph of the survival tree `tree_id`.
pub fn load_survival_talent_page_and_rules(
    tree_id: u32,
) -> Result<(TalentPage, rule_data::TraitTree), String> {
    let tables = Tables::embedded(&TABLES)?;
    let background = tables.row("TraitTree", tree_id)?.text("TitleText_lang")?;
    let background_atlas = BACKGROUNDS
        .iter()
        .find(|(id, _)| *id == tree_id)
        .map(|(_, atlas)| atlas.to_string())
        .ok_or_else(|| format!("Survival talent tree {tree_id} has no background art"))?;
    let projection = Projection::build(&tables, 0)?;
    let (nodes, subtrees) = project_nodes(&projection, tree_id)?;
    let edges = read_edges(&tables, &nodes)?;
    let sides = infer_main_sides(&projection, &nodes, &subtrees, &edges)?;
    let half = |name: &str, currency: u32| {
        select_tree(tree_id, name, &nodes, &edges, |node| {
            sides.get(&node.id) == Some(&currency)
        })
    };
    let page = TalentPage {
        tree_id,
        class: half(SURVIVOR_HALF, CLASS_CURRENCY),
        spec: half(background, SPEC_CURRENCY),
        background_atlas: Some(background_atlas),
        layout_class: Some(LAYOUT_CLASS.to_string()),
        ..Default::default()
    };
    let rules = rule_loader::load_trait_rules_from_tables(&tables, tree_id)?;
    Ok((page, rules))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of the six trees: 25 Survivor and 25 background nodes, three choice nodes per
    /// half, named halves, definition names and icons, and the rules' two currencies.
    #[test]
    fn every_survival_tree_projects_two_named_halves_with_their_perks() {
        for (tree_id, background) in [
            (900_001, "Medic"),
            (900_002, "Mechanic"),
            (900_003, "Hunter"),
            (900_004, "Builder"),
            (900_005, "Farmer"),
            (900_006, "Militia"),
        ] {
            let (page, rules) = load_survival_talent_page_and_rules(tree_id).unwrap();
            assert_eq!(page.class.name, "Survivor");
            assert_eq!(page.spec.name, background);
            assert_eq!(page.class.nodes.len(), 25);
            assert_eq!(page.spec.nodes.len(), 25);
            let choices: Vec<_> = page
                .spec
                .nodes
                .iter()
                .filter(|n| n.node_type == 2)
                .collect();
            assert_eq!(choices.len(), 3);
            assert!(
                choices.iter().all(|node| node.flags & 1 != 0),
                "ShowMultipleIcons"
            );
            for entry in page
                .class
                .nodes
                .iter()
                .chain(&page.spec.nodes)
                .flat_map(|n| &n.entries)
            {
                assert_eq!(entry.spell_id, 0);
                assert!(!entry.override_name.is_empty());
                assert!(!entry.override_description.is_empty());
                assert_ne!(entry.override_icon, 0);
            }
            let flags: Vec<u32> = rules.currencies.iter().map(|c| c.flags).collect();
            assert_eq!(flags, vec![CLASS_CURRENCY, SPEC_CURRENCY]);
            assert!(is_survival_tree(page.tree_id));
        }
        let (medic, _) = load_survival_talent_page_and_rules(900_001).unwrap();
        let strides = medic
            .class
            .nodes
            .iter()
            .flat_map(|n| &n.entries)
            .next()
            .unwrap();
        assert_eq!(strides.override_name, "Long Strides");
        assert_eq!(strides.override_icon, 136_103);
        assert!(!is_survival_tree(850));
    }
}
