//! Floating damage labels and their animation.

use crate::rebuild_guard::{Rebuild, ThemeOverrides};
use crate::{GameClient, combat_text, replicated::UnitFields};
use game_engine_core::combat_text_options::CombatTextOptions;
use godot::classes::{
    Camera3D, CanvasLayer, FontFile, Label, Label3D, base_material_3d::BillboardMode,
};
use godot::prelude::*;
use shared::protocol::{CombatLogEvent, CombatLogKind};
use ui_toolkit::widgets::font_string::GameFont;

use combat_text::{
    Attacker, FloatText, Slot,
    incoming::{Message, Motion},
};

fn sample_incoming_stagger(message: &Message) -> f32 {
    if message.stagger {
        (godot::global::randi() as i32).rem_euclid(combat_text::incoming::STAGGER_STEP_COUNT) as f32
            + combat_text::incoming::STAGGER_START as f32
    } else {
        0.0
    }
}

pub(super) struct SelfFloatingText {
    label: Gd<Label>,
    shadow: Gd<Label>,
    motion: Motion,
    base_height: f32,
    age: f32,
}

impl SelfFloatingText {
    fn advance(&mut self, delta: f32, viewport: Vector2) -> bool {
        self.age += delta;
        let labels_are_valid = self.label.is_instance_valid() && self.shadow.is_instance_valid();
        if !labels_are_valid || self.age >= combat_text::incoming::SCROLL_SECONDS {
            self.free_labels();
            return false;
        }
        self.update_display(viewport);
        true
    }

    fn free_labels(&self) {
        if self.label.is_instance_valid() {
            self.label.clone().queue_free();
        }
        if self.shadow.is_instance_valid() {
            self.shadow.clone().queue_free();
        }
    }

    fn update_display(&mut self, viewport: Vector2) {
        self.motion.viewport = [viewport.x, viewport.y];
        let frame = self.motion.frame(self.age);
        let size = self.label.get_size();
        let scale = frame.height / self.base_height;
        let left = frame.position[0] - size.x * scale * 0.5;
        let origin = Vector2::new(left, frame.position[1]);
        self.label.set_position(origin);
        self.label.set_scale(Vector2::new(scale, scale));
        self.shadow.set_position(origin + Vector2::ONE);
        self.shadow.set_scale(Vector2::new(scale, scale));
        set_label_alpha(&mut self.label, frame.alpha);
        set_label_alpha(&mut self.shadow, frame.alpha);
    }
}

fn set_label_alpha(label: &mut Gd<Label>, alpha: f32) {
    let mut color = label.get_modulate();
    color.a = alpha;
    label.set_modulate(color);
}

#[derive(Clone, Copy)]
struct WorldTextView {
    camera: Transform3D,
    viewport_height: f32,
    vertical_span_per_yard: f32,
}

impl WorldTextView {
    fn depth(self, point: Vector3) -> f32 {
        (self.camera.origin - point).dot(self.camera.basis.col_c())
    }

    fn span_at(self, point: Vector3) -> f32 {
        self.depth(point).max(0.0) * self.vertical_span_per_yard
    }
}

pub(super) struct FloatingText {
    pub(super) node: Gd<Label3D>,
    shadow: Gd<Label3D>,
    unit: u64,
    slot_index: usize,
    slot: Slot,
    age: f32,
    origin: Vector3,
    travel: Vector3,
}

impl FloatingText {
    fn advance(&mut self, delta: f32, view: WorldTextView, options: &CombatTextOptions) -> bool {
        self.age += delta;
        let depth = view.depth(self.origin);
        let Some(frame) = combat_text::world_frame(
            self.slot.style,
            self.age,
            depth,
            view.viewport_height,
            options,
        ) else {
            self.free_labels();
            return false;
        };
        self.update_labels(view, frame);
        true
    }

    fn update_labels(&mut self, view: WorldTextView, frame: combat_text::WorldFrame) {
        let travel = self.travel * frame.travel_progress - Vector3::UP * frame.drop;
        let position = self.origin + travel;
        let world_span = view.span_at(position);
        let em_world = world_span * frame.em_fraction;
        let pixel_size = em_world / combat_text::TEXT_FONT_SIZE as f32;
        let basis = view.camera.basis;
        let shadow_offset =
            (basis.col_a() - basis.col_b()) * (world_span * combat_text::SHADOW_OFFSET_DDC);
        update_world_label(&mut self.node, position, pixel_size, frame.alpha);
        update_world_label(
            &mut self.shadow,
            position + shadow_offset,
            pixel_size,
            frame.alpha,
        );
    }

    fn free_labels(&mut self) {
        self.node.queue_free();
        self.shadow.queue_free();
    }
}

fn update_world_label(label: &mut Gd<Label3D>, position: Vector3, pixel_size: f32, alpha: f32) {
    label.set_position(position);
    label.set_visible(pixel_size > 0.0);
    if pixel_size > 0.0 {
        label.set_pixel_size(pixel_size);
    }
    let mut color = label.get_modulate();
    color.a = alpha;
    label.set_modulate(color);
}

fn preview_incoming_event(index: u32) -> CombatLogEvent {
    use shared::protocol::{CombatLogKind, MissKind};
    let mut event = CombatLogEvent {
        source: Some(2),
        target: Some(1),
        spell_id: Some(133),
        school_mask: 4,
        amount: 12345,
        overflow: 0,
        absorbed: 0,
        resisted: 0,
        blocked: 0,
        crit: false,
        glancing: false,
        periodic: false,
        extra_spell_id: None,
        timestamp_unix_ms: 0,
        kind: CombatLogKind::Damage,
    };
    match index % 9 {
        0 => event.spell_id = None,
        1 => event.amount = 2345,
        2 => event.crit = true,
        3 => event.kind = CombatLogKind::Heal,
        4 => {
            event.kind = CombatLogKind::Heal;
            event.crit = true;
        }
        5 => {
            event.amount = 0;
            event.kind = CombatLogKind::Miss(MissKind::Dodge);
        }
        6 => {
            event.amount = 0;
            event.kind = CombatLogKind::Miss(MissKind::Absorb);
        }
        7 => event.blocked = 400,
        _ => {
            event.kind = CombatLogKind::Heal;
            event.periodic = true;
            event.crit = true;
        }
    }
    event
}

/// The fixture's scripted events, one per `index % SCRIPT.len()`: a plain hit, a crit, a
/// heal, a heal crit, Dodge, Absorb, pet melee, pet spell and a periodic tick.
fn preview_combat_event(index: u32) -> (CombatLogEvent, Attacker) {
    use shared::protocol::{CombatLogKind, MissKind};

    let event = |kind: CombatLogKind, amount: i32, crit: bool, periodic: bool, spell: bool| {
        CombatLogEvent {
            source: Some(1),
            target: Some(2),
            spell_id: spell.then_some(133),
            school_mask: 4,
            amount,
            overflow: 0,
            absorbed: 0,
            resisted: 0,
            blocked: 0,
            crit,
            glancing: false,
            periodic,
            extra_spell_id: None,
            timestamp_unix_ms: 0,
            kind,
        }
    };
    let script = [
        (
            event(CombatLogKind::Damage, 1234, false, false, true),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Damage, 2345, true, false, true),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Heal, 700, false, false, true),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Heal, 900, true, false, true),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Miss(MissKind::Dodge), 0, false, false, false),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Miss(MissKind::Absorb), 0, false, false, true),
            Attacker::Player,
        ),
        (
            event(CombatLogKind::Damage, 321, false, false, false),
            Attacker::PetMelee,
        ),
        (
            event(CombatLogKind::Damage, 654, false, false, true),
            Attacker::PetSpell,
        ),
        (
            event(CombatLogKind::Damage, 88, false, true, true),
            Attacker::Player,
        ),
    ];
    script[index as usize % script.len()].clone()
}

/// The world font is `DAMAGE_TEXT_FONT` at `SystemFont_World`'s height 64 with a black
/// shadow (`Blizzard_Fonts_Shared/Shared/GameFonts.xml:22-23`, `Fonts.xml:1060-1088`).
fn world_font() -> Option<Gd<FontFile>> {
    crate::ui::assets::load_font(GameFont::FrizQuadrata).ok()
}

fn new_world_label(text: &str, name: &str, color: Color) -> Gd<Label3D> {
    let mut label = Label3D::new_alloc();
    label.set_name(name);
    label.set_text(text);
    label.set_billboard_mode(BillboardMode::ENABLED);
    label.set_draw_flag(
        godot::classes::label_3d::DrawFlags::DISABLE_DEPTH_TEST,
        true,
    );
    if let Some(font) = world_font() {
        label.set_font(&font);
    }
    label.set_font_size(combat_text::TEXT_FONT_SIZE);
    label.set_modulate(color);
    label
}

fn new_world_text_nodes(text: &FloatText) -> (Gd<Label3D>, Gd<Label3D>) {
    let [red, green, blue] = text.color;
    let label = new_world_label(&text.text, "CombatText", Color::from_rgb(red, green, blue));
    let mut shadow = new_world_label(&text.text, "CombatTextShadow", Color::BLACK);
    shadow.set_render_priority(-1);
    shadow.set_meta("combat_text_shadow", &true.to_variant());
    (label, shadow)
}

enum CombatTextEvent {
    Incoming(CombatLogEvent, Option<String>),
    Outgoing(CombatLogEvent, Attacker),
}

impl GameClient {
    /// Advance screen-anchored self messages and world-anchored outgoing messages.
    pub(super) fn float_combat_text(&mut self, delta: f32) {
        let events = self.take_combat_text_events();
        if events.is_empty()
            && self.spells.floating.is_empty()
            && self.spells.self_floating.is_empty()
        {
            return;
        }
        let view = self.world_text_view();
        if !self.spells.combat_text_hold {
            self.advance_active_text(delta, view);
        }
        for event in events {
            match event {
                CombatTextEvent::Incoming(event, healer) => {
                    self.spawn_incoming_combat_text(&event, healer.as_deref(), false);
                }
                CombatTextEvent::Outgoing(event, attacker) => {
                    if let Some(view) = view {
                        self.spawn_combat_text(&event, attacker, view);
                    }
                }
            }
        }
    }

    fn advance_active_text(&mut self, seconds: f32, view: Option<WorldTextView>) {
        if let Some(view) = view {
            let options = self.client_options.hud.combat_text;
            self.spells
                .floating
                .retain_mut(|text| text.advance(seconds, view, &options));
        }
        if let Some(viewport) = self.incoming_viewport_size() {
            self.spells
                .self_floating
                .retain_mut(|text| text.advance(seconds, viewport));
        }
    }

    fn world_text_view(&self) -> Option<WorldTextView> {
        let viewport = self.base().get_viewport()?;
        let size = viewport.get_visible_rect().size;
        let camera: Gd<Camera3D> = viewport.get_camera_3d()?;
        let half_fov = (camera.get_fov().to_radians() * 0.5).tan();
        Some(WorldTextView {
            camera: camera.get_global_transform(),
            viewport_height: size.y,
            vertical_span_per_yard: 2.0 * half_fov,
        })
    }

    fn spawn_incoming_combat_text(
        &mut self,
        event: &CombatLogEvent,
        healer_name: Option<&str>,
        preview: bool,
    ) -> i64 {
        let options = self.self_text_options(preview);
        let Some(message) = combat_text::incoming::message_for(event, &options, healer_name) else {
            return self.spells.self_floating.len() as i64;
        };
        if self.spells.self_floating.len() >= combat_text::incoming::TEXT_POOL_SIZE {
            return self.spells.self_floating.len() as i64;
        }
        let Some(viewport) = self.incoming_viewport_size() else {
            return self.spells.self_floating.len() as i64;
        };
        let layer = self.self_combat_text_layer();
        let motion = self.build_incoming_motion(&message, options.float_mode, viewport);
        self.append_incoming_text(&layer, &message, motion, viewport);
        self.spells.self_floating.len() as i64
    }

    fn self_text_options(
        &self,
        preview: bool,
    ) -> game_engine_core::combat_text_options::CombatTextOptions {
        let mut options = self.client_options.hud.combat_text;
        if preview {
            options.self_enabled = true;
            options.avoidance = true;
            options.reductions = true;
            options.friendly_healers = true;
        }
        options
    }

    fn incoming_viewport_size(&self) -> Option<Vector2> {
        let size = self.base().get_viewport()?.get_visible_rect().size;
        (size.x > 0.0 && size.y > 0.0).then_some(size)
    }

    fn build_incoming_motion(&mut self, message: &Message, mode: i32, viewport: Vector2) -> Motion {
        let start_y = self.self_combat_text_start_y(mode, viewport);
        let start_x = sample_incoming_stagger(message);
        let x_dir = self.next_incoming_x_dir();
        let (start_x, start_y, x_dir) =
            self.adjust_overflow_motion(message, mode, viewport, start_x, start_y, x_dir);
        Motion {
            mode,
            crit: message.crit,
            start: [start_x, start_y],
            x_dir,
            viewport: [viewport.x, viewport.y],
        }
    }

    fn next_incoming_x_dir(&mut self) -> f32 {
        let next = -self.spells.self_float_x_dir;
        self.spells.self_float_x_dir = next;
        next
    }

    fn adjust_overflow_motion(
        &mut self,
        message: &Message,
        mode: i32,
        viewport: Vector2,
        mut start_x: f32,
        mut start_y: f32,
        mut x_dir: f32,
    ) -> (f32, f32, f32) {
        let lower = combat_text::incoming::TEXT_START_Y - combat_text::incoming::TEXT_MAX_SPREAD;
        let upper = combat_text::incoming::TEXT_START_Y + combat_text::incoming::TEXT_MAX_SPREAD;
        let is_down = mode == 2;
        let overflows = if is_down {
            start_y > upper
        } else {
            start_y < lower
        };
        if !overflows {
            return (start_x, start_y, x_dir);
        }
        if message.crit {
            return (start_x, combat_text::incoming::TEXT_START_Y, x_dir);
        }
        self.spells.self_float_offset_adjustment *= -1.0;
        start_y = if is_down { upper } else { lower };
        start_x += self.spells.self_float_offset_adjustment * viewport.x
            / combat_text::incoming::REFERENCE_VIEWPORT_WIDTH;
        x_dir = if self.spells.self_float_offset_adjustment > 0.0 {
            -1.0
        } else {
            1.0
        };
        (start_x, start_y, x_dir)
    }

    fn append_incoming_text(
        &mut self,
        layer: &Gd<CanvasLayer>,
        message: &Message,
        motion: Motion,
        viewport: Vector2,
    ) {
        let base_height = combat_text::incoming::font_height(message.crit, viewport.y);
        let (label, shadow) = self.create_incoming_labels(layer, message, base_height, viewport);
        let mut text = SelfFloatingText {
            label,
            shadow,
            motion,
            base_height,
            age: 0.0,
        };
        text.advance(0.0, viewport);
        self.spells.self_floating.push(text);
    }

    fn self_combat_text_layer(&mut self) -> Gd<CanvasLayer> {
        if let Some(layer) = &self.spells.self_float_layer {
            return layer.clone();
        }
        let mut layer = CanvasLayer::new_alloc();
        layer.set_name("FloatingCombatTextLayer");
        layer.set_layer(10);
        crate::rebuild_guard::count(Rebuild::UiTree, 1);
        self.base_mut().add_child(&layer);
        self.spells.self_float_layer = Some(layer.clone());
        layer
    }

    fn create_incoming_labels(
        &self,
        layer: &Gd<CanvasLayer>,
        message: &Message,
        base_height: f32,
        viewport: Vector2,
    ) -> (Gd<Label>, Gd<Label>) {
        let shadow = self.new_incoming_label(message, base_height, viewport, Color::BLACK);
        let color = Color::from_rgb(message.color[0], message.color[1], message.color[2]);
        let label = self.new_incoming_label(message, base_height, viewport, color);
        let mut layer = layer.clone();
        layer.add_child(&shadow);
        layer.add_child(&label);
        crate::rebuild_guard::count(Rebuild::UiTree, 2);
        (label, shadow)
    }

    fn new_incoming_label(
        &self,
        message: &Message,
        base_height: f32,
        viewport: Vector2,
        color: Color,
    ) -> Gd<Label> {
        let mut label = Label::new_alloc();
        label.set_name(if color == Color::BLACK {
            "CombatTextShadow"
        } else {
            "CombatText"
        });
        label.set_text(&message.text);
        label.set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);
        label.set_vertical_alignment(godot::global::VerticalAlignment::TOP);
        label.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
        let box_height = combat_text::incoming::FONT_BOX_HEIGHT * viewport.y
            / combat_text::incoming::REFERENCE_VIEWPORT_HEIGHT;
        label.set_size(Vector2::new(viewport.x, box_height));
        if color == Color::BLACK {
            label.set_meta("combat_text_shadow", &true.to_variant());
        }
        if let Some(font) = world_font() {
            label.change_theme_font_override("font", &font);
        }
        label.change_theme_font_size_override("font_size", base_height.round() as i32);
        label.change_theme_color_override("font_color", color);
        label
    }

    fn self_combat_text_start_y(&self, mode: i32, viewport: Vector2) -> f32 {
        let previous: Vec<f32> = self
            .spells
            .self_floating
            .iter()
            .map(|text| {
                let frame = text.motion.frame(text.age);
                (viewport.y - frame.position[1]) * combat_text::incoming::REFERENCE_VIEWPORT_HEIGHT
                    / viewport.y
            })
            .collect();
        combat_text::incoming::stack_start_y(mode, viewport.y, &previous)
    }

    pub(crate) fn preview_incoming_float_text(&mut self, index: u32) -> i64 {
        let event = preview_incoming_event(index);
        self.spawn_incoming_combat_text(&event, Some("Alice"), true)
    }

    fn take_combat_text_events(&mut self) -> Vec<CombatTextEvent> {
        let Some(player) = self.world.local_player_id() else {
            self.spells.combat_seen = self.account.combat_log_seq;
            return Vec::new();
        };
        let sequence = self.account.combat_log_seq;
        let fresh = (sequence - self.spells.combat_seen).min(self.account.combat_log.len() as u64);
        self.spells.combat_seen = sequence;
        let first_fresh = self.account.combat_log.len() - fresh as usize;
        self.account
            .combat_log
            .iter()
            .skip(first_fresh)
            .filter(|event| {
                matches!(
                    event.kind,
                    CombatLogKind::Damage
                        | CombatLogKind::Heal
                        | CombatLogKind::Miss(_)
                        | CombatLogKind::Environmental(_)
                )
            })
            .filter_map(|event| self.classify_combat_text_event(event, player))
            .collect()
    }

    fn classify_combat_text_event(
        &self,
        event: &CombatLogEvent,
        player: u64,
    ) -> Option<CombatTextEvent> {
        if event.target == Some(player) {
            let healer = (event.kind == CombatLogKind::Heal)
                .then(|| self.other_healer_name(event.source, player))
                .flatten();
            return Some(CombatTextEvent::Incoming(event.clone(), healer));
        }
        let attacker =
            Attacker::from_event(event, player, |unit| self.replica.unit(unit)?.summoned_by())?;
        Some(CombatTextEvent::Outgoing(event.clone(), attacker))
    }

    fn other_healer_name(&self, source: Option<u64>, player: u64) -> Option<String> {
        let source = source.filter(|source| *source != player)?;
        self.replica.unit(source)?.name().map(str::to_owned)
    }

    fn spawn_combat_text(
        &mut self,
        event: &CombatLogEvent,
        attacker: Attacker,
        view: WorldTextView,
    ) {
        let Some(unit_id) = event.target else { return };
        let Some(unit) = self.world.unit_node(unit_id) else {
            return;
        };
        let anchor = match crate::nameplates::plate_anchor(&unit) {
            Ok(anchor) => anchor,
            Err(error) => {
                godot_warn!("Cannot anchor combat text to unit {unit_id}: {error}");
                return;
            }
        };
        self.spawn_combat_text_at(unit_id, anchor, event, attacker, view);
    }

    fn spawn_combat_text_at(
        &mut self,
        unit: u64,
        anchor: Vector3,
        event: &CombatLogEvent,
        attacker: Attacker,
        view: WorldTextView,
    ) {
        let options = self.client_options.hud.combat_text;
        let Some(text) = combat_text::text_for_with_options(event, attacker, &options) else {
            return;
        };
        let slot = Slot {
            style: text.style,
            amount: text.slot_amount,
        };
        let Some(slot_index) = self.take_combat_text_slot(unit, slot) else {
            return;
        };
        let (node, shadow) = new_world_text_nodes(&text);
        let (origin, travel) = sample_world_motion(anchor, view, slot.style, &options);
        let floating = FloatingText {
            node,
            shadow,
            unit,
            slot_index,
            slot,
            age: 0.0,
            origin,
            travel,
        };
        self.attach_world_text(floating, view, &options);
    }

    fn attach_world_text(
        &mut self,
        mut text: FloatingText,
        view: WorldTextView,
        options: &CombatTextOptions,
    ) {
        self.base_mut().add_child(&text.shadow);
        self.base_mut().add_child(&text.node);
        text.advance(0.0, view, options);
        self.spells.floating.push(text);
    }

    /// Offline fixture: one scripted world text over `at`, for pseudo-unit `unit`; `index`
    /// selects the event. Returns the live text count.
    pub(crate) fn preview_float_text(&mut self, index: u32, unit: u64, at: Vector3) -> i64 {
        if let Some(view) = self.world_text_view() {
            let (event, attacker) = preview_combat_event(index);
            self.spawn_combat_text_at(unit, at, &event, attacker, view);
        }
        self.spells.floating.len() as i64
    }

    /// Offline fixture: hold every live world text at its current age, so an offline capture
    /// can take as many slow frames as it needs.
    pub(crate) fn preview_float_text_hold(&mut self, hold: bool) {
        self.spells.combat_text_hold = hold;
    }

    /// Offline fixture: advance every live world text by `seconds`, as a frame would, and
    /// return the live count. Lets a capture decide the texts' age.
    pub(crate) fn preview_float_text_advance(&mut self, seconds: f32) -> i64 {
        let view = self.world_text_view();
        self.advance_active_text(seconds, view);
        (self.spells.floating.len() + self.spells.self_floating.len()) as i64
    }

    /// Offline fixture: microseconds one frame spends advancing all live world texts.
    pub(crate) fn preview_float_text_cost(&mut self, iterations: u32) -> f64 {
        let iterations = iterations.clamp(1, 100_000);
        let started = std::time::Instant::now();
        let view = self.world_text_view();
        for _ in 0..iterations {
            self.advance_active_text(0.0, view);
        }
        started.elapsed().as_secs_f64() * 1_000_000.0 / f64::from(iterations)
    }

    fn take_combat_text_slot(&mut self, unit: u64, incoming: Slot) -> Option<usize> {
        let mut slots = [None; combat_text::SLOTS_PER_UNIT];
        let mut indices = [None; combat_text::SLOTS_PER_UNIT];
        for (index, text) in self
            .spells
            .floating
            .iter()
            .enumerate()
            .filter(|(_, text)| text.unit == unit)
        {
            slots[text.slot_index] = Some(text.slot);
            indices[text.slot_index] = Some(index);
        }
        let selected = combat_text::select_slot(&slots, incoming)?;
        if let Some(index) = indices[selected] {
            self.spells.floating.swap_remove(index).free_labels();
        }
        Some(selected)
    }
}

fn sample_world_motion(
    anchor: Vector3,
    view: WorldTextView,
    style: combat_text::Style,
    options: &CombatTextOptions,
) -> (Vector3, Vector3) {
    use godot::global::randf_range;
    // WorldText_Add scales two signed uniform samples by one quarter of the CVar.
    let spread = f64::from(options.start_randomness) * 0.25;
    let spread_x = randf_range(-spread, spread) as f32;
    let spread_z = randf_range(-spread, spread) as f32;
    let screen_y = style.screen_offset(options) * view.span_at(anchor);
    let origin =
        anchor + Vector3::new(spread_x, 0.0, spread_z) + view.camera.basis.col_b() * screen_y;
    let xy = f64::from(options.random_xy);
    let up = randf_range(
        f64::from(options.random_z_min),
        f64::from(options.random_z_max),
    );
    let travel = Vector3::new(
        randf_range(-xy, xy) as f32,
        up as f32,
        randf_range(-xy, xy) as f32,
    );
    (origin, travel)
}
