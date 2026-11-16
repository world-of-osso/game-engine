//! The TalkingHead frame (ui-model `talking_head`) with the speaker's model playing its talk
//! animation, and the survival horde warnings that use it (game-server
//! docs/specs/survival-mode.md sections 9 and 19): a horde's radio report plays as a talking
//! head; the moans of a horde within earshot are a boss emote, a chat line and the zombie
//! moan; a horde's end is a system line and closes its report. The radio's world event
//! forecasts and reports (section 10 "World events") play the same way.

use std::collections::HashMap;

use game_engine_core::survival_sounds::HORDE_MOAN;
use game_engine_session::SessionScreen;
use game_engine_ui_model::chat_frame::add_system_line;
use game_engine_ui_model::survival_horde::{HORDE_ENDED_TEXT, nearby_emote, radio_line};
use game_engine_ui_model::survival_story::radio_line as story_radio_line;
use game_engine_ui_model::survival_world_events::forecast_line;
use game_engine_ui_model::talking_head::TalkingHeadLine;
use game_engine_ui_model::talking_head::{
    CLOSE_ACTION, FRAME_CLICK_ACTION, MODEL_FRAME, TalkingHead, TalkingHeadView,
};
use godot::classes::control::{LayoutPreset, MouseFilter};
use godot::classes::sub_viewport::UpdateMode;
use godot::classes::texture_rect::{ExpandMode, StretchMode};
use godot::classes::{Camera3D, Control, DirectionalLight3D, Node3D, SubViewport, TextureRect};
use godot::prelude::*;
use shared::components::EquipmentAppearance;
use shared::protocol::{
    ChatMessage, ChatType, HordeEnded, HordeNearby, HordeWarning, SurvivalRadio,
    WorldEventForecast,
};

use crate::GameClient;
use crate::animation::WowAnimationPlayer;
use crate::frame_error::FrameError;
use crate::ui::RegistryUi;
use crate::world::WorldUnits;
use crate::world_models::UnitAppearance;

/// `Emotes.db2` 1 `ONESHOT_TALK(DNR)`: AnimID 60 (EmoteTalk), looped while the line plays
/// (`TalkingHeadFrameModelMixin:SetupAnimations` loops the line's animation); a model
/// without it plays its `AnimationData` fallback (60 falls back to Stand).
const ANIM_EMOTE_TALK: u16 = 60;
/// Stand: the model's idle once the line closes (`IdleAnim`).
const ANIM_STAND: u16 = 0;

/// What the talking head does on a session screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Play,
    /// Keep the line, hidden and not advancing.
    Hold,
    Clear,
}

/// A line plays in the world; leaving the world drops it. One that comes while the world
/// loads, or just before (a survival report sent as the survivor spawns can beat the
/// world entry response), waits for it.
fn stage(screen: SessionScreen, was_in_world: bool) -> Stage {
    match screen {
        SessionScreen::InWorld => Stage::Play,
        SessionScreen::Loading => Stage::Hold,
        _ if was_in_world => Stage::Clear,
        _ => Stage::Hold,
    }
}

#[derive(Default)]
pub(crate) struct TalkingHeadHud {
    pub head: TalkingHead,
    pub ui: Option<Gd<RegistryUi>>,
    speaker: SpeakerModel,
    /// The horde whose radio report is playing.
    horde: Option<u32>,
    /// The session was in the world (or loading it) on the last update.
    in_world: bool,
}

/// The speaker's model drawn into `MainFrame.Model`.
#[derive(Default)]
struct SpeakerModel {
    scene: Option<SpeakerScene>,
    /// The display the shown model was built from.
    shown: Option<u32>,
    /// A detached model request still loading, and its display.
    pending: Option<(u64, u32)>,
    /// The talking head is closing: the model stands.
    standing: bool,
}

struct SpeakerScene {
    host: InstanceId,
    view: Gd<TextureRect>,
    viewport: Gd<SubViewport>,
    root: Gd<Node3D>,
    camera: Gd<Camera3D>,
    model: Option<Gd<Node3D>>,
}

impl SpeakerModel {
    fn clear(&mut self, world: &mut WorldUnits) {
        if let Some((id, _)) = self.pending.take() {
            world.cancel_detached_visual(id);
        }
        if let Some(scene) = self.scene.take()
            && scene.view.is_instance_valid()
        {
            scene.view.free();
        }
        self.shown = None;
        self.standing = false;
    }

    /// Show display `display` in `host` talking, or standing once `closing`.
    fn sync(
        &mut self,
        world: &mut WorldUnits,
        host: Gd<Control>,
        display: u32,
        closing: bool,
    ) -> Result<(), String> {
        let scene = self.scene_in(host);
        scene.fit_viewport();
        let current = self.pending.map(|(_, display)| display).or(self.shown);
        if current != Some(display) {
            if let Some((id, _)) = self.pending.take() {
                world.cancel_detached_visual(id);
            }
            let appearance = UnitAppearance::Creature {
                display_id: display,
                items: EquipmentAppearance::default(),
            };
            self.pending = Some((world.request_detached_visual(&appearance), display));
        }
        self.attach_loaded(world)?;
        if closing && !self.standing {
            self.standing = true;
            self.play(ANIM_STAND, world.animation_fallbacks())?;
        }
        Ok(())
    }

    fn scene_in(&mut self, host: Gd<Control>) -> &mut SpeakerScene {
        let current = self.scene.as_ref().is_some_and(|scene| {
            scene.host == host.instance_id() && scene.view.is_instance_valid()
        });
        if !current {
            if let Some(stale) = self.scene.take()
                && stale.view.is_instance_valid()
            {
                stale.view.free();
            }
            self.shown = None;
            self.scene = Some(SpeakerScene::new(host));
        }
        self.scene.as_mut().expect("scene made above")
    }

    fn attach_loaded(&mut self, world: &mut WorldUnits) -> Result<(), String> {
        let Some((id, display)) = self.pending else {
            return Ok(());
        };
        let Some(loaded) = world.take_detached_visual(id) else {
            return Ok(());
        };
        self.pending = None;
        // Shown even when it fails, so a broken model is reported once, not re-requested.
        self.shown = Some(display);
        self.standing = false;
        let scene = self.scene.as_mut().expect("synced scene");
        scene.remove_model();
        let model = loaded?;
        scene.root.add_child(&model);
        scene.model = Some(model.clone());
        if let Err(error) = crate::unit_portraits::frame_portrait(&mut scene.camera, &model) {
            scene.remove_model();
            return Err(format!("talking head display {display}: {error}"));
        }
        let rays = -scene.camera.get_global_basis().col_c();
        crate::character_frame::preview::bind_preview_light(&model, rays);
        self.play(ANIM_EMOTE_TALK, world.animation_fallbacks())
    }

    /// Loop clip `id` on the shown model, or the first clip of its fallback chain it has.
    fn play(&mut self, id: u16, fallbacks: &HashMap<u16, u16>) -> Result<(), String> {
        let Some(model) = self.scene.as_ref().and_then(|scene| scene.model.as_ref()) else {
            return Ok(());
        };
        for node in model
            .find_children_ex("*")
            .type_("WowAnimationPlayer")
            .owned(false)
            .done()
            .iter_shared()
        {
            node.cast::<WowAnimationPlayer>()
                .bind_mut()
                .play_plain_clip(id, true, fallbacks)?;
        }
        Ok(())
    }

    /// The scene renders only while the frame shows.
    fn set_rendering(&mut self, rendering: bool) {
        if let Some(scene) = self.scene.as_mut() {
            let mode = if rendering {
                UpdateMode::ALWAYS
            } else {
                UpdateMode::DISABLED
            };
            if scene.viewport.get_update_mode() != mode {
                scene.viewport.set_update_mode(mode);
            }
        }
    }
}

impl SpeakerScene {
    /// A transparent own-world viewport (the `PortraitBg` shows behind the model) with
    /// the portrait camera and its light, filling `host`.
    fn new(mut host: Gd<Control>) -> Self {
        let mut viewport = SubViewport::new_alloc();
        viewport.set_name("TalkingHeadViewport");
        viewport.set_use_own_world_3d(true);
        viewport.set_transparent_background(true);
        viewport.set_update_mode(UpdateMode::ALWAYS);
        let mut root = Node3D::new_alloc();
        root.set_name("TalkingHeadSceneRoot");
        let mut camera = Camera3D::new_alloc();
        camera.set_name("TalkingHeadCamera");
        // m2.gdshader lights opaque batches inside a directional light pass.
        let mut light = DirectionalLight3D::new_alloc();
        light.set_name("TalkingHeadLight");
        root.add_child(&camera);
        root.add_child(&light);
        viewport.add_child(&root);
        let mut view = TextureRect::new_alloc();
        view.set_name("TalkingHeadModelView");
        view.set_mouse_filter(MouseFilter::IGNORE);
        view.set_expand_mode(ExpandMode::IGNORE_SIZE);
        view.set_stretch_mode(StretchMode::SCALE);
        view.add_child(&viewport);
        host.add_child(&view);
        view.set_anchors_and_offsets_preset(LayoutPreset::FULL_RECT);
        view.set_texture(&viewport.get_texture().expect("SubViewport has a texture"));
        Self {
            host: host.instance_id(),
            view,
            viewport,
            root,
            camera,
            model: None,
        }
    }

    /// Render at the model frame's pixel size.
    fn fit_viewport(&mut self) {
        let size = self.view.get_global_rect().size;
        let size = Vector2i::new(
            size.x.round().max(1.0) as i32,
            size.y.round().max(1.0) as i32,
        );
        if self.viewport.get_size() != size {
            self.viewport.set_size(size);
        }
    }

    fn remove_model(&mut self) {
        if let Some(model) = self.model.take() {
            model.free();
        }
    }
}

impl GameClient {
    /// A horde's radio report plays in the TalkingHead frame.
    pub(crate) fn receive_horde_warning(&mut self, warning: &HordeWarning) {
        self.talking_head.head.play(radio_line(warning));
        self.talking_head.horde = Some(warning.horde_id);
    }

    /// A world event's radio forecast plays in the TalkingHead frame.
    pub(crate) fn receive_world_event_forecast(&mut self, forecast: &WorldEventForecast) {
        self.play_radio(forecast_line(forecast));
    }

    /// A story line uses the same Retail TalkingHead frame, without owning the horde's
    /// close message.
    pub(crate) fn receive_survival_radio(&mut self, radio: &SurvivalRadio) {
        self.play_radio(story_radio_line(radio));
    }

    /// A radio report other than a horde's plays in the TalkingHead frame in place of any
    /// horde report.
    pub(crate) fn play_radio(&mut self, line: TalkingHeadLine) {
        self.talking_head.head.play(line);
        self.talking_head.horde = None;
    }

    /// The moans of a horde within earshot: a boss emote and its chat line, and the moan.
    pub(crate) fn receive_horde_nearby(&mut self, nearby: &HordeNearby) -> Result<(), String> {
        self.receive_chat(&ChatMessage {
            sender: String::new(),
            content: nearby_emote(nearby),
            channel: ChatType::RaidBossEmote(0),
        });
        self.play_world_sound_kit(&HORDE_MOAN)
    }

    /// A horde dispersed or died: a system line, and its report closes.
    pub(crate) fn receive_horde_ended(&mut self, ended: HordeEnded) {
        add_system_line(&mut self.chat.model.log, HORDE_ENDED_TEXT);
        if self.talking_head.horde == Some(ended.horde_id) {
            self.talking_head.head.close();
            self.talking_head.horde = None;
        }
    }

    /// Per frame: advance the line, close it on its button or a right click, and draw the
    /// frame and its speaker while it plays.
    pub(crate) fn update_talking_head(&mut self, delta: f32) -> Result<(), FrameError> {
        let playing = self.follow_talking_head_stage(delta)?;
        let view = self.talking_head_view(playing);
        if view.shown && self.talking_head.ui.is_none() {
            self.attach_talking_head(view.clone())?;
        }
        let Some(mut ui) = self.talking_head.ui.clone() else {
            return Ok(());
        };
        let shown = view.shown;
        ui.bind_mut().set_state(view)?;
        self.sync_talking_head_speaker(&ui, playing, shown)?;
        if playing && !shown {
            self.talking_head.horde = None;
        }
        Ok(())
    }

    /// Follow the session screen: true while the line plays (advancing, taking clicks).
    fn follow_talking_head_stage(&mut self, delta: f32) -> Result<bool, FrameError> {
        let screen = self.account.session.screen;
        let stage = stage(screen, self.talking_head.in_world);
        self.talking_head.in_world =
            matches!(screen, SessionScreen::InWorld | SessionScreen::Loading);
        match stage {
            Stage::Play => {
                self.talking_head.head.advance(delta);
                self.receive_talking_head_clicks()?;
            }
            Stage::Hold => {}
            Stage::Clear => self.clear_talking_head(),
        }
        Ok(stage == Stage::Play)
    }

    /// The frame as drawn: hidden while its line waits for the world.
    fn talking_head_view(&self, playing: bool) -> TalkingHeadView {
        let extra_action_bars = self.client_options.hud.extra_action_bars;
        let mut view = if playing {
            self.talking_head.head.view(extra_action_bars)
        } else {
            TalkingHead::default().view(extra_action_bars)
        };
        view.docked_below = self.survival_needs_dock();
        view
    }

    /// The speaker's model in the shown frame; its scene stops rendering once it hides.
    fn sync_talking_head_speaker(
        &mut self,
        ui: &Gd<RegistryUi>,
        playing: bool,
        shown: bool,
    ) -> Result<(), FrameError> {
        let head = &self.talking_head.head;
        let line = head
            .line()
            .filter(|_| playing)
            .map(|line| (line.display_id, head.is_closing()));
        let host = ui.bind().frame_control(MODEL_FRAME);
        let speaker = &mut self.talking_head.speaker;
        match (line, host) {
            (Some((display, closing)), Some(host)) => {
                speaker.set_rendering(true);
                speaker
                    .sync(&mut self.world, host, display, closing)
                    .map_err(FrameError::from)?;
            }
            _ if !shown => speaker.set_rendering(false),
            _ => {}
        }
        Ok(())
    }

    fn receive_talking_head_clicks(&mut self) -> Result<(), FrameError> {
        let Some(mut ui) = self.talking_head.ui.clone() else {
            return Ok(());
        };
        loop {
            let action = ui.bind_mut().pop_action().to_string();
            if action.is_empty() {
                break;
            }
            if action == CLOSE_ACTION {
                self.talking_head.head.close_immediately();
            }
        }
        while let Some((action, right, _)) = ui.bind_mut().pop_alt_click() {
            if right && action == FRAME_CLICK_ACTION {
                self.talking_head.head.close_immediately();
            }
        }
        Ok(())
    }

    fn attach_talking_head(&mut self, view: TalkingHeadView) -> Result<(), FrameError> {
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("TalkingHeadUI");
        self.base_mut().add_child(&ui);
        let shown = ui.bind_mut().show_talking_head(view);
        if let Err(error) = shown {
            ui.free();
            return Err(error.into());
        }
        self.talking_head.ui = Some(ui);
        Ok(())
    }

    /// Leaving the world drops the line and the speaker's model.
    fn clear_talking_head(&mut self) {
        self.talking_head.head.close_immediately();
        self.talking_head.speaker.clear(&mut self.world);
        self.talking_head.horde = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_plays_in_the_world_waits_while_it_loads_and_ends_on_leaving_it() {
        for was_in_world in [false, true] {
            assert_eq!(stage(SessionScreen::InWorld, was_in_world), Stage::Play);
            assert_eq!(stage(SessionScreen::Loading, was_in_world), Stage::Hold);
        }
        for screen in [
            SessionScreen::Login,
            SessionScreen::CharacterSelect,
            SessionScreen::CharacterCreate,
            SessionScreen::GameMenu,
        ] {
            assert_eq!(stage(screen, true), Stage::Clear, "leaving for {screen:?}");
            // A report that beats the world entry response waits for the world.
            assert_eq!(
                stage(screen, false),
                Stage::Hold,
                "before entering from {screen:?}"
            );
        }
    }
}
