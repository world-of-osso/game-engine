use shared::protocol::SurvivalItemCount;

use super::*;

const LINEN_CLOTH: u32 = 2589;
const COPPER_BAR: u32 = 2840;
const ROUGH_BLASTING_POWDER: u32 = 4357;
const BLACKSMITH_HAMMER: u32 = 5956;

fn count(item_id: u32, count: u16) -> SurvivalItemCount {
    SurvivalItemCount { item_id, count }
}

/// Two of the server's recipes (game-server `data/recipes.tsv` 1 and 9).
fn recipes() -> SurvivalRecipeList {
    SurvivalRecipeList {
        recipes: vec![
            SurvivalRecipeInfo {
                id: 1,
                name: "Linen Bandage".into(),
                station: SurvivalCraftStation::Hand,
                skill: 8,
                skill_level: 0,
                craft_ms: 2_000,
                output: count(1251, 1),
                reagents: vec![count(LINEN_CLOTH, 1)],
                tools: Vec::new(),
                known: true,
            },
            SurvivalRecipeInfo {
                id: 9,
                name: "Crafted Light Shot".into(),
                station: SurvivalCraftStation::Workbench,
                skill: 9,
                skill_level: 4,
                craft_ms: 3_000,
                output: count(8067, 20),
                reagents: vec![count(COPPER_BAR, 1), count(ROUGH_BLASTING_POWDER, 1)],
                tools: vec![BLACKSMITH_HAMMER],
                known: false,
            },
        ],
    }
}

fn name(item: u32) -> String {
    match item {
        LINEN_CLOTH => "Linen Cloth",
        COPPER_BAR => "Copper Bar",
        ROUGH_BLASTING_POWDER => "Rough Blasting Powder",
        BLACKSMITH_HAMMER => "Blacksmith Hammer",
        _ => "?",
    }
    .into()
}

#[test]
fn survival_recipes_fill_the_professions_book_by_station_with_known_ones_learned() {
    let mut state = SurvivalScavengingState::default();
    assert!(!state.active());
    state.receive_recipes(recipes());
    assert!(state.active());
    let mut book = state.book();
    assert_eq!(book.snapshot.spells, vec![1]);
    let groups: Vec<(String, Vec<u32>)> = book
        .groups()
        .into_iter()
        .map(|(category, recipes)| {
            (
                category,
                recipes.iter().map(|recipe| recipe.spell_id).collect(),
            )
        })
        .collect();
    assert_eq!(
        groups,
        vec![("By Hand".into(), vec![1]), ("Workbench".into(), vec![9])],
        "learned groups first, then unlearned (Professions.lua)"
    );
    book.selected = Some(9);
    let recipe = book.selected_recipe().unwrap();
    assert_eq!(recipe.output, Some((8067, 20)));
    assert_eq!(recipe.min_rank, 4);
    assert!(!book.selected_is_learned());
    assert_eq!(
        state.craft(1, 3),
        Some(SurvivalCraft {
            recipe: 1,
            count: 3
        })
    );
    assert_eq!(state.craft(9, 1), None, "unknown recipe");
    assert_eq!(state.craft(1, 0), None);
}

#[test]
fn requirements_name_the_station_and_tools_and_colour_the_unmet_ones_red() {
    let mut state = SurvivalScavengingState::default();
    state.receive_recipes(recipes());
    let mut owned = BTreeMap::new();
    assert_eq!(state.requirements(1, &owned, name), Vec::new());
    assert!(state.requirements_met(1, &owned));
    assert_eq!(required_tools_text(&[]), "");

    let requirements = state.requirements(9, &owned, name);
    assert_eq!(
        requirements,
        vec![
            ("Workbench".to_string(), false),
            ("Blacksmith Hammer".to_string(), false)
        ]
    );
    assert_eq!(
        required_tools_text(&requirements),
        "|cffffd100Requires:|r |cffff2020Workbench|r, |cffff2020Blacksmith Hammer|r"
    );
    state.receive_stations(SurvivalStationsNearby {
        campfire: false,
        workbench: true,
        ..Default::default()
    });
    owned.insert(BLACKSMITH_HAMMER, 1);
    assert!(state.requirements_met(9, &owned));
    assert_eq!(
        required_tools_text(&state.requirements(9, &owned, name)),
        "|cffffd100Requires:|r Workbench, Blacksmith Hammer"
    );
}

#[test]
fn actions_run_on_the_cast_bar_and_end_completed_or_interrupted() {
    let mut state = SurvivalScavengingState::default();
    state.receive_recipes(recipes());
    state.receive_progress(SurvivalActionProgress {
        action: SurvivalAction::Search { object: 77 },
        state: SurvivalActionState::Started { duration_ms: 3_000 },
    });
    let cast = state.cast().unwrap();
    assert_eq!(
        (cast.spell_id, cast.spell_name.as_str(), cast.duration),
        (SEARCH_CAST_ID, "Searching...", 3.0)
    );
    state.advance(1.25);
    state.advance(5.0);
    assert_eq!(
        state.cast().unwrap().elapsed,
        3.0,
        "clamped to its duration"
    );
    state.receive_progress(SurvivalActionProgress {
        action: SurvivalAction::Search { object: 77 },
        state: SurvivalActionState::Completed,
    });
    assert!(state.cast().is_none());
    assert_eq!(state.take_ended(), vec![(SEARCH_CAST_ID, false)]);

    let craft = SurvivalAction::Craft {
        recipe: 1,
        count: 2,
    };
    state.receive_progress(SurvivalActionProgress {
        action: craft,
        state: SurvivalActionState::Started { duration_ms: 2_000 },
    });
    let cast = state.cast().unwrap().clone();
    assert_eq!(cast.spell_name, "Linen Bandage");
    assert_ne!(cast.spell_id, SEARCH_CAST_ID);
    // The craft's bar shows the bandage it makes; the search has no output.
    assert_eq!(state.craft_output(cast.spell_id), Some(1251));
    assert_eq!(state.craft_output(SEARCH_CAST_ID), None);
    state.receive_progress(SurvivalActionProgress {
        action: craft,
        state: SurvivalActionState::Interrupted,
    });
    assert!(state.cast().is_none());
    assert_eq!(state.take_ended(), vec![(cast.spell_id, true)]);
    assert!(state.take_ended().is_empty());
}

#[test]
fn craft_refusals_become_retail_error_lines_with_the_recipes_names() {
    let mut state = SurvivalScavengingState::default();
    state.receive_recipes(recipes());
    let owned = BTreeMap::from([(COPPER_BAR, 1)]);
    let result = |recipe, error| SurvivalCraftResult {
        recipe,
        crafted: 0,
        error: Some(error),
    };
    for (recipe, error) in [
        (
            9,
            SurvivalCraftError::NeedsStation(SurvivalCraftStation::Workbench),
        ),
        (9, SurvivalCraftError::MissingTool),
        (9, SurvivalCraftError::MissingReagents),
        (1, SurvivalCraftError::Interrupted),
        (1, SurvivalCraftError::TooHeavy),
    ] {
        state.receive_craft_result(result(recipe, error));
    }
    state.receive_craft_result(SurvivalCraftResult {
        recipe: 1,
        crafted: 2,
        error: None,
    });
    assert_eq!(
        state.take_errors(&owned, name),
        vec![
            "Requires Workbench",
            "Requires Blacksmith Hammer",
            "Missing reagent: Rough Blasting Powder",
            "Interrupted",
            "You are carrying too much.",
        ]
    );
    assert!(state.take_errors(&owned, name).is_empty());
}

/// Smelt Copper (game-server `data/recipes.tsv` 10): a Forge recipe (WP16).
fn smelt_copper() -> SurvivalRecipeInfo {
    SurvivalRecipeInfo {
        id: 10,
        name: "Smelt Copper".into(),
        station: SurvivalCraftStation::Forge,
        skill: 9,
        skill_level: 0,
        craft_ms: 1_500,
        output: count(COPPER_BAR, 1),
        reagents: vec![count(2770, 1)],
        tools: Vec::new(),
        known: true,
    }
}

#[test]
fn a_station_recipe_shows_requires_forge_red_until_a_forge_is_in_reach() {
    let mut state = SurvivalScavengingState::default();
    let mut list = recipes();
    list.recipes.push(smelt_copper());
    state.receive_recipes(list);
    let owned = BTreeMap::new();
    let requirements = state.requirements(10, &owned, name);
    assert_eq!(requirements, vec![("Forge".to_string(), false)]);
    assert_eq!(
        required_tools_text(&requirements),
        "|cffffd100Requires:|r |cffff2020Forge|r"
    );
    assert!(!state.requirements_met(10, &owned));

    // An anvil or a workbench in reach does not serve a Forge recipe.
    state.receive_stations(SurvivalStationsNearby {
        workbench: true,
        anvil: true,
        ..Default::default()
    });
    assert!(!state.requirements_met(10, &owned));
    state.receive_stations(SurvivalStationsNearby {
        forge: true,
        ..Default::default()
    });
    assert!(state.requirements_met(10, &owned));
    assert_eq!(
        required_tools_text(&state.requirements(10, &owned, name)),
        "|cffffd100Requires:|r Forge"
    );
    assert_eq!(
        state.craft_error_text(
            10,
            SurvivalCraftError::NeedsStation(SurvivalCraftStation::Forge),
            &owned,
            &name
        ),
        "Requires Forge"
    );

    // The recipe list groups it under its station, after the hand and workbench groups.
    let groups: Vec<String> = state
        .book()
        .groups()
        .into_iter()
        .map(|(category, _)| category)
        .collect();
    assert_eq!(groups, ["By Hand", "Forge", "Workbench"]);
}

#[test]
fn every_station_names_its_group_in_the_protocol_order() {
    let names: Vec<&str> = SurvivalCraftStation::STATIONS
        .into_iter()
        .map(station_name)
        .collect();
    assert_eq!(
        names,
        [
            "Campfire",
            "Workbench",
            "Forge",
            "Anvil",
            "Stove",
            "Tanning Rack",
            "Loom",
            "Alchemy Table",
            "Smokehouse"
        ]
    );
    let orders: Vec<i32> = SurvivalCraftStation::STATIONS
        .into_iter()
        .map(station_order)
        .collect();
    assert!(orders.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(station_order(SurvivalCraftStation::Hand), 0);
}
