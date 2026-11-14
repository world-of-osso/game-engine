//! Native Collections journal lifecycle and one toy use path for tiles and bars.
use crate::frame_error::SessionError;
use crate::{GameClient, frame_error::FrameError, ui::RegistryUi};
use game_engine_session::SessionScreen;
use game_engine_ui_collections::toybox::{self as model, ToyAction, ToyBox};
use game_engine_ui_collections::toybox_component::{ToyBoxView, toybox_screen};
use game_engine_ui_model::merchant::Click;
use godot::prelude::*;

pub(crate) struct ToyDrag {
    pub owner: i64,
    pub origin: Vector2,
    pub action: ToyAction,
    pub icon_fdid: u32,
}
#[derive(Default)]
pub(crate) struct ToyJournal {
    pub model: ToyBox,
    pub ui: Option<Gd<RegistryUi>>,
    pub drag: Option<ToyDrag>,
}
impl GameClient {
    pub(super) fn toybox_pointer(&mut self, event: &Gd<godot::classes::InputEvent>) -> bool {
        let Ok(button) = event
            .clone()
            .try_cast::<godot::classes::InputEventMouseButton>()
        else {
            return false;
        };
        let delta = match button.get_button_index() {
            godot::global::MouseButton::WHEEL_UP => -1,
            godot::global::MouseButton::WHEEL_DOWN => 1,
            _ => return false,
        };
        let Some(rect) = self
            .toybox
            .ui
            .as_ref()
            .and_then(|ui| ui.bind().frame_viewport_rect("CollectionsJournal"))
        else {
            return false;
        };
        let bounds = Rect2::new(
            Vector2::new(rect[0], rect[1]),
            Vector2::new(rect[2], rect[3]),
        );
        if !bounds.contains_point(button.get_position()) {
            return false;
        }
        if button.is_pressed() {
            self.toybox.model.turn_page(delta);
        }
        true
    }

    pub(super) fn toggle_toybox(&mut self) -> Result<(), String> {
        if self.toybox.model.open {
            self.close_toybox();
        } else {
            self.close_mount_journal();
            self.close_pet_journal();
            self.toybox.model.open = true;
            self.sync_toybox()?;
        }
        Ok(())
    }
    pub(super) fn close_toybox(&mut self) {
        self.toybox.model.open = false;
        self.toybox.drag = None;
        if let Some(ui) = self.toybox.ui.take() {
            ui.free();
        }
    }
    pub(super) fn use_toy(&mut self, item_id: u32) -> Result<(), SessionError> {
        let available = self.toybox.model.toy(item_id).is_some_and(model::can_use);
        if !available {
            let reason = self
                .toybox
                .model
                .toy(item_id)
                .and_then(|toy| toy.unavailable_reason.clone())
                .unwrap_or_else(|| "You have not collected this toy.".into());
            self.toybox.model.error = Some(reason);
            return Ok(());
        }
        self.toybox.model.acknowledge(item_id);
        self.toybox.model.error = None;
        self.cancel_ground_target();
        let spell_id = self.toybox.model.toy(item_id).and_then(|toy| toy.spell_id);
        if let Some(spell_id) = spell_id
            && self.begin_ground_toy(item_id, spell_id)
        {
            return Ok(());
        }
        self.send_toy_activation(item_id, None)
    }

    pub(crate) fn send_toy_activation(
        &mut self,
        item_id: u32,
        destination: Option<[f32; 3]>,
    ) -> Result<(), SessionError> {
        let requires_witness = self
            .toybox
            .model
            .toy(item_id)
            .is_some_and(|toy| toy.requires_target_witness);
        let witness = if requires_witness {
            match self.cast_witness(self.targeting_target()) {
                Ok(ray) => ray,
                Err(error) => {
                    self.toybox.model.error = Some(error.clone());
                    crate::frame_error::report_once(&error);
                    return Ok(());
                }
            }
        } else {
            None
        };
        self.account.send_use_toy(shared::protocol::UseToy {
            item_id,
            destination,
            witness,
        })
    }

    pub(super) fn receive_toy_result(
        &mut self,
        result: shared::protocol::ToyResult,
    ) -> Result<(), String> {
        if let Some(error) = result.error {
            self.toybox.model.error = Some(error.clone());
            self.add_world_error(&error)?;
        }
        Ok(())
    }
    pub(super) fn update_toybox(&mut self, delta: f32) -> Result<(), FrameError> {
        self.toybox.model.cooldowns.tick(delta);
        if self.account.session.screen != SessionScreen::InWorld {
            self.close_toybox();
            return Ok(());
        }
        if !self.toybox.model.open {
            return Ok(());
        }
        self.poll_toybox_search()?;
        self.acknowledge_hovered_toy();
        self.sync_toybox()?;
        Ok(())
    }

    fn acknowledge_hovered_toy(&mut self) {
        if let Some(ui) = &self.toybox.ui {
            let index = ui.bind().hovered_button().and_then(|(name, _)| {
                name.strip_prefix("ToySpellButton")?
                    .parse::<usize>()
                    .ok()?
                    .checked_sub(1)
            });
            let hovered = index.and_then(|index| {
                self.toybox
                    .model
                    .page_items()
                    .get(index)
                    .map(|toy| toy.item_id)
            });
            self.toybox.model.hovered = hovered;
            if let Some(id) = hovered {
                self.toybox.model.acknowledge(id);
            }
        }
    }
    fn poll_toybox_search(&mut self) -> Result<(), String> {
        let Some(ui) = &mut self.toybox.ui else {
            return Ok(());
        };
        let mut host = ui.bind_mut();
        let error = host.sync_input();
        if !error.is_empty() {
            return Err(error.to_string());
        }
        let search = host.frame_text(model::SEARCH_FIELD.into()).to_string();
        if self.toybox.model.filters.search != search {
            self.toybox.model.filters.search = search;
            self.toybox.model.page = 0;
        }
        Ok(())
    }
    fn sync_toybox(&mut self) -> Result<(), String> {
        let size = self
            .base()
            .get_viewport()
            .ok_or("Toy Box has no viewport")?
            .get_visible_rect()
            .size;
        let scale = self.effective_ui_scale();
        let view = ToyBoxView {
            model: self.toybox.model.clone(),
            viewport: [size.x / scale, size.y / scale],
        };
        self.cache_toybox_textures(&view);
        self.mount_toybox(&view)?;
        let host = self.toybox.ui.as_mut().ok_or("Toy Box UI missing")?;
        host.bind_mut().set_ui_scale(scale)?;
        let mut host = host.bind_mut();
        host.set_state(view)?;
        for (index, toy) in self.toybox.model.page_items().into_iter().enumerate() {
            let fraction = toy
                .spell_id
                .map_or(0.0, |spell| self.toybox.model.cooldowns.fraction(spell));
            host.update_cooldown_swipe(
                &format!("ToySpellButton{}Cooldown", index + 1),
                fraction,
                0.8,
            )?;
        }
        Ok(())
    }
    fn cache_toybox_textures(&mut self, view: &ToyBoxView) {
        for fdid in crate::quests::screen_texture_fdids(view.clone(), toybox_screen) {
            self.drawable_fdid(fdid);
        }
    }

    fn mount_toybox(&mut self, view: &ToyBoxView) -> Result<(), String> {
        if self.toybox.ui.is_some() {
            return Ok(());
        }
        let mut ui = RegistryUi::new_alloc();
        ui.set_name("CollectionsJournalUI");
        ui.bind_mut().set_canvas_layer_base(6);
        self.base_mut().add_child(&ui);
        let mounted = ui.bind_mut().show_toybox(view.clone());
        if let Err(error) = mounted {
            ui.free();
            return Err(error);
        }
        self.toybox.ui = Some(ui);
        Ok(())
    }

    pub(crate) fn toybox_cursor_press(
        &mut self,
        owner: i64,
        action: &str,
        click: Click,
        at: Option<Vector2>,
    ) -> Result<bool, FrameError> {
        if !self
            .toybox
            .ui
            .as_ref()
            .is_some_and(|ui| ui.instance_id().to_i64() == owner)
        {
            return Ok(false);
        }
        if let Some(id) = action
            .strip_prefix(model::USE_PREFIX)
            .and_then(|raw| raw.parse().ok())
        {
            self.press_toy(owner, id, click, at)?;
        } else {
            self.apply_toybox_action(action)?;
        }
        Ok(true)
    }
    fn press_toy(
        &mut self,
        owner: i64,
        item_id: u32,
        click: Click,
        at: Option<Vector2>,
    ) -> Result<(), FrameError> {
        if click.right {
            self.open_toy_context(item_id)?;
        } else if let (Some(origin), Some(action)) = (at, self.toybox.model.pickup(item_id)) {
            let fdid = self
                .toybox
                .model
                .toy(item_id)
                .map_or(0, |toy| toy.icon_file_data_id);
            let icon_fdid = self.drawable_fdid(fdid);
            self.toybox.drag = Some(ToyDrag {
                owner,
                origin,
                action,
                icon_fdid,
            });
        } else {
            self.use_toy(item_id)?;
        }
        Ok(())
    }
    fn open_toy_context(&mut self, item_id: u32) -> Result<(), FrameError> {
        let Some(toy) = self.toybox.model.pickup(item_id) else {
            self.toybox.model.context = None;
            return Ok(());
        };
        let ui = self.toybox.ui.as_ref().ok_or("Toy Box input UI missing")?;
        let at = ui
            .bind()
            .read_cursor_relative_to_frame("CollectionsJournal")?;
        self.toybox.model.context = Some((toy.item_id, at));
        Ok(())
    }

    fn apply_toybox_action(&mut self, action: &str) -> Result<(), FrameError> {
        match action {
            model::CLOSE | "collections:close" => self.close_toybox(),
            "collections:pets" => {
                self.close_toybox();
                self.toggle_pet_journal();
            }
            "collections:toys" => {}
            "collections:mounts" => {
                self.close_toybox();
                self.toggle_mount_journal();
            }
            "toy_filters" => {
                self.toybox.model.filters_open = !self.toybox.model.filters_open;
                self.toybox.model.filter_submenu = None;
            }
            "toy_page:prev" => self.toybox.model.turn_page(-1),
            "toy_page:next" => self.toybox.model.turn_page(1),
            "toy_search:clear" => {
                self.toybox.model.filters.search.clear();
                self.toybox.model.page = 0;
                if let Some(control) = self
                    .toybox
                    .ui
                    .as_ref()
                    .and_then(|ui| ui.bind().frame_control(model::SEARCH_FIELD))
                {
                    let mut editor = control
                        .try_cast::<godot::classes::LineEdit>()
                        .map_err(|_| "Toy Box search is not a LineEdit")?;
                    editor.clear();
                }
            }
            _ => {
                if let Some(id) = action
                    .strip_prefix(model::FAVOURITE_PREFIX)
                    .and_then(|raw| raw.parse::<u32>().ok())
                {
                    if let Some(toy) = self.toybox.model.toy(id) {
                        self.account.send_toy_favourite(id, !toy.favourite)?;
                    }
                    self.toybox.model.context = None;
                } else if !self.toybox.model.apply_filter_action(action) {
                    return Err(format!("Unknown Toy Box action {action}").into());
                }
            }
        }
        Ok(())
    }
    pub(crate) fn finish_toy_drag(
        &mut self,
        owner: i64,
        at: Vector2,
        physical_at: Vector2,
    ) -> Result<bool, FrameError> {
        let Some(drag) = self.toybox.drag.as_ref().filter(|drag| drag.owner == owner) else {
            return Ok(false);
        };
        let item_id = drag.action.item_id;
        let distance = drag.origin.distance_to(at);
        if distance < 4.0 {
            self.toybox.drag = None;
            self.use_toy(item_id)?;
        } else {
            if let Some(action) = self.ui_hit_at(physical_at)?.and_then(|hit| hit.action) {
                self.assign_cursor_to_action_button(&action)?;
            }
            self.toybox.drag = None;
        }
        Ok(true)
    }
}
