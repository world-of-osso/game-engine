//! Corpse stash offers and map markers from real stash lists.

use game_engine_core::minimap_data::{MapMask, MinimapView};
use shared::protocol::{DeathPositionSnapshot, SurvivalCorpseStash, SurvivalCorpseStashes};

use super::*;
use crate::popup::{PopupOutcome, PopupStack};

fn at(x: f32) -> DeathPositionSnapshot {
    DeathPositionSnapshot {
        map_id: 0,
        x,
        y: 56.0,
        z: -74.0,
    }
}

fn stash(id: u64, owner: u64, name: &str, x: f32) -> SurvivalCorpseStash {
    SurvivalCorpseStash {
        stash_id: id,
        owner_character_id: owner,
        owner_name: name.into(),
        position: at(x),
        stacks: 2,
        expires_in_secs: 7_000,
    }
}

fn stashes() -> SurvivalCorpseStashes {
    SurvivalCorpseStashes {
        stashes: vec![
            stash(1, 30, "Wren", -9_465.0),
            stash(2, 31, "Moss", -9_400.0),
        ],
        reach_yd: 5.0,
    }
}

fn texts(popups: &PopupStack) -> Vec<String> {
    popups
        .visible()
        .into_iter()
        .map(|entry| entry.spec.text)
        .collect()
}

/// Within 5 yd of its own stash a living survivor is asked to take its belongings back;
/// accepting sends the request once; walking away hides the offer.
#[test]
fn the_stash_in_reach_is_offered_and_accepted() {
    let list = stashes();
    let mut flow = StashFlow::default();
    let mut popups = PopupStack::default();
    flow.sync_popup(&mut popups, &list, Some(&at(-9_458.0)), true, Some(30));
    assert!(texts(&popups).is_empty(), "7 yd away");
    flow.sync_popup(&mut popups, &list, Some(&at(-9_461.0)), true, Some(30));
    assert_eq!(texts(&popups), ["Take back your belongings?"]);
    flow.sync_popup(&mut popups, &list, Some(&at(-9_461.0)), false, Some(30));
    assert!(texts(&popups).is_empty(), "dead survivors take nothing");
    flow.sync_popup(&mut popups, &list, Some(&at(-9_461.0)), true, Some(30));
    popups.accept_top();
    assert_eq!(flow.popup_results(&popups.drain_results()), Some(1));
    flow.sync_popup(&mut popups, &list, Some(&at(-9_461.0)), true, Some(30));
    assert!(texts(&popups).is_empty(), "the request is in flight");
    flow.receive();
    flow.sync_popup(&mut popups, &list, Some(&at(-9_461.0)), true, Some(30));
    assert_eq!(texts(&popups).len(), 1, "still there after the answer");
}

/// A group-mate's stash names its owner; a declined offer comes back only after leaving
/// reach.
#[test]
fn declined_offers_wait_until_the_survivor_leaves_reach() {
    let list = stashes();
    let mut flow = StashFlow::default();
    let mut popups = PopupStack::default();
    flow.sync_popup(&mut popups, &list, Some(&at(-9_402.0)), true, Some(30));
    assert_eq!(texts(&popups), ["Take Moss's belongings?"]);
    popups.cancel_top();
    assert_eq!(flow.popup_results(&popups.drain_results()), None);
    flow.sync_popup(&mut popups, &list, Some(&at(-9_402.0)), true, Some(30));
    assert!(texts(&popups).is_empty());
    flow.sync_popup(&mut popups, &list, Some(&at(-9_420.0)), true, Some(30));
    flow.sync_popup(&mut popups, &list, Some(&at(-9_402.0)), true, Some(30));
    assert_eq!(texts(&popups).len(), 1);
    let _ = PopupOutcome::Accepted;
}

/// Each stash on the map gets a corpse marker named for its id.
#[test]
fn stashes_get_corpse_markers_on_their_map() {
    use crate::corpse_markers::corpse_minimap_blips;
    use crate::death_flow::DeathFlow;
    use crate::minimap::BlipKind;
    let view = MinimapView {
        center: [-9_465.0, -74.0],
        diameter: 300.0,
        mask: MapMask::Round,
        rotation: 0.0,
    };
    let list = stashes();
    let flow = DeathFlow::default();
    let blips = corpse_minimap_blips(&flow, &list, &view, 0, 198.0);
    assert_eq!(
        blips.iter().map(|blip| blip.unit).collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(blips[0].offset, [0.0, 0.0]);
    assert_eq!(blips[0].kind, BlipKind::Corpse { edge: false });
    assert_eq!(blips[1].kind, BlipKind::Corpse { edge: false });
    assert!((blips[1].offset[1] + 65.0 / 300.0).abs() < 0.00001);
    assert!(corpse_minimap_blips(&flow, &list, &view, 1, 198.0).is_empty());
}
