//! Retail death dialogs over the realm's death snapshot. See docs/specs/death-flow.md.
use crate::popup::{PopupOutcome, PopupResult, PopupSpec, PopupStack};
use shared::protocol::{
    DeathPositionSnapshot, DeathSnapshot, DeathStateSnapshot, DeathStateUpdate,
};

pub const DEATH_POPUP: &str = "DEATH";
pub const CORPSE_POPUP: &str = "RECOVER_CORPSE";
pub const HEALER_POPUP: &str = "XP_LOSS";
pub const RESURRECT_POPUP: &str = "RESURRECT";
const DEATH_KEYS: [&str; 4] = [DEATH_POPUP, CORPSE_POPUP, HEALER_POPUP, RESURRECT_POPUP];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathRequest {
    Release,
    Corpse,
    Stuck,
    SpiritHealer,
    Resurrection {
        caster: u64,
        spell_id: u32,
        accept: bool,
    },
}

#[derive(Default)]
pub struct DeathFlow {
    pub snapshot: Option<DeathSnapshot>,
    offer: Option<shared::protocol::ResurrectionOffer>,
    active: Option<&'static str>,
    pending: bool,
    healer_requested: bool,
    /// The game mode's DEATH dialog text in place of the graveyard one.
    release_text: Option<String>,
    release_text_changed: bool,
}
impl DeathFlow {
    /// A game mode that releases elsewhere than to a graveyard names the place, as Retail's
    /// DEATH dialog swaps its text in `OnShow` (Mainline/GameDialogDefs.lua:195-199).
    pub fn set_release_text(&mut self, text: Option<String>) {
        if self.release_text != text {
            self.release_text = text;
            self.release_text_changed = true;
        }
    }

    /// Error-only replies retain the last snapshot and unlock retry.
    pub fn receive(&mut self, update: DeathStateUpdate) -> Option<String> {
        if let Some(snapshot) = update.snapshot {
            if snapshot.state != DeathStateSnapshot::Ghost {
                self.healer_requested = false;
            }
            if matches!(
                snapshot.state,
                DeathStateSnapshot::Alive | DeathStateSnapshot::Resurrecting
            ) {
                self.offer = None;
            }
            self.snapshot = Some(snapshot);
        }
        self.pending = false;
        update.error
    }

    pub fn receive_offer(&mut self, offer: shared::protocol::ResurrectionOffer) {
        self.offer = Some(offer);
        self.pending = false;
    }

    /// An explicit interaction with the healer opens XP_LOSS, not arrival at the graveyard.
    pub fn request_spirit_healer(&mut self, position: &DeathPositionSnapshot) -> bool {
        let graveyard = self
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.graveyard.as_ref());
        let available =
            self.is_ghost() && in_range(position, graveyard, shared::death::SPIRIT_HEALER_RANGE);
        if available {
            self.healer_requested = true;
        }
        available
    }

    pub fn is_dead(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.state == DeathStateSnapshot::Dead)
    }

    pub fn is_ghost(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.state == DeathStateSnapshot::Ghost)
    }

    pub fn corpse(&self) -> Option<&DeathPositionSnapshot> {
        self.snapshot
            .as_ref()
            .filter(|_| self.is_ghost())?
            .corpse
            .as_ref()
    }

    /// Server range booleans are only sampled on requests, not on movement. Use the
    /// supplied positions and shared server range constants; server validates acceptance.
    fn popup_key(&self, position: Option<&DeathPositionSnapshot>) -> Option<&'static str> {
        if self.offer.is_some() {
            return Some(RESURRECT_POPUP);
        }
        let snapshot = self.snapshot.as_ref()?;
        match snapshot.state {
            DeathStateSnapshot::Dead => Some(DEATH_POPUP),
            DeathStateSnapshot::Ghost => self.ghost_popup_key(snapshot, position?),
            DeathStateSnapshot::Alive | DeathStateSnapshot::Resurrecting => None,
        }
    }

    fn ghost_popup_key(
        &self,
        snapshot: &DeathSnapshot,
        position: &DeathPositionSnapshot,
    ) -> Option<&'static str> {
        let healer_in_range = in_range(
            position,
            snapshot.graveyard.as_ref(),
            shared::death::SPIRIT_HEALER_RANGE,
        );
        if self.healer_requested && healer_in_range {
            Some(HEALER_POPUP)
        } else if in_range(
            position,
            snapshot.corpse.as_ref(),
            shared::death::CORPSE_RESURRECT_RANGE,
        ) {
            Some(CORPSE_POPUP)
        } else {
            None
        }
    }

    pub fn sync_popups(
        &mut self,
        popups: &mut PopupStack,
        position: Option<&DeathPositionSnapshot>,
        level: u8,
    ) {
        let key = self.popup_key(position);
        if key != Some(HEALER_POPUP) {
            self.healer_requested = false;
        }
        self.active = key;
        for stale in DEATH_KEYS
            .into_iter()
            .filter(|candidate| Some(*candidate) != key)
        {
            popups.hide(stale);
        }
        let Some(key) = key else { return };
        let release_text = self.release_text.clone().filter(|_| key == DEATH_POPUP);
        if self.pending {
            popups.hide(key);
        } else if !popups.contains(key) {
            let mut spec = self
                .offer
                .as_ref()
                .filter(|_| key == RESURRECT_POPUP)
                .map(resurrection_popup)
                .unwrap_or_else(|| popup_spec(key, level));
            if let Some(text) = release_text {
                spec.text = text;
            }
            popups.push(spec);
        } else if key == DEATH_POPUP && self.release_text_changed {
            let text = release_text.unwrap_or_else(|| popup_spec(key, level).text);
            popups.set_text(key, text);
        }
        self.release_text_changed = false;
    }

    pub fn popup_results(&mut self, results: &[PopupResult]) -> Option<DeathRequest> {
        if self.pending {
            return None;
        }
        let key = self.active?;
        let result = results.iter().find(|result| result.key == key)?;
        if key == RESURRECT_POPUP {
            let offer = self.offer.take()?;
            let accept = result.outcome == PopupOutcome::Accepted;
            self.pending = accept;
            return Some(DeathRequest::Resurrection {
                caster: offer.caster,
                spell_id: offer.spell_id,
                accept,
            });
        }
        if result.outcome != PopupOutcome::Accepted {
            if key == HEALER_POPUP {
                self.healer_requested = false;
            }
            return None;
        }
        self.pending = true;
        match key {
            DEATH_POPUP => Some(DeathRequest::Release),
            CORPSE_POPUP => Some(DeathRequest::Corpse),
            HEALER_POPUP => Some(DeathRequest::SpiritHealer),
            _ => unreachable!("death flow selects only death popup keys"),
        }
    }
}

fn in_range(
    position: &DeathPositionSnapshot,
    destination: Option<&DeathPositionSnapshot>,
    radius: f32,
) -> bool {
    let Some(destination) = destination else {
        return false;
    };
    let distance_squared = (position.x - destination.x).powi(2)
        + (position.y - destination.y).powi(2)
        + (position.z - destination.z).powi(2);
    position.map_id == destination.map_id && distance_squared <= radius * radius
}

fn resurrection_popup(offer: &shared::protocol::ResurrectionOffer) -> PopupSpec {
    PopupSpec {
        key: RESURRECT_POPUP.into(),
        text: format!("{} wants to resurrect you.", offer.caster_name),
        accept_label: "Accept".into(),
        cancel_label: Some("Decline".into()),
        timeout: Some(std::time::Duration::from_millis(u64::from(
            offer.time_left_ms,
        ))),
        confirm_text: None,
    }
}

fn popup_spec(key: &str, level: u8) -> PopupSpec {
    // GlobalStrings.csv:4876,430,1912,169,171; Mainline/GameDialogDefs.lua:183,
    // GameDialogDefs.lua:2031 and Mainline/GameDialogDefs.lua:1050.
    let (text, accept, cancel) = match key {
        DEATH_POPUP => (
            "You have died. Release to the nearest graveyard?".into(),
            "Release Spirit",
            None,
        ),
        CORPSE_POPUP => ("Resurrect now?".into(), "Accept", None),
        HEALER_POPUP => (healer_text(level), "Accept", Some("Cancel")),
        _ => unreachable!("known death dialog"),
    };
    PopupSpec {
        key: key.into(),
        text,
        accept_label: accept.into(),
        cancel_label: cancel.map(str::to_owned),
        timeout: None,
        confirm_text: None,
    }
}

/// A survivor's DEATH dialog text: Retail `DEATH_RELEASE_NOTIMER` ("You have died. Release
/// to the nearest graveyard?", GlobalStrings 16261) naming the bed or start point it
/// releases to instead of a graveyard.
pub fn survival_release_text(place: &shared::protocol::SurvivalReleasePlace) -> String {
    use shared::protocol::SurvivalReleasePlace;
    match place {
        SurvivalReleasePlace::Bed => "You have died. Release to your bed?".into(),
        SurvivalReleasePlace::StartPoint { name } => format!("You have died. Release to {name}?"),
    }
}

fn healer_text(level: u8) -> String {
    // Retail CONFIRM_XP_LOSS/NO_SICKNESS (GlobalStrings.csv:1910,4231), formatted
    // with pinned realm's 25% loss and ten-minute sickness, rather than promising 50%.
    if level < shared::death::RES_SICKNESS_MIN_LEVEL {
        "If you find your corpse, you can resurrect for no penalty.  If I resurrect you all of your equipped items will take 25% durability damage.".into()
    } else {
        "If you find your corpse, you can resurrect for no penalty.  If I resurrect you all of your equipped items will take 25% durability damage and you will be afflicted by 10 minutes of Resurrection Sickness.".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::static_popup_component::{
        StaticPopupState, parse_popup_action, static_popup_screen,
    };
    use shared::protocol::DeathStateSnapshot;
    use ui_toolkit::{
        atlas::{ActiveSkin, set_thread_skin},
        registry::FrameRegistry,
        screen::{Screen, SharedContext},
    };

    fn at(x: f32) -> DeathPositionSnapshot {
        DeathPositionSnapshot {
            map_id: 0,
            x,
            y: 3.0,
            z: -7.0,
        }
    }
    fn update(state: DeathStateSnapshot) -> DeathStateUpdate {
        DeathStateUpdate {
            snapshot: Some(DeathSnapshot {
                state,
                corpse: Some(at(12.0)),
                graveyard: Some(at(200.0)),
                can_resurrect_at_corpse: false,
                spirit_healer_available: false,
            }),
            message: None,
            error: None,
        }
    }
    fn draw_and_accept(
        stack: &mut PopupStack,
        skin: ActiveSkin,
        text: &str,
        label: &str,
    ) -> Vec<PopupResult> {
        set_thread_skin(skin);
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        let mut shared = SharedContext::new();
        shared.insert(StaticPopupState {
            popups: stack.visible(),
        });
        Screen::new(static_popup_screen).sync(&shared, &mut registry);
        assert_eq!(
            crate::ui::screens::screen_test_helpers::fontstring_text(&registry, "StaticPopup1Text"),
            text
        );
        let button = registry
            .get(
                registry
                    .get_by_name("StaticPopup1Button1")
                    .expect("accept button"),
            )
            .unwrap();
        let action = button.onclick.as_deref().expect("click action");
        let (id, outcome) = parse_popup_action(action).expect("popup action");
        assert!(
            matches!(button.widget_data.as_ref(), Some(ui_toolkit::frame::WidgetData::Button(data)) if data.text == label)
        );
        assert_eq!(stack.visible()[0].spec.accept_label, label);
        assert!(stack.resolve(id, outcome));
        stack.drain_results()
    }
    #[test]
    fn rezrtap_resurrect_popup_accept_both_skins() {
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Dead));
            flow.receive_offer(shared::protocol::ResurrectionOffer {
                caster: 42,
                caster_name: "Alicia".into(),
                spell_id: 7328,
                time_left_ms: 60_000,
            });
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(!stack.contains(DEATH_POPUP));
            assert!(stack.contains("RESURRECT"));
            let results =
                draw_and_accept(&mut stack, skin, "Alicia wants to resurrect you.", "Accept");
            assert_eq!(
                flow.popup_results(&results),
                Some(DeathRequest::Resurrection {
                    caster: 42,
                    spell_id: 7328,
                    accept: true,
                })
            );
            assert_eq!(flow.popup_results(&results), None);
        }
    }

    #[test]
    fn rezrtap_decline_timeout_and_alive_clear_offer() {
        for timeout in [false, true] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Dead));
            flow.receive_offer(shared::protocol::ResurrectionOffer {
                caster: 42,
                caster_name: "Alicia".into(),
                spell_id: 7328,
                time_left_ms: 60_000,
            });
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            if timeout {
                stack.tick(std::time::Duration::from_secs(60));
            } else {
                stack.cancel_top();
            }
            assert_eq!(
                flow.popup_results(&stack.drain_results()),
                Some(DeathRequest::Resurrection {
                    caster: 42,
                    spell_id: 7328,
                    accept: false,
                })
            );
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(stack.contains(DEATH_POPUP));
            flow.receive_offer(shared::protocol::ResurrectionOffer {
                caster: 43,
                caster_name: "Bran".into(),
                spell_id: 2006,
                time_left_ms: 60_000,
            });
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(stack.contains(RESURRECT_POPUP));
            flow.receive(update(DeathStateSnapshot::Alive));
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(!stack.is_open());
        }
    }

    #[test]
    fn deathstate_dead_popup_release_both_skins() {
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Dead));
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(stack.contains("DEATH"));
            let results = draw_and_accept(
                &mut stack,
                skin,
                "You have died. Release to the nearest graveyard?",
                "Release Spirit",
            );
            assert_eq!(flow.popup_results(&results), Some(DeathRequest::Release));
            assert_eq!(flow.popup_results(&results), None, "one request per answer");
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            assert!(!stack.is_open(), "wait for authoritative reply");
        }
    }
    #[test]
    fn deathstate_survivor_release_names_its_place_both_skins() {
        use shared::protocol::SurvivalReleasePlace;
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Dead));
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            // The place arrives after the death: the open dialog takes it.
            let goldshire = SurvivalReleasePlace::StartPoint {
                name: "Goldshire".into(),
            };
            flow.set_release_text(Some(survival_release_text(&goldshire)));
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            let results = draw_and_accept(
                &mut stack,
                skin,
                "You have died. Release to Goldshire?",
                "Release Spirit",
            );
            assert_eq!(flow.popup_results(&results), Some(DeathRequest::Release));

            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.set_release_text(Some(survival_release_text(&SurvivalReleasePlace::Bed)));
            flow.receive(update(DeathStateSnapshot::Dead));
            flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
            draw_and_accept(
                &mut stack,
                skin,
                "You have died. Release to your bed?",
                "Release Spirit",
            );
        }
    }

    #[test]
    fn deathstate_ghost_corpse_range_recovery_both_skins() {
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Ghost));
            assert!(flow.is_ghost());
            flow.sync_popups(&mut stack, Some(&at(100.0)), 60);
            assert!(!stack.is_open());
            flow.sync_popups(&mut stack, Some(&at(15.0)), 60);
            assert!(stack.contains("RECOVER_CORPSE"));
            let results = draw_and_accept(&mut stack, skin, "Resurrect now?", "Accept");
            assert_eq!(flow.popup_results(&results), Some(DeathRequest::Corpse));
            flow.receive(update(DeathStateSnapshot::Alive));
            flow.sync_popups(&mut stack, Some(&at(15.0)), 60);
            assert!(!flow.is_ghost());
            assert!(!stack.is_open());
        }
    }
    #[test]
    fn deathstate_corpse_marker_and_edge_arrow_both_skins() {
        use crate::corpse_markers::corpse_minimap_blips;
        use crate::minimap::{
            BlipKind, MinimapClusterState, cluster_style, minimap_cluster_screen,
        };
        use game_engine_core::minimap_data::MinimapView;
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let style = cluster_style(skin);
            let stashes = Default::default();
            let project = |flow: &DeathFlow, view: &MinimapView, map| {
                corpse_minimap_blips(flow, &stashes, view, map, style.map_size)
            };
            let mut flow = DeathFlow::default();
            let view = MinimapView::new([12.0, -7.0], 0).masked(style.mask);
            flow.receive(update(DeathStateSnapshot::Dead));
            assert!(project(&flow, &view, 0).is_empty());
            flow.receive(update(DeathStateSnapshot::Ghost));
            let marker = project(&flow, &view, 0).pop().expect("own corpse marker");
            assert_eq!(marker.offset, [0.0, 0.0]);
            assert_eq!(marker.kind, BlipKind::Corpse { edge: false });
            let distant = MinimapView::new([-2000.0, -7.0], 0).masked(style.mask);
            let edge = project(&flow, &distant, 0)
                .pop()
                .expect("off-map corpse arrow");
            assert_eq!(edge.kind, BlipKind::Corpse { edge: true });
            let header = if skin == ActiveSkin::Forever {
                22.0
            } else {
                0.0
            };
            let north_edge = 0.5 - (10.0 + header) / style.map_size;
            assert!((edge.offset[1] + north_edge).abs() < 0.00001);
            assert!(project(&flow, &view, 1).is_empty(), "wrong map");
            let mut shared = SharedContext::new();
            let state = MinimapClusterState {
                blips: vec![edge],
                ..Default::default()
            };
            shared.insert(skin);
            shared.insert(state.clone());
            let mut registry = FrameRegistry::new(1920.0, 1080.0);
            let mut screen = Screen::new(minimap_cluster_screen);
            screen.sync(&shared, &mut registry);
            crate::minimap::apply_minimap_postsetup(&state, &mut registry);
            let frame = registry
                .get(
                    registry
                        .get_by_name("MinimapCorpse0")
                        .expect("visible corpse arrow"),
                )
                .unwrap();
            let Some(ui_toolkit::frame::WidgetData::Texture(texture)) = frame.widget_data.as_ref()
            else {
                panic!("corpse arrow texture");
            };
            assert_eq!(
                texture.source,
                ui_toolkit::widgets::texture::TextureSource::FileDataId(
                    crate::minimap::CORPSE_ARROW_FDID
                )
            );
            assert_eq!(texture.rotation, 0.0, "north-pointing edge arrow");
            assert!(
                crate::minimap::minimap_texture_fdids(&state, skin)
                    .contains(&crate::minimap::CORPSE_ARROW_FDID)
            );
            // The same marker frame changes from a directional arrow to the map's
            // gravestone when the player returns within range.
            let near = MinimapClusterState {
                blips: vec![marker],
                ..Default::default()
            };
            shared.insert(near.clone());
            screen.sync(&shared, &mut registry);
            crate::minimap::apply_minimap_postsetup(&near, &mut registry);
            let frame = registry
                .get(registry.get_by_name("MinimapCorpse0").unwrap())
                .unwrap();
            let Some(ui_toolkit::frame::WidgetData::Texture(texture)) = frame.widget_data.as_ref()
            else {
                panic!("in-range corpse texture");
            };
            assert_eq!(
                texture.source,
                ui_toolkit::widgets::texture::TextureSource::FileDataId(136_441)
            );
            assert_eq!(texture.rotation, 0.0);
            assert!(crate::minimap::minimap_texture_fdids(&near, skin).contains(&136_441));
            let rotated = MinimapView::new([112.0, -7.0], 0)
                .masked(style.mask)
                .rotated(std::f32::consts::FRAC_PI_2);
            let marker = project(&flow, &rotated, 0).pop().unwrap();
            assert_eq!(marker.kind, BlipKind::Corpse { edge: false });
            assert!((marker.offset[0] - 100.0 / rotated.diameter).abs() < 0.00001);
            assert!(marker.offset[1].abs() < 0.00001);
            flow.receive(update(DeathStateSnapshot::Alive));
            assert!(project(&flow, &view, 0).is_empty());
        }
    }

    #[test]
    fn deathstate_wrong_map_and_leaving_range_hide_stale_corpse() {
        let mut flow = DeathFlow::default();
        let mut stack = PopupStack::default();
        flow.receive(update(DeathStateSnapshot::Ghost));
        flow.sync_popups(&mut stack, Some(&at(15.0)), 60);
        let old_popup = stack.visible()[0].clone();
        let mut wrong_map = at(15.0);
        wrong_map.map_id = 1;
        flow.sync_popups(&mut stack, Some(&wrong_map), 60);
        assert!(!stack.is_open());
        assert_eq!(
            flow.popup_results(&[PopupResult {
                id: old_popup.id,
                key: old_popup.spec.key,
                outcome: crate::popup::PopupOutcome::Accepted
            }]),
            None
        );
        flow.sync_popups(&mut stack, Some(&at(15.0)), 60);
        assert!(stack.contains(CORPSE_POPUP));
        flow.sync_popups(&mut stack, Some(&at(100.0)), 60);
        assert!(!stack.is_open());
    }

    #[test]
    fn deathstate_refusal_preserves_snapshot_and_unlocks_retry() {
        let mut flow = DeathFlow::default();
        let mut stack = PopupStack::default();
        flow.receive(update(DeathStateSnapshot::Dead));
        flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
        stack.accept_top();
        assert_eq!(
            flow.popup_results(&stack.drain_results()),
            Some(DeathRequest::Release)
        );
        let error = flow.receive(DeathStateUpdate {
            snapshot: None,
            message: None,
            error: Some("unable to release spirit here".into()),
        });
        assert_eq!(error.as_deref(), Some("unable to release spirit here"));
        flow.sync_popups(&mut stack, Some(&at(12.0)), 60);
        assert!(stack.contains(DEATH_POPUP));
        stack.accept_top();
        assert_eq!(
            flow.popup_results(&stack.drain_results()),
            Some(DeathRequest::Release)
        );
    }

    #[test]
    fn deathstate_healer_cancel_reopen_and_range() {
        let mut flow = DeathFlow::default();
        let mut stack = PopupStack::default();
        flow.receive(update(DeathStateSnapshot::Ghost));
        assert!(!flow.request_spirit_healer(&at(100.0)));
        let mut other_map = at(203.0);
        other_map.map_id = 1;
        assert!(!flow.request_spirit_healer(&other_map));
        assert!(flow.request_spirit_healer(&at(203.0)));
        flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
        stack.cancel_top();
        assert_eq!(flow.popup_results(&stack.drain_results()), None);
        flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
        assert!(!stack.is_open());
        assert!(flow.request_spirit_healer(&at(203.0)));
        flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
        assert!(stack.contains(HEALER_POPUP));
        flow.sync_popups(&mut stack, Some(&at(100.0)), 60);
        assert!(!stack.is_open(), "moving away closes confirmation");
    }

    #[test]
    fn deathstate_healer_requires_interaction() {
        let mut flow = DeathFlow::default();
        let mut stack = PopupStack::default();
        flow.receive(update(DeathStateSnapshot::Ghost));
        flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
        assert!(
            !stack.is_open(),
            "Retail healer confirmation starts on interaction, not release"
        );
    }

    #[test]
    fn deathstate_spirit_healer_accept_both_skins() {
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            let mut flow = DeathFlow::default();
            let mut stack = PopupStack::default();
            flow.receive(update(DeathStateSnapshot::Ghost));
            flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
            assert!(flow.request_spirit_healer(&at(203.0)));
            flow.sync_popups(&mut stack, Some(&at(203.0)), 60);
            assert!(stack.contains("XP_LOSS"));
            let text = stack.visible()[0].spec.text.clone();
            let results = draw_and_accept(&mut stack, skin, &text, "Accept");
            assert_eq!(
                flow.popup_results(&results),
                Some(DeathRequest::SpiritHealer)
            );
        }
    }
}
