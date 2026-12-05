type TextureRegions = HashMap<String, Option<(Gd<Texture2D>, [f32; 4])>>;

use crate::rebuild_guard::{ThemeOverrides, new_style_box};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use godot::classes::text_server::{AutowrapMode, OverrunBehavior};
use godot::classes::{
    Button, ColorRect, Control, InputEvent, InputEventMouseButton, InputEventMouseMotion, Label,
    LineEdit, RichTextLabel, StyleBoxEmpty, TextEdit, Texture2D, TextureRect,
};
use godot::global::{HorizontalAlignment, VerticalAlignment};
use godot::prelude::*;
use ui_toolkit::atlas;
use ui_toolkit::frame::{Dimension, Frame, WidgetData, WidgetType};
use ui_toolkit::layout::LayoutRect;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::widgets::button::ButtonState;
use ui_toolkit::widgets::font_string::{GameFont, JustifyH, JustifyV, Outline};
use ui_toolkit::widgets::texture::{DynamicTexture, TextureSource};

use super::assets;
use super::hit_button::RegistryButton;
use super::input_queue::PendingInputs;
use super::layout;
use super::parts::{self, ImagePart, TextPart};
use crate::frame_error::report_once;

#[path = "arrival_redraw_fixture.rs"]
mod arrival_redraw_fixture;
#[path = "font_string_markup.rs"]
mod font_string_markup;
#[path = "projection_parity_fixture.rs"]
mod projection_parity_fixture;
#[path = "text_markup_fixture.rs"]
mod text_markup_fixture;

// The build helper ships Rust sources, not project .gdshader files; embed this
// native-only shader exactly like the existing desaturation shader below.
const ATLAS_TILE_SHADER: &str = r#"shader_type canvas_item;
uniform vec4 region;
uniform vec2 repeats;
varying vec4 tint;
void vertex() { tint = COLOR; }
void fragment() {
    vec2 uv = region.xy + fract(UV * repeats) * region.zw;
    vec2 inset = min(TEXTURE_PIXEL_SIZE * 0.5, region.zw * 0.5);
    uv = clamp(uv, region.xy + inset, region.xy + region.zw - inset);
    COLOR = texture(TEXTURE, uv) * tint;
}
"#;

/// Sample authored atlas UVs directly: Godot rounds subpixel AtlasTexture sizes to
/// zero and then substitutes the full sheet size; TILE would also repeat the sheet.
fn apply_atlas_sampling(
    rect: &mut Gd<TextureRect>,
    image: &Gd<Texture2D>,
    crop: [f32; 4],
    part: &ImagePart,
) {
    let image_width = image.get_width() as f32;
    let image_height = image.get_height() as f32;
    let region = Vector4::new(
        crop[0] / image_width,
        crop[1] / image_height,
        crop[2] / image_width,
        crop[3] / image_height,
    );
    let repeats = Vector2::new(
        if part.tiling[0] {
            part.rect[2] / crop[2]
        } else {
            1.0
        },
        if part.tiling[1] {
            part.rect[3] / crop[3]
        } else {
            1.0
        },
    );
    let mut shader = godot::classes::Shader::new_gd();
    shader.set_code(ATLAS_TILE_SHADER);
    let mut material = crate::rebuild_guard::new_shader_material();
    material.set_shader(&shader);
    material.set_shader_parameter("region", &region.to_variant());
    material.set_shader_parameter("repeats", &repeats.to_variant());
    rect.set_texture(image);
    rect.set_material(&material);
}

/// Original highlight overlays render above every registry frame (sprite z 500).
const OVERLAY_Z: i32 = 4000;
const PARTS_NODE: &str = "Parts";

/// MinimalScrollBar.lua:3-25 desaturates its texture hierarchy when disabled.
pub(super) fn stepper_art_is_disabled(frame: &Frame, registry: &FrameRegistry) -> bool {
    let Some(WidgetData::Texture(texture)) = &frame.widget_data else {
        return false;
    };
    let is_arrow = matches!(&texture.source, TextureSource::Atlas(name)
        if matches!(name.as_str(), "minimal-scrollbar-arrow-top" | "minimal-scrollbar-arrow-bottom"));
    let parent = frame.parent_id.and_then(|id| registry.get(id));
    let disabled = parent.is_some_and(|parent| {
        matches!(&parent.widget_data,
        Some(WidgetData::Button(button)) if button.state == ButtonState::Disabled)
    });
    is_arrow && disabled
}

#[derive(Clone)]
pub enum UiInput {
    Click(u64),
    HousingDecorDragStart(u64),
    FrameClick {
        id: u64,
        at: Vector2,
    },
    /// A right-click, or a Shift-left-click, on a frame with an `onclick` action.
    AltClick {
        id: u64,
        right: bool,
        shift: bool,
    },
    FrameAltClick {
        id: u64,
        right: bool,
        shift: bool,
        at: Vector2,
    },
    PointerDown(u64),
    PointerUp(Vector2),
    Focus(u64),
    Blur(u64),
    CancelEdit(u64),
    Text(u64, String),
    Submit,
    SearchPreviewStep(isize),
    Hover(u64, bool),
    Press(u64),
    Release(u64),
    Slider(u64, f32),
}

#[cfg(test)]
mod slider_tests {
    use super::slider_percent;

    #[test]
    fn slider_uses_full_interactive_width_and_clamps_both_ends() {
        assert_eq!(slider_percent(250.0, 100.0, 200.0), 0.75);
        assert_eq!(slider_percent(20.0, 100.0, 200.0), 0.0);
        assert_eq!(slider_percent(400.0, 100.0, 200.0), 1.0);
    }
}

fn part_bounds(
    control: &Gd<Control>,
    [x, y, width, height]: [f32; 4],
    fit: Option<ArtworkFit>,
) -> Rect2 {
    let slot = Rect2::new(Vector2::new(x, y), Vector2::new(width, height));
    let Some(fit) = fit else { return slot };
    let Some(mut rect) = control.clone().try_cast::<TextureRect>().ok() else {
        return slot;
    };
    let Some(texture) = rect.get_texture() else {
        return slot;
    };
    // The RGBA upload has only mip 0. Linear sampling avoids nearest-neighbor blocks
    // without touching any other widget's filtering or the render resolution setting.
    rect.set_texture_filter(godot::classes::canvas_item::TextureFilter::LINEAR);
    fit.rect(slot, texture.get_size())
}

/// A part's art: its texture and atlas region, absent (failed, reported), or loading.
enum Art {
    Ready((Gd<Texture2D>, [f32; 4])),
    Absent,
    Loading,
}

/// Projected visuals of one frame; unchanged parts keep their Godot nodes.
#[derive(PartialEq)]
struct FrameVisual {
    images: Vec<ImagePart>,
    text: Option<TextPart>,
}

/// A full-viewport texture uses its sampled pixels' aspect, not its slot's aspect.
#[derive(Clone, Copy)]
pub(super) enum ArtworkFit {
    Contain,
    Cover,
}

#[derive(Clone, Copy)]
pub(super) struct FittedArtwork {
    pub frame: &'static str,
    pub fit: ArtworkFit,
}

impl ArtworkFit {
    fn rect(self, slot: Rect2, source: Vector2) -> Rect2 {
        let factors = slot.size / source;
        let scale = match self {
            Self::Contain => factors.x.min(factors.y),
            Self::Cover => factors.x.max(factors.y),
        };
        let size = source * scale;
        Rect2::new(slot.position + (slot.size - size) / 2.0, size)
    }
}

pub struct UiProjection {
    pub root: Gd<Control>,
    pub(super) fitted_artwork: Option<FittedArtwork>,
    nodes: HashMap<u64, Gd<Control>>,
    visuals: HashMap<u64, FrameVisual>,
    pending: PendingInputs,
    slider_capture: Rc<RefCell<Option<SliderCapture>>>,
    /// Loaded fonts; `None` caches a font file that failed to load.
    fonts: HashMap<GameFont, Option<Gd<godot::classes::FontFile>>>,
    font_lines: super::font_lines::FontLineCache,
    pixels_per_ui: f32,
    /// Loaded art and atlas regions; `None` caches art that failed to load.
    textures: TextureRegions,
    /// Frames drawn without art whose file still loads, redrawn when files arrive.
    waiting: HashSet<u64>,
    /// `assets::arrived_file_textures` when the waiting frames were last redrawn.
    arrived: u64,
    /// Skin the projected visuals were drawn under.
    skin: atlas::ActiveSkin,
    /// Z index last set on each frame's node.
    z_indices: HashMap<u64, i32>,
    /// The dynamic texture pixels each frame's parts last drew.
    dynamic_drawn: HashMap<u64, Vec<DynamicTexture>>,
    assisted_elapsed: HashMap<u64, f64>,
    /// Seconds each shown game mode promo pulse has played.
    pulse_elapsed: HashMap<u64, f64>,
    /// Fixture captures hold every pulse at this many seconds.
    pub pinned_pulse: Option<f64>,
    /// Empty RichTextLabel panel shared across text-only updates.
    rich_text_empty_style: Gd<StyleBoxEmpty>,
}

impl UiProjection {
    pub fn new() -> Self {
        let mut root = Control::new_alloc();
        root.set_name("RegistryCanvas");
        root.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
        Self {
            root,
            fitted_artwork: None,
            nodes: HashMap::new(),
            visuals: HashMap::new(),
            pending: PendingInputs::default(),
            slider_capture: Rc::new(RefCell::new(None)),
            fonts: HashMap::new(),
            font_lines: super::font_lines::FontLineCache::default(),
            pixels_per_ui: 1.0,
            textures: HashMap::new(),
            waiting: HashSet::new(),
            arrived: 0,
            skin: atlas::thread_skin(),
            z_indices: HashMap::new(),
            dynamic_drawn: HashMap::new(),
            assisted_elapsed: HashMap::new(),
            pulse_elapsed: HashMap::new(),
            pinned_pulse: None,
            rich_text_empty_style: new_style_box::<StyleBoxEmpty>(),
        }
    }

    /// Retail ants restart when shown; hidden surfaces never advance their flipbook.
    pub fn advance_assisted_highlights(&mut self, delta: f64, registry: &FrameRegistry) {
        self.assisted_elapsed
            .retain(|id, _| self.nodes.contains_key(id));
        for frame in registry.frames_iter().filter(|frame| {
            frame
                .name
                .as_deref()
                .is_some_and(|name| name.ends_with("AssistedHighlightFlipbook"))
        }) {
            let Some(node) = self.nodes.get(&frame.id) else {
                continue;
            };
            if !node.is_visible_in_tree() {
                self.assisted_elapsed.remove(&frame.id);
                continue;
            }
            let Some(rect) = node.try_get_node_as::<TextureRect>("Parts/Part0") else {
                continue;
            };
            let Some(texture) = rect.get_texture() else {
                continue;
            };
            if let Ok(mut atlas) = texture.try_cast::<godot::classes::AtlasTexture>() {
                let elapsed = self.assisted_elapsed.entry(frame.id).or_insert(0.0);
                let [x, y, w, h] = game_engine_ui_model::assisted_highlight::frame_region(*elapsed);
                *elapsed += delta;
                atlas.set_region(Rect2::new(Vector2::new(x, y), Vector2::new(w, h)));
            }
        }
    }

    /// GameModePromoButtonTemplate `PulseAnim`: each shown pulse copy restarts at alpha 0
    /// (`SetPulsePlaying` plays it from the start) and fades per [`pulse_alpha`].
    ///
    /// [`pulse_alpha`]: game_engine_ui_model::game_mode_select::pulse_alpha
    pub fn advance_game_mode_pulses(&mut self, delta: f64, registry: &FrameRegistry) {
        use game_engine_ui_model::game_mode_select::pulse_alpha;
        self.pulse_elapsed
            .retain(|id, _| self.nodes.contains_key(id));
        for frame in registry.frames_iter().filter(|frame| {
            frame.name.as_deref().is_some_and(|name| {
                name.starts_with("GameModeButton_")
                    && (name.ends_with("Pulse") || name.ends_with("PulseTwo"))
            })
        }) {
            let Some(node) = self.nodes.get_mut(&frame.id) else {
                continue;
            };
            if !node.is_visible_in_tree() {
                self.pulse_elapsed.remove(&frame.id);
                continue;
            }
            let elapsed = self.pulse_elapsed.entry(frame.id).or_insert(0.0);
            let alpha = pulse_alpha(self.pinned_pulse.unwrap_or(*elapsed));
            *elapsed += delta;
            node.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, frame.alpha * alpha));
        }
    }

    /// The source sync key survives hidden modes and recreated editor frames.
    pub fn advance_housing_glows(&self, registry: &FrameRegistry) {
        for frame in registry.frames_iter().filter(|frame| {
            frame
                .name
                .as_deref()
                .and_then(super::housing_glow::mask_atlas)
                .is_some()
        }) {
            if let Some(node) = self.nodes.get(&frame.id) {
                super::housing_glow::advance(node);
            }
        }
    }

    /// The control projecting frame `id`.
    pub fn node(&self, id: u64) -> Option<Gd<Control>> {
        self.nodes.get(&id).cloned()
    }

    /// Click claims remain limited to mouse-enabled frames.
    pub fn pointer_frame_at<'a>(
        &self,
        registry: &'a FrameRegistry,
        at: Vector2,
    ) -> Option<&'a Frame> {
        self.frame_at(registry, at, false)
    }

    /// Authored tooltip regions may receive hover without claiming the parent's clicks.
    pub fn tooltip_frame_at<'a>(
        &self,
        registry: &'a FrameRegistry,
        at: Vector2,
    ) -> Option<&'a Frame> {
        self.frame_at(registry, at, true)
    }

    fn frame_at<'a>(
        &self,
        registry: &'a FrameRegistry,
        at: Vector2,
        tooltip: bool,
    ) -> Option<&'a Frame> {
        let mut candidates: Vec<_> = registry
            .frames_iter()
            .filter(|frame| {
                frame.visible
                    && (frame.mouse_enabled
                        || (tooltip
                            && frame
                                .tooltip
                                .as_ref()
                                .is_some_and(|binding| binding.has_content())))
            })
            .collect();
        candidates.sort_by(|a, b| {
            b.strata
                .cmp(&a.strata)
                .then(b.frame_level.cmp(&a.frame_level))
                .then(b.raise_order.cmp(&a.raise_order))
                // Same-level siblings are projected in ID order; the last draws on top.
                .then(b.id.cmp(&a.id))
        });
        candidates
            .into_iter()
            .find(|frame| self.frame_contains_pointer(frame, registry.ui_scale, at))
    }

    fn frame_contains_pointer(&self, frame: &Frame, scale: f32, at: Vector2) -> bool {
        let Some(node) = self.nodes.get(&frame.id) else {
            return false;
        };
        if !node.is_visible_in_tree() {
            return false;
        }
        let rect = node.get_global_rect();
        let [left, right, top, bottom] = frame.hit_rect_insets.map(|inset| inset * scale);
        let inside_x =
            at.x >= rect.position.x + left && at.x <= rect.position.x + rect.size.x - right;
        let inside_y =
            at.y >= rect.position.y + top && at.y <= rect.position.y + rect.size.y - bottom;
        inside_x && inside_y && !clipped_out(node, at)
    }

    pub fn grab_focus(&self, id: u64) {
        if let Some(node) = self.nodes.get(&id) {
            node.clone().grab_focus();
        }
    }

    pub fn release_focus(&self, id: u64) {
        if let Some(node) = self.nodes.get(&id)
            && node.has_focus()
        {
            node.clone().release_focus();
        }
    }

    /// Pending input with its arrival stamp, oldest first.
    pub fn drain_input(&mut self) -> Vec<(u64, UiInput)> {
        self.pending.drain()
    }

    pub fn has_pointer_down(&self) -> bool {
        self.pending
            .any(|input| matches!(input, UiInput::PointerDown(_)))
    }

    /// Viewport-level release reaches item drags even without slider capture.
    pub fn handle_pointer(&mut self, event: &Gd<InputEvent>) {
        let release = left_pointer_release(event);
        if let Some(button) = release.as_ref() {
            self.pending
                .push(UiInput::PointerUp(button.get_global_position()));
        }
        let capture = *self.slider_capture.borrow();
        let Some(capture) = capture else { return };
        if let Ok(motion) = event.clone().try_cast::<InputEventMouseMotion>() {
            self.pending.push(UiInput::Slider(
                capture.id,
                slider_percent(motion.get_global_position().x, capture.x, capture.width),
            ));
        } else if let Some(button) = release {
            self.pending.push(UiInput::Slider(
                capture.id,
                slider_percent(button.get_global_position().x, capture.x, capture.width),
            ));
            *self.slider_capture.borrow_mut() = None;
        }
    }

    pub fn sync(&mut self, registry: &mut FrameRegistry) -> Result<(), String> {
        // Reserve the existing absolute highlight plane; duplicate frame layers share a rank.
        let layers =
            super::projection_order::rank_layers(registry.frames_iter(), OVERLAY_Z as usize)
                .inspect_err(|error| crate::frame_error::report_once(error))?;
        if self.pixels_per_ui != registry.ui_scale {
            self.pixels_per_ui = registry.ui_scale;
            self.visuals.clear();
        }
        let known = self.nodes.len();
        let _span = crate::profile::span(|| format!("projection.sync {known} frames"));
        // Atlas names keep their name across a skin switch; redraw every frame's art.
        if self.skin != atlas::thread_skin() {
            self.skin = atlas::thread_skin();
            self.visuals.clear();
        }
        let span = crate::profile::span(|| "projection.intrinsics".to_owned());
        let intrinsics = self.measure_intrinsics(registry)?;
        let ready_check_extra = self.ready_check_extra_height(registry, &intrinsics)?;
        drop(span);
        let span = crate::profile::span(|| "projection.layout".to_owned());
        let mut bounds = layout::compute_layout_with_intrinsics(registry, &intrinsics)?;
        super::ready_check_layout_policy::apply(registry, &mut bounds, ready_check_extra)?;
        super::hud_edit_layout::apply_active_placements(registry, &mut bounds);
        drop(span);
        let created = std::cell::Cell::new(0);
        let updated = std::cell::Cell::new(0);
        let nodes_span = crate::profile::span(|| {
            format!(
                "projection.nodes {} created {} updated",
                created.get(),
                updated.get()
            )
        });
        let current: HashSet<u64> = registry.frames_iter().map(|frame| frame.id).collect();
        for id in self.nodes.keys().copied().collect::<Vec<_>>() {
            if !current.contains(&id) {
                self.visuals.remove(&id);
                self.dynamic_drawn.remove(&id);
                self.z_indices.remove(&id);
                if let Some(mut node) = self.nodes.remove(&id) {
                    // Detach now: a queued node keeps its name until the frame ends, so a
                    // replacement frame of the same name would be renamed by Godot.
                    if let Some(mut parent) = node.get_parent() {
                        parent.remove_child(&node);
                    }
                    node.queue_free();
                    crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::UiTree, 1);
                }
            }
        }
        let mut order: Vec<_> = registry.frames_iter().map(|frame| frame.id).collect();
        order.sort_by_cached_key(|&id| (depth(registry, id), id));
        // Frames whose rect or an ancestor's rect moved; parents come before children.
        let mut moved = HashSet::new();
        for id in order {
            let rect = &bounds[&id];
            let frame = registry.get(id).expect("ordered frame");
            if frame.layout_rect.as_ref() != Some(rect)
                || frame
                    .parent_id
                    .is_some_and(|parent| moved.contains(&parent))
            {
                moved.insert(id);
            }
            let z = super::projection_order::native_z(&layers, frame);
            if self.node_outdated(frame, registry, &moved) {
                let frame = frame.clone();
                self.project_frame(&frame, rect, &bounds, registry, &created)?;
                updated.set(updated.get() + 1);
                self.z_indices.remove(&id);
            }
            if self.z_indices.insert(id, z) != Some(z) {
                self.nodes
                    .get_mut(&id)
                    .expect("projected frame")
                    .set_z_index(z);
            }
            registry
                .set_computed_layout(id, rect.clone())
                .map_err(str::to_owned)?;
        }
        drop(nodes_span);
        self.order_child_nodes(registry);
        registry.resolve_pending_writes();
        registry.child_order_dirty.clear();
        registry.render_dirty.clear();
        registry.rect_dirty.clear();
        registry.drain_removed_frames();
        Ok(())
    }

    /// Whether `frame`'s node must be drawn again: what `update_node` reads changed.
    /// Besides the frame itself that is its rect and its ancestors' (`moved`), and its
    /// parent's button state (highlight layers, stepper arrows). A frame without a
    /// projected visual is new or lost its art (skin, scale or arrived files).
    fn node_outdated(&self, frame: &Frame, registry: &FrameRegistry, moved: &HashSet<u64>) -> bool {
        registry.render_dirty.contains(&frame.id)
            || moved.contains(&frame.id)
            || !self.visuals.contains_key(&frame.id)
            || frame
                .parent_id
                .is_some_and(|parent| registry.render_dirty.contains(&parent))
    }

    /// Create, replace or update the node of `frame` laid out at `rect`.
    fn project_frame(
        &mut self,
        frame: &Frame,
        rect: &LayoutRect,
        bounds: &HashMap<u64, LayoutRect>,
        registry: &FrameRegistry,
        created: &std::cell::Cell<usize>,
    ) -> Result<(), String> {
        let parent = frame
            .parent_id
            .and_then(|id| self.nodes.get(&id))
            .cloned()
            .unwrap_or_else(|| self.root.clone());
        if self.replace_font_string_node(frame, registry, &parent)? {
            crate::rebuild_guard::count(crate::rebuild_guard::Rebuild::UiTree, 1);
            created.set(created.get() + 1);
        }
        if !self.nodes.contains_key(&frame.id) {
            let node = self.create_node(frame, registry)?;
            parent
                .clone()
                .upcast::<godot::classes::Node>()
                .add_child(&node);
            self.nodes.insert(frame.id, node);
            created.set(created.get() + 1);
        }
        self.update_node(frame, rect, bounds, registry)
    }

    /// Nodes are appended as frames are created; a rebuild can insert or reorder
    /// frames among existing siblings. Preserve the pointer policy's ID tiebreak
    /// within a shared render layer, not the registry's authored child order.
    /// Other children (parts, overlays hosts add) keep their places.
    fn order_child_nodes(&self, registry: &FrameRegistry) {
        for &parent in &registry.child_order_dirty {
            // A parent removed after its children were reordered has no node left.
            let Some(frame) = registry.get(parent) else {
                continue;
            };
            let mut node = self.nodes[&parent].clone();
            let mut last = -1;
            let mut children = frame.children.clone();
            children.sort_unstable();
            for child in &children {
                let child = &self.nodes[child];
                let index = child.get_index();
                if index > last {
                    last = index;
                } else {
                    node.move_child(child, last);
                }
            }
        }
    }

    fn measure_intrinsics(
        &mut self,
        registry: &FrameRegistry,
    ) -> Result<HashMap<u64, (f32, f32)>, String> {
        let mut sizes = HashMap::new();
        for frame in registry.frames_iter() {
            if frame.width != Dimension::Auto && frame.height != Dimension::Auto {
                continue;
            }
            let size = match &frame.widget_data {
                Some(WidgetData::FontString(data)) => self.measure_font_string(frame, data)?,
                Some(WidgetData::Texture(data)) => match self.source(&data.source, registry) {
                    Art::Ready((image, region)) => {
                        let texture = assets::sub_texture(&image, region);
                        (texture.get_width() as f32, texture.get_height() as f32)
                    }
                    Art::Absent => continue,
                    // Laid out again with its size once its file arrives.
                    Art::Loading => {
                        self.waiting.insert(frame.id);
                        continue;
                    }
                },
                _ => continue,
            };
            sizes.insert(frame.id, size);
        }
        Ok(sizes)
    }

    /// Project policy, not Retail resizing: preserve the one-line allocated gap.
    fn ready_check_extra_height(
        &mut self,
        registry: &FrameRegistry,
        intrinsics: &HashMap<u64, (f32, f32)>,
    ) -> Result<f32, String> {
        let Some(id) = registry.get_by_name("ReadyCheckFrameText") else {
            return Ok(0.0);
        };
        let frame = registry.get(id).ok_or("ReadyCheck body frame is absent")?;
        let Some(WidgetData::FontString(data)) = &frame.widget_data else {
            return Err("ReadyCheck body is not a FontString".into());
        };
        let (_, height) = intrinsics
            .get(&id)
            .ok_or("ReadyCheck body intrinsic height is absent")?;
        let (_, line) = self.resolve_font_string(data, frame, 1)?;
        Ok((height - line.block_height_ui).max(0.0))
    }

    /// Measure with the same native shaping, wrapping and theme as the drawn Label.
    fn measure_font_string(
        &mut self,
        frame: &Frame,
        data: &ui_toolkit::widgets::font_string::FontStringData,
    ) -> Result<(f32, f32), String> {
        let (display, _) = font_string_markup::decode_font_string(data);
        let width = match frame.width {
            Dimension::Fixed(width) => width,
            _ => 0.0,
        };
        let label = Label::new_alloc();
        // Out-of-tree Labels have not shaped their paragraphs: get_minimum_size can
        // report 6523px where the drawn 201-line paragraph is 4017px. Enter the same
        // canvas/theme as the drawn label before measuring; remove it before any draw.
        self.root.add_child(&label);
        let rect = LayoutRect {
            x: 0.0,
            y: 0.0,
            width,
            height: 0.0,
        };
        let result = self
            .update_label(label.clone(), &display, frame, &rect)
            .and_then(|()| {
                let size = label.get_minimum_size();
                let line_count = if display.text.is_empty() {
                    0
                } else {
                    label.get_line_count() as usize
                };
                let line_count = display
                    .max_lines
                    .map_or(line_count, |limit| line_count.min(limit as usize));
                let (_, metrics) = self.resolve_font_string(&display, frame, line_count)?;
                Ok((size.x, metrics.block_height_ui.max(1.0)))
            });
        self.root.remove_child(&label);
        label.free();
        result
    }

    fn create_node(&self, frame: &Frame, registry: &FrameRegistry) -> Result<Gd<Control>, String> {
        crate::rebuild_guard::count_detail(crate::rebuild_guard::Rebuild::UiTree, 1, || {
            frame.name.clone()
        });
        let unresolved_panel = frame.panel_style.is_some() && frame.nine_slice.is_none();
        if frame.backdrop.is_some() || unresolved_panel {
            return Err(format!(
                "Unconverted native frame decoration: {}",
                frame.name.as_deref().unwrap_or("unnamed")
            ));
        }
        if frame.three_slice_style.is_some() && frame.three_slice.is_none() {
            return Err(format!(
                "Unresolved native three-slice style {} on {}",
                frame.three_slice_style.as_deref().unwrap(),
                frame.name.as_deref().unwrap_or("unnamed")
            ));
        }
        let mut node: Gd<Control> = match frame.widget_type {
            WidgetType::Frame | WidgetType::Texture | WidgetType::Panel | WidgetType::Slider => {
                Control::new_alloc()
            }
            WidgetType::Button => flat_button().upcast(),
            WidgetType::EditBox => match &frame.widget_data {
                Some(WidgetData::EditBox(edit)) if edit.multi_line => {
                    TextEdit::new_alloc().upcast()
                }
                _ => LineEdit::new_alloc().upcast(),
            },
            WidgetType::FontString => {
                if font_string_markup::uses_colored_text(frame) {
                    RichTextLabel::new_alloc().upcast()
                } else {
                    Label::new_alloc().upcast()
                }
            }
            other => {
                return Err(format!(
                    "Unconverted native widget {other:?}: {}",
                    frame.name.as_deref().unwrap_or("unnamed")
                ));
            }
        };
        node.set_name(
            frame
                .name
                .as_deref()
                .unwrap_or(&format!("Frame{}", frame.id)),
        );
        let mut parts = Control::new_alloc();
        parts.set_name(PARTS_NODE);
        parts.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
        // Parts draw behind the frame's own control content (label/edit text) and children.
        parts.set_draw_behind_parent(true);
        node.add_child(&parts);
        if game_engine_ui_model::selection_list::is_selection_row(registry, frame) {
            node.set_focus_mode(godot::classes::control::FocusMode::ALL);
            node.connect(
                "focus_entered",
                &emit(&self.pending, UiInput::Focus(frame.id)),
            );
            node.connect(
                "focus_exited",
                &emit(&self.pending, UiInput::Blur(frame.id)),
            );
            connect_selection_activation(&self.pending, frame.id, &mut node);
        }
        self.connect_input(frame, &mut node);
        if node.get_mouse_filter() == godot::classes::control::MouseFilter::STOP {
            connect_pointer_down(&self.pending, frame.id, &mut node);
        }
        Ok(node)
    }

    fn connect_input(&self, frame: &Frame, node: &mut Gd<Control>) {
        let pending = &self.pending;
        match frame.widget_type {
            WidgetType::Button
                if frame.onclick.as_deref().is_some_and(|action| {
                    action.starts_with("bank_slot:")
                        || action.starts_with(game_engine_ui_model::guild_bank_frame_component::ACTION_TAB_PREFIX)
                        || action.starts_with("guild:member:")
                        || action.starts_with("guild:news_entry:")
                        || action.starts_with("guild:perk:")
                        || action.starts_with("mount:select:")
                        || action.starts_with(
                            game_engine_ui_collections::mount_journal::RANDOM_FAVORITE_MOUNT_ACTION,
                        )
                        || action.starts_with("profession:select:")
                        || action.starts_with("profession:favorite-select:")
                        || action.starts_with("journal:activity:")
                        || action.starts_with("transmog:outfit:")
                        || action.starts_with(game_engine_ui_collections::toybox::USE_PREFIX)
                        || action.starts_with(
                            game_engine_ui_player_spells::spellbook_frame_component::ACTION_SPELLBOOK_CAST,
                        )
                }) =>
            {
                // Cursor sources need press coordinates; guild rows also need right-clicks.
                // Release decides click vs drag for cursor sources.
                connect_frame_click(pending, frame.id, node);
                node.connect(
                    "mouse_entered",
                    &emit(pending, UiInput::Hover(frame.id, true)),
                );
                node.connect(
                    "mouse_exited",
                    &emit(pending, UiInput::Hover(frame.id, false)),
                );
            }
            WidgetType::Button
                if frame
                    .onclick
                    .as_deref()
                    .is_some_and(|action| action.starts_with("housing:placed-list:select:")) =>
            {
                connect_button(pending, frame.id, node);
                // Retail entries register both LeftButtonUp and RightButtonUp.
                connect_placed_list_context(pending, frame.id, node);
            }
            WidgetType::Button
                if frame
                    .onclick
                    .as_deref()
                    .is_some_and(|action| action.starts_with("housing:place:")) =>
            {
                connect_button(pending, frame.id, node);
                connect_housing_storage_drag(pending, frame.id, node);
            }
            WidgetType::Button
                if frame.onclick.as_deref() == Some(game_engine_ui_survival::needs_hud_component::WATERSKIN_ACTION) =>
            {
                connect_button(pending, frame.id, node);
                connect_right_release(pending, frame.id, node);
            }
            WidgetType::Button => connect_button(pending, frame.id, node),
            WidgetType::EditBox => connect_edit_box(pending, frame, node),
            WidgetType::Slider => connect_slider(pending, &self.slider_capture, frame.id, node),
            // Frames, textures and font strings with an `onclick` click as in the Bevy
            // toolkit (tracker minimize buttons, minimap zone text and zoom buttons).
            _ if frame
                .name
                .as_deref()
                .is_some_and(|name| name.starts_with("BuffButton"))
                && frame
                    .onclick
                    .as_ref()
                    .is_some_and(|action| !action.is_empty()) =>
            {
                connect_right_release(pending, frame.id, node);
            }
            _ if frame.onclick.is_some() => connect_frame_click(pending, frame.id, node),
            _ => {}
        }
    }

    /// The cached font; a font that fails to load is reported once and text keeps
    /// Godot's default font.
    fn font(&mut self, font: GameFont) -> Option<Gd<godot::classes::FontFile>> {
        self.fonts
            .entry(font)
            .or_insert_with(|| {
                assets::load_font(font)
                    .inspect_err(|error| report_once(error))
                    .ok()
            })
            .clone()
    }

    /// Cached decoded source and atlas region; dynamic textures are re-read every time.
    /// Art that fails to load is reported once and draws absent, as in the Bevy client;
    /// `Loading` while its file is decoded. Atlas names resolve under the active skin, so
    /// the skin is part of their key.
    fn source(&mut self, source: &TextureSource, registry: &FrameRegistry) -> Art {
        let key = match source {
            TextureSource::Atlas(_) => format!("{source:?}/{:?}", atlas::thread_skin()),
            _ => format!("{source:?}"),
        };
        if let Some(loaded) = self.textures.get(&key) {
            return loaded.clone().map_or(Art::Absent, Art::Ready);
        }
        let loaded = match assets::load_source(source, registry) {
            Ok(None) => return Art::Loading,
            Ok(Some(loaded)) => Some(loaded),
            Err(error) => {
                report_once(&format!("UI texture {source:?}: {error}"));
                None
            }
        };
        if !matches!(source, TextureSource::Dynamic(_)) {
            self.textures.insert(key, loaded.clone());
        }
        loaded.map_or(Art::Absent, Art::Ready)
    }

    pub(super) fn waiting_for_art(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Lay out and draw again the frames waiting for art once more files have arrived.
    pub fn draw_arrived_textures(&mut self, registry: &mut FrameRegistry) -> Result<(), String> {
        let arrived = assets::arrived_file_textures();
        if arrived == self.arrived || self.waiting.is_empty() {
            self.arrived = arrived;
            return Ok(());
        }
        self.arrived = arrived;
        for id in std::mem::take(&mut self.waiting) {
            self.visuals.remove(&id);
        }
        self.sync(registry)
    }

    fn update_node(
        &mut self,
        frame: &Frame,
        rect: &LayoutRect,
        bounds: &HashMap<u64, LayoutRect>,
        registry: &FrameRegistry,
    ) -> Result<(), String> {
        let mut node = self.nodes[&frame.id].clone();
        // Reconcile pointer policy when a disabled breadcrumb becomes actionable.
        // Shared dropdown chrome is passive; its owner receives pointer events.
        let passive_dropdown_art = frame.onclick.is_none()
            && matches!(&frame.widget_data, Some(WidgetData::Button(button))
                if matches!(button.normal_texture.as_ref().map(|texture| &texture.source), Some(TextureSource::Atlas(atlas))
                    if atlas.starts_with("common-dropdown-")));
        node.set_mouse_filter(if passive_dropdown_art {
            godot::classes::control::MouseFilter::IGNORE
        } else if frame.mouse_enabled {
            godot::classes::control::MouseFilter::STOP
        } else {
            godot::classes::control::MouseFilter::IGNORE
        });
        let parent = frame.parent_id.and_then(|id| bounds.get(&id));
        let origin = parent.map_or(Vector2::ZERO, |rect| Vector2::new(rect.x, rect.y));
        // Godot snaps every control to whole pixels on its own. A turned texture's rect
        // lies between pixels when its sides differ by an odd amount, so its node takes
        // the whole part and the turned image the rest: the image is snapped once, as drawn.
        let position = Vector2::new(rect.x, rect.y) - origin;
        let whole = if layout::is_turned(frame) {
            position.floor()
        } else {
            position
        };
        node.set_position(whole);
        node.set_size(Vector2::new(rect.width, rect.height));
        node.set_visible(
            frame.visible
                && game_engine_ui_model::selection_list::highlight_layer_shown(registry, frame),
        );
        // ScrollBox clips rows; journal and LFD panes clip authored art
        // to its XML parent rather than stretching it to fit.
        node.set_clip_contents(frame.name.as_ref().is_some_and(|name| {
            registry.scroll_lists.get(name).is_some()
                || matches!(
                    name.as_str(),
                    "LFDParentFrame"
                        | "LFDParentFrameInset"
                        | "EncounterJournalInstanceSelect"
                        | "EncounterJournalInstanceFrame"
                        | "EncounterJournalModelScene"
                        | "EncounterJournalTutorialsFrame"
                        | "EncounterJournalSuggestedFrame"
                        | "EncounterJournalMonthlyActivitiesFrame"
                        | "JourneyRenownTrackClip"
                        | "QuestMapRewardsFrameContainer"
                )
        }));
        node.set_modulate(Color::from_rgba(1.0, 1.0, 1.0, frame.alpha));
        node.set_z_as_relative(false);
        let mut visual = FrameVisual {
            images: parts::project_images(frame, rect.width, rect.height),
            text: parts::project_button_text(frame),
        };
        let disabled_stepper = stepper_art_is_disabled(frame, registry);
        for part in &mut visual.images {
            part.desaturated |= disabled_stepper;
            part.rect[0] += position.x - whole.x;
            part.rect[1] += position.y - whole.y;
        }
        // A dynamic texture keeps its source when its pixels change. A frame is dirtied for
        // other reasons too (a relayout), so compare the pixels last drawn.
        let dynamic = dynamic_textures(&visual, registry);
        let dynamic_redraw = self.dynamic_drawn.get(&frame.id) != Some(&dynamic);
        if dynamic_redraw || self.visuals.get(&frame.id) != Some(&visual) {
            let fit = self
                .fitted_artwork
                .filter(|artwork| frame.name.as_deref() == Some(artwork.frame))
                .map(|artwork| artwork.fit);
            if self.sync_parts(&node, &visual, registry, fit)? {
                self.waiting.insert(frame.id);
            } else {
                self.waiting.remove(&frame.id);
            }
            self.visuals.insert(frame.id, visual);
            self.dynamic_drawn.insert(frame.id, dynamic);
        }
        // The track mask stays fixed while scrolling moves unchanged level art.
        if super::journeys_track_mask::apply(&node, frame, rect, registry)? {
            self.waiting.insert(frame.id);
        }
        match &frame.widget_data {
            Some(WidgetData::Button(button)) => {
                let mut hit_button = node.cast::<RegistryButton>();
                hit_button.bind_mut().hit_rect_insets = frame.hit_rect_insets;
                let mut button_node = hit_button.upcast::<Button>();
                button_node.set_disabled(!button.enabled || button.state == ButtonState::Disabled);
            }
            Some(WidgetData::EditBox(edit)) => self.update_editbox(node, edit, rect)?,
            Some(WidgetData::FontString(text)) => {
                self.update_font_string(node, text, frame, rect)?
            }
            None | Some(WidgetData::Texture(_)) | Some(WidgetData::Slider(_)) => {}
            Some(other) => {
                return Err(format!(
                    "Unconverted native widget data {other:?}: {}",
                    frame.name.as_deref().unwrap_or("unnamed")
                ));
            }
        }
        Ok(())
    }

    /// Rebuild `node`'s parts; `true` when art of a part is still loading.
    fn sync_parts(
        &mut self,
        node: &Gd<Control>,
        visual: &FrameVisual,
        registry: &FrameRegistry,
        fit: Option<ArtworkFit>,
    ) -> Result<bool, String> {
        crate::rebuild_guard::count_detail(crate::rebuild_guard::Rebuild::UiTree, 1, || {
            Some(crate::rebuild_guard::node_label(node))
        });
        let mut loading = false;
        let mut container = node.get_node_as::<Control>(PARTS_NODE);
        for mut child in container.get_children().iter_shared() {
            container.remove_child(&child);
            child.queue_free();
        }
        for (index, part) in visual.images.iter().enumerate() {
            let (mut control, part_loading) = self.image_part(part, registry)?;
            loading |= part_loading;
            control.set_name(&format!("Part{index}"));
            control.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
            let bounds = part_bounds(&control, part.rect, fit);
            control.set_position(bounds.position);
            control.set_size(bounds.size);
            if part.rotation != 0.0 {
                // Registry rotation is counter-clockwise; Godot controls turn clockwise.
                control.set_pivot_offset(Vector2::new(part.rect[2], part.rect[3]) / 2.0);
                control.set_rotation(-part.rotation);
            }
            if part.additive {
                let mut material = godot::classes::CanvasItemMaterial::new_gd();
                material.set_blend_mode(godot::classes::canvas_item_material::BlendMode::ADD);
                control.set_material(&material);
            }
            loading |= super::castbar_fx::apply_masks(
                node,
                &mut control,
                registry,
                part.rotation,
                part.additive,
            )?;
            loading |= super::housing_glow::apply_mask(node, &mut control, registry)?;
            if part.overlay {
                control.set_z_as_relative(false);
                control.set_z_index(OVERLAY_Z);
            }
            container.add_child(&control);
        }
        if let Some(text) = &visual.text {
            let mut label = Label::new_alloc();
            label.set_name("Text");
            label.set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);
            label.set_anchors_preset(godot::classes::control::LayoutPreset::FULL_RECT);
            let font = self.font(text.font);
            self.style_label(&mut label, text, font.as_ref());
            container.add_child(&label);
            label.set_size(node.get_size());
        }
        Ok(loading)
    }

    /// The control drawing `part`, and whether its art is still loading.
    fn image_part(
        &mut self,
        part: &ImagePart,
        registry: &FrameRegistry,
    ) -> Result<(Gd<Control>, bool), String> {
        let Some(source) = &part.source else {
            let mut rect = ColorRect::new_alloc();
            rect.set_color(color(part.color));
            return Ok((rect.upcast(), false));
        };
        let mut rect = TextureRect::new_alloc();
        rect.set_expand_mode(godot::classes::texture_rect::ExpandMode::IGNORE_SIZE);
        rect.set_stretch_mode(godot::classes::texture_rect::StretchMode::SCALE);
        rect.set_self_modulate(color(part.color));
        if part.desaturated {
            // MinimalScrollBar.lua:10 / ButtonStateBehavior.lua:111-127 desaturates
            // the sampled arrow image. A grey vertex tint would leave its hue intact.
            let mut shader = godot::classes::Shader::new_gd();
            shader.set_code("shader_type canvas_item; void fragment() { COLOR.rgb = vec3(dot(COLOR.rgb, vec3(0.299, 0.587, 0.114))); }");
            let mut material = crate::rebuild_guard::new_shader_material();
            material.set_shader(&shader);
            rect.set_material(&material);
        }
        // Missing art, and art still loading, leaves the part empty.
        let art = self.source(source, registry);
        if let Art::Ready((image, region)) = &art {
            let (crop, flip_x, flip_y) = parts::crop_rect(&part.crop, *region);
            let subpixel_crop = crop[2] < 1.0 || crop[3] < 1.0;
            if subpixel_crop || part.tiling.iter().any(|tile| *tile) {
                apply_atlas_sampling(&mut rect, image, crop, part);
            } else {
                rect.set_texture(&assets::sub_texture(image, crop));
            }
            rect.set_flip_h(flip_x);
            rect.set_flip_v(flip_y);
        }
        Ok((rect.upcast(), matches!(art, Art::Loading)))
    }

    /// `font` is the label's resolved font: one font override per update, so an
    /// unchanged label sets no theme override.
    fn style_label(
        &mut self,
        label: &mut Gd<Label>,
        text: &TextPart,
        font: Option<&Gd<godot::classes::FontFile>>,
    ) {
        label.set_text(&text.content);
        label.set_horizontal_alignment(horizontal(text.justify_h));
        label.set_vertical_alignment(vertical(text.justify_v));
        if let Some(font) = font {
            label.change_theme_font_override("font", font);
        }
        label.change_theme_font_size_override("font_size", text.font_size as i32);
        label.change_theme_color_override("font_color", color(text.color));
        let mut control = label.clone().upcast::<Control>();
        apply_text_effects(&mut control, text.outline, text.shadow);
    }

    fn update_editbox(
        &mut self,
        mut node: Gd<Control>,
        data: &ui_toolkit::widgets::edit_box::EditBoxData,
        rect: &LayoutRect,
    ) -> Result<(), String> {
        if data.multi_line {
            update_multiline_edit(node.clone().cast::<TextEdit>(), &data.text);
        } else {
            update_single_line_edit(node.clone().cast::<LineEdit>(), data);
            // Godot's default minimum (4 × 'M') widens narrow edits past their authored
            // rect (copper 48 → 51.3); Retail EditBoxes take only their XML width.
            node.change_theme_constant_override("minimum_character_width", 0);
        }
        if let Some(font) = self.font(data.font) {
            node.change_theme_font_override("font", &font);
        }
        node.change_theme_font_size_override("font_size", data.font_size as i32);
        node.change_theme_color_override("font_color", color(data.text_color));
        // Original caret: 2px, drawn in the edit text color.
        node.change_theme_color_override("caret_color", color(data.text_color));
        node.change_theme_constant_override("caret_width", 2);
        let mut style = crate::rebuild_guard::new_style_box::<StyleBoxEmpty>();
        for (side, inset) in [
            (godot::builtin::Side::LEFT, data.text_insets[0]),
            (godot::builtin::Side::RIGHT, data.text_insets[1]),
            (godot::builtin::Side::TOP, data.text_insets[2]),
            (godot::builtin::Side::BOTTOM, data.text_insets[3]),
        ] {
            style.set_content_margin(side, inset);
        }
        // LineEdit::get_minimum_size takes max(normal, read_only) even while
        // editable. Leaving read_only themed inflated the journal's20px box to23px.
        for state in ["normal", "focus", "read_only"] {
            node.change_theme_stylebox_override(state, &style);
        }
        // Apply authored bounds after the font/border theme, not the default theme's minimum.
        // Labels use the same ordering; otherwise small copper inputs retain their creation size.
        node.set_size(Vector2::new(rect.width, rect.height));
        Ok(())
    }

    fn resolve_font_string(
        &mut self,
        data: &ui_toolkit::widgets::font_string::FontStringData,
        frame: &Frame,
        line_count: usize,
    ) -> Result<
        (
            Gd<godot::classes::FontFile>,
            ui_toolkit::font_line_metrics::FontLineMetrics,
        ),
        String,
    > {
        let font = self
            .font(data.font)
            .ok_or_else(|| format!("Cannot load FontString font {:?}", data.font))?;
        self.font_lines.resolve(
            &font,
            data,
            self.pixels_per_ui * frame.effective_scale,
            line_count,
        )
    }

    fn update_label(
        &mut self,
        mut node: Gd<Label>,
        data: &ui_toolkit::widgets::font_string::FontStringData,
        frame: &Frame,
        rect: &LayoutRect,
    ) -> Result<(), String> {
        // Godot 4.7 autowrap shapes against the maximum width, not set_size alone.
        let maximum_width = if frame.width == Dimension::Auto {
            -1.0
        } else {
            rect.width
        };
        let fixed_rectangle = frame.width != Dimension::Auto && frame.height != Dimension::Auto;
        let bounded_wrapping = data.word_wrap && data.max_lines.is_some_and(|lines| lines > 1);
        let fit_multiline = fixed_rectangle && data.text.contains('\n');
        // Preserve single-line captions whose allocation exceeds authored height;
        // multiline rectangles select lines without clipping glyphs to that rectangle.
        let maximum_height = if fit_multiline { rect.height } else { -1.0 };
        node.set_custom_maximum_size(Vector2::new(maximum_width, maximum_height));
        let (font, metrics) = self.resolve_font_string(data, frame, 0)?;
        let text = TextPart {
            content: data.text.clone(),
            font: data.font,
            font_size: data.font_size,
            color: data.color,
            justify_h: data.justify_h,
            justify_v: data.justify_v,
            outline: data.outline,
            shadow: data.shadow_color.map(|color| (color, data.shadow_offset)),
        };
        self.style_label(&mut node, &text, Some(&font));
        // FONT_POSITIVE_SPACING_GAP_TRUNCATION: integer native theme loses fractional
        // positive gaps; toolkit intrinsic allocation remains exact. Current census:0.
        node.change_theme_constant_override("line_spacing", metrics.spacing_ui as i32);
        // A fixed FontString whose height holds no second line stays on one line and cuts
        // the rest with an ellipsis, as WoW does: Retail's 32×10 action button `HotKey`
        // (`ActionButtonTemplate.xml:85-91`) draws "Middle Mouse" on one truncated line
        // ending in "…". Godot's plain `TRIM_ELLIPSIS` drops the ellipsis when fewer than six
        // characters would remain, which in a 32-wide hotkey is always; the `_FORCE` mode
        // adds it however short the rest.
        let short_rectangle = fixed_rectangle && rect.height < 2.0 * data.font_size;
        let multiline = fit_multiline || bounded_wrapping;
        let explicit_single_line = data.max_lines == Some(1) && !data.word_wrap;
        let one_line = (short_rectangle || explicit_single_line) && !multiline;
        let (wrap, overrun) = if one_line {
            (AutowrapMode::OFF, OverrunBehavior::TRIM_ELLIPSIS_FORCE)
        } else if frame.width == Dimension::Auto {
            (AutowrapMode::OFF, OverrunBehavior::NO_TRIMMING)
        } else {
            (AutowrapMode::WORD, OverrunBehavior::NO_TRIMMING)
        };
        node.set_autowrap_mode(wrap);
        node.set_max_lines_visible(data.max_lines.map_or(-1, |lines| lines as i32));
        node.set_text_overrun_behavior(overrun);
        let fit_wrapped = fixed_rectangle && bounded_wrapping && node.get_line_count() > 1;
        if fit_multiline || fit_wrapped {
            // WoW's bounded FontString keeps its authored height, also after automatic wrapping.
            node.set_custom_maximum_size(Vector2::new(maximum_width, rect.height));
            // Select visible lines using the authored height; never squeeze their gaps.
        }
        // Styling can raise Control's minimum size before tighter spacing lowers it.
        // Restore layout bounds, never the already-clamped native Control size.
        node.set_size(Vector2::new(rect.width, rect.height));
        Ok(())
    }
}

/// Whether `at` falls outside an ancestor of `node` that clips its children: the clipped
/// part of a frame takes no pointer input, as Godot's own picking skips it.
fn clipped_out(node: &Gd<Control>, at: Vector2) -> bool {
    let mut parent = node.get_parent();
    while let Some(next) = parent {
        if let Ok(control) = next.clone().try_cast::<Control>()
            && control.is_clipping_contents()
            && !control.get_global_rect().contains_point(at)
        {
            return true;
        }
        parent = next.get_parent();
    }
    false
}

#[cfg(test)]
#[path = "projection_spacing_tests.rs"]
mod spacing_tests;

/// Input-only native button: registry parts draw every visual state.
fn flat_button() -> Gd<Button> {
    let mut button = RegistryButton::new_alloc().upcast::<Button>();
    button.set_focus_mode(godot::classes::control::FocusMode::NONE);
    let empty = crate::rebuild_guard::new_style_box::<StyleBoxEmpty>();
    for state in [
        "normal",
        "hover",
        "pressed",
        "disabled",
        "focus",
        "hover_pressed",
    ] {
        button.change_theme_stylebox_override(state, &empty);
    }
    button
}

fn horizontal(justify: JustifyH) -> HorizontalAlignment {
    match justify {
        JustifyH::Left => HorizontalAlignment::LEFT,
        JustifyH::Center => HorizontalAlignment::CENTER,
        JustifyH::Right => HorizontalAlignment::RIGHT,
    }
}

fn vertical(justify: JustifyV) -> VerticalAlignment {
    match justify {
        JustifyV::Top => VerticalAlignment::TOP,
        JustifyV::Middle => VerticalAlignment::CENTER,
        JustifyV::Bottom => VerticalAlignment::BOTTOM,
    }
}

/// The current pixels of each dynamic texture `visual` draws, in part order.
fn dynamic_textures(visual: &FrameVisual, registry: &FrameRegistry) -> Vec<DynamicTexture> {
    visual
        .images
        .iter()
        .filter_map(|part| match part.source {
            Some(TextureSource::Dynamic(id)) => registry.dynamic_texture(id).cloned(),
            _ => None,
        })
        .collect()
}

fn depth(registry: &FrameRegistry, id: u64) -> usize {
    let mut depth = 0;
    let mut parent = registry.parent_of(id);
    while let Some(id) = parent {
        depth += 1;
        parent = registry.parent_of(id);
    }
    depth
}

fn apply_text_effects(
    node: &mut Gd<Control>,
    outline: Outline,
    shadow: Option<([f32; 4], [f32; 2])>,
) {
    let outline = match outline {
        Outline::None => 0,
        Outline::Outline => 2,
        Outline::ThickOutline => 4,
    };
    node.change_theme_constant_override("outline_size", outline);
    node.change_theme_color_override("font_outline_color", Color::from_rgba(0.0, 0.0, 0.0, 1.0));
    // FontString shadows use x right, y up; Godot's y is down.
    let (shadow_color, [x, y]) = shadow.unwrap_or(([0.0; 4], [0.0, 0.0]));
    node.change_theme_color_override("font_shadow_color", color(shadow_color));
    node.change_theme_constant_override("shadow_offset_x", x.round() as i32);
    node.change_theme_constant_override("shadow_offset_y", (-y).round() as i32);
}

fn color([r, g, b, a]: [f32; 4]) -> Color {
    Color::from_rgba(r, g, b, a)
}

#[derive(Clone, Copy)]
struct SliderCapture {
    id: u64,
    x: f32,
    width: f32,
}

fn slider_percent(pointer_x: f32, x: f32, width: f32) -> f32 {
    ((pointer_x - x) / width.max(f32::EPSILON)).clamp(0.0, 1.0)
}

fn connect_slider(
    pending: &PendingInputs,
    capture: &Rc<RefCell<Option<SliderCapture>>>,
    id: u64,
    node: &mut Gd<Control>,
) {
    let pending = pending.clone();
    let capture = capture.clone();
    let control = node.clone();
    let callback = Callable::from_fn("registry-slider-gui-input", move |args| {
        let Some(button) = args
            .first()
            .and_then(|event| event.try_to::<Gd<InputEventMouseButton>>().ok())
        else {
            return;
        };
        if button.get_button_index() != godot::global::MouseButton::LEFT || !button.is_pressed() {
            return;
        }
        let rect = control.get_global_rect();
        *capture.borrow_mut() = Some(SliderCapture {
            id,
            x: rect.position.x,
            width: rect.size.x,
        });
        pending.push(UiInput::Slider(
            id,
            slider_percent(button.get_global_position().x, rect.position.x, rect.size.x),
        ));
    });
    node.connect("gui_input", &callback);
}

fn emit(pending: &PendingInputs, input: UiInput) -> Callable {
    let pending = pending.clone();
    Callable::from_fn("registry-input", move |_| pending.push(input.clone()))
}

fn left_pointer_release(event: &Gd<InputEvent>) -> Option<Gd<InputEventMouseButton>> {
    let button = event.clone().try_cast::<InputEventMouseButton>().ok()?;
    let left = button.get_button_index() == godot::global::MouseButton::LEFT;
    let released = !button.is_pressed();
    (left && released).then_some(button)
}

/// Original cursor hit policy walks from the mouse-enabled frame to its action.
pub(crate) fn frame_click_action(registry: &FrameRegistry, mut id: u64) -> Option<String> {
    loop {
        let frame = registry.get(id)?;
        if let Some(action) = frame.onclick.as_ref() {
            return (!action.is_empty()).then(|| action.clone());
        }
        id = frame.parent_id?;
    }
}

fn connect_pointer_down(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let callback = Callable::from_fn("registry-pointer-down", move |args| {
        let left_press = args
            .first()
            .and_then(|event| event.try_to::<Gd<InputEventMouseButton>>().ok())
            .is_some_and(|event| {
                event.is_pressed() && event.get_button_index() == godot::global::MouseButton::LEFT
            });
        if left_press {
            pending.push(UiInput::PointerDown(id));
        }
    });
    node.connect("gui_input", &callback);
}

/// Retail aura buttons register `RightButtonUp`, not a press or a left-click.
fn connect_right_release(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let callback = Callable::from_fn("registry-right-release", move |args| {
        let Some(event) = args
            .first()
            .and_then(|event| event.try_to::<Gd<InputEventMouseButton>>().ok())
        else {
            return;
        };
        if let Some(input) = buff_cancel_input(
            id,
            event.get_button_index(),
            event.is_pressed(),
            event.is_shift_pressed(),
        ) {
            pending.push(input);
        }
    });
    node.connect("gui_input", &callback);
}

pub(super) fn buff_cancel_input(
    id: u64,
    button: godot::global::MouseButton,
    pressed: bool,
    shift: bool,
) -> Option<UiInput> {
    let right_release = button == godot::global::MouseButton::RIGHT && !pressed;
    right_release.then_some(UiInput::AltClick {
        id,
        right: true,
        shift,
    })
}

pub(super) fn placed_list_context_input(
    id: u64,
    button: godot::global::MouseButton,
    pressed: bool,
    shift: bool,
    at: Vector2,
) -> Option<UiInput> {
    let right_release = button == godot::global::MouseButton::RIGHT && !pressed;
    right_release.then_some(UiInput::FrameAltClick {
        id,
        right: true,
        shift,
        at,
    })
}

fn connect_placed_list_context(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let callback = Callable::from_fn("registry-placed-list-context", move |args| {
        let Some(event) = args
            .first()
            .and_then(|event| event.try_to::<Gd<InputEventMouseButton>>().ok())
        else {
            return;
        };
        if let Some(input) = placed_list_context_input(
            id,
            event.get_button_index(),
            event.is_pressed(),
            event.is_shift_pressed(),
            event.get_global_position(),
        ) {
            pending.push(input);
        }
    });
    node.connect("gui_input", &callback);
}

/// Godot's native drag recognizer supplies OnDragStart; no invented Retail threshold.
fn connect_housing_storage_drag(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let instance = node.instance_id();
    let get = Callable::from_fn("housing-storage-drag-start", move |_| {
        let Ok(control) = Gd::<Control>::try_from_instance_id(instance) else {
            return Variant::nil();
        };
        let Ok(button) = control.try_cast::<godot::classes::BaseButton>() else {
            return Variant::nil();
        };
        if button.is_disabled() {
            return Variant::nil();
        }
        pending.push(UiInput::HousingDecorDragStart(id));
        (id as i64).to_variant()
    });
    // World placement is resolved against authored ground in GameClient, not a UI drop target.
    let can_drop = Callable::from_fn("housing-storage-ui-drop-disabled", |_| false);
    let drop = Callable::from_fn("housing-storage-ui-drop-unused", |_| {});
    node.set_drag_forwarding(&get, &can_drop, &drop);
}

fn connect_frame_click(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let callback = Callable::from_fn("registry-frame-gui-input", move |args| {
        let Some(event) = args
            .first()
            .and_then(|event| event.try_to::<Gd<InputEventMouseButton>>().ok())
            .filter(|event| event.is_pressed())
        else {
            return;
        };
        let right = event.get_button_index() == godot::global::MouseButton::RIGHT;
        let left = event.get_button_index() == godot::global::MouseButton::LEFT;
        let shift = event.is_shift_pressed();
        let input = match (left, right) {
            (true, _) if !shift => UiInput::FrameClick {
                id,
                at: event.get_global_position(),
            },
            (true, _) | (_, true) => UiInput::AltClick { id, right, shift },
            _ => return,
        };
        pending.push(input);
    });
    node.connect("gui_input", &callback);
}

/// Keyboard focus reaches a row only from the keyboard. As in Retail, a pointer press leaves
/// no focus behind (Godot grabs it before `gui_input`), so Enter still opens chat afterwards.
fn connect_selection_activation(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    let pending = pending.clone();
    let mut control = node.clone();
    node.connect(
        "gui_input",
        &Callable::from_fn("selection-row-activate", move |args| {
            let Some(event) = args.first() else {
                return;
            };
            if event
                .try_to::<Gd<InputEventMouseButton>>()
                .is_ok_and(|button| button.is_pressed())
            {
                control.release_focus();
                return;
            }
            let Ok(key) = event.try_to::<Gd<godot::classes::InputEventKey>>() else {
                return;
            };
            if key.is_pressed()
                && !key.is_echo()
                && matches!(
                    key.get_keycode(),
                    godot::global::Key::ENTER | godot::global::Key::SPACE
                )
            {
                pending.push(UiInput::Click(id));
                control.accept_event();
            }
        }),
    );
}

fn connect_button(pending: &PendingInputs, id: u64, node: &mut Gd<Control>) {
    for (signal, input) in [
        ("pressed", UiInput::Click(id)),
        ("mouse_entered", UiInput::Hover(id, true)),
        ("mouse_exited", UiInput::Hover(id, false)),
        ("button_down", UiInput::Press(id)),
        ("button_up", UiInput::Release(id)),
    ] {
        node.connect(signal, &emit(pending, input));
    }
}

fn connect_edit_box(pending: &PendingInputs, frame: &Frame, node: &mut Gd<Control>) {
    let id = frame.id;
    let journal_search =
        frame.name.as_deref() == Some(game_engine_ui_adventure::adventure_guide::SEARCH);
    let achievement_search = frame.name.as_deref() == Some("AchievementSearchBox");
    let text_pending = pending.clone();
    let Some(WidgetData::EditBox(data)) = &frame.widget_data else {
        return;
    };
    let text_changed = if data.multi_line {
        if frame.name.as_deref() == Some("TalentLoadoutCodeInput") {
            let keys = talent_import_keys(pending.clone(), node.clone());
            node.connect("gui_input", &keys);
        }
        let mut editor = node.clone().cast::<TextEdit>();
        let max_letters = data.max_letters;
        Callable::from_fn("registry-multiline-text-changed", move |_| {
            let text = read_limited_multiline_text(&mut editor, max_letters);
            text_pending.push(UiInput::Text(id, text));
        })
    } else {
        if achievement_search
            || matches!(
                frame.name.as_deref(),
                Some("TalentSearchBox" | "TalentLoadoutNameInput" | "EncounterJournalSearchBox")
            )
        {
            let submit_pending = pending.clone();
            let mut edit = node.clone();
            // Journal/Achievement searches keep editing on no-op Enter;
            // only a committed selection owns native focus release.
            let release_on_submit = !(journal_search || achievement_search);
            if !release_on_submit {
                let mut search = node.clone().cast::<LineEdit>();
                search.set_keep_editing_on_text_submit(true);
            }
            node.connect(
                "text_submitted",
                &Callable::from_fn("registry-search-submit", move |_| {
                    submit_pending.push(UiInput::Submit);
                    if release_on_submit {
                        edit.release_focus();
                    }
                }),
            );
            if achievement_search
                || matches!(
                    frame.name.as_deref(),
                    Some("TalentSearchBox" | "EncounterJournalSearchBox")
                )
            {
                let keys = search_preview_keys(pending.clone(), node.clone());
                node.connect("gui_input", &keys);
            }
        } else if !is_housing_search_field(frame.name.as_deref()) {
            node.connect("text_submitted", &emit(pending, UiInput::Submit));
        }
        Callable::from_fn("registry-text-changed", move |args| {
            if let Some(text) = args.first() {
                text_pending.push(UiInput::Text(id, text.to::<GString>().to_string()));
            }
        })
    };
    node.connect("text_changed", &text_changed);
    node.connect("focus_entered", &emit(pending, UiInput::Focus(id)));
    node.connect("focus_exited", &emit(pending, UiInput::Blur(id)));
    let guild_field = frame
        .name
        .as_deref()
        .and_then(game_engine_ui_model::guild_control::input_action)
        .is_some();
    let owns_escape =
        journal_search || frame.name.as_deref() == Some(game_engine_ui_model::guild_chat::EDITOR);
    let keys = if guild_field {
        release_guild_field_focus(node.clone(), pending.clone(), id)
    } else if is_housing_search_field(frame.name.as_deref()) {
        release_housing_search_focus(node.clone())
    } else {
        release_focus_on_escape(node.clone(), owns_escape)
    };
    node.connect("gui_input", &keys);
}

fn update_single_line_edit(
    mut node: Gd<LineEdit>,
    data: &ui_toolkit::widgets::edit_box::EditBoxData,
) {
    let max_length = data.max_letters.unwrap_or(0) as i32;
    if node.get_max_length() != max_length {
        // Godot's setter rewrites the text and resets the caret, even for the same limit.
        node.set_max_length(max_length);
    }
    if node.get_text().to_string() != data.text {
        node.set_text(&data.text);
        node.set_caret_column(data.text.chars().count() as i32);
    }
    node.set_secret(data.password);
}

fn update_multiline_edit(mut node: Gd<TextEdit>, text: &str) {
    node.set_line_wrapping_mode(godot::classes::text_edit::LineWrappingMode::BOUNDARY);
    if node.get_text().to_string() != text {
        node.set_text(text);
        move_multiline_caret_to_end(&mut node);
    }
}

fn move_multiline_caret_to_end(node: &mut Gd<TextEdit>) {
    let last_line = node.get_line_count() - 1;
    node.set_caret_line(last_line);
    let column = node.get_line(last_line).to_string().chars().count() as i32;
    node.set_caret_column(column);
}

fn read_limited_multiline_text(node: &mut Gd<TextEdit>, max_letters: Option<u32>) -> String {
    let text = node.get_text().to_string();
    let Some(max) = max_letters else { return text };
    let limited: String = text.chars().take(max as usize).collect();
    if limited != text {
        node.set_block_signals(true);
        node.set_text(&limited);
        move_multiline_caret_to_end(node);
        node.set_block_signals(false);
    }
    limited
}

/// The original login clears edit focus on Escape; LineEdit keeps it by default.
/// Retail ImportControl.OnEnterPressed submits, not a newline in the code.
fn talent_import_keys(pending: PendingInputs, mut edit: Gd<Control>) -> Callable {
    Callable::from_fn("talent-import-submit", move |args| {
        let submitted = args
            .first()
            .and_then(|event| event.try_to::<Gd<godot::classes::InputEventKey>>().ok())
            .is_some_and(|key| {
                key.is_pressed()
                    && matches!(
                        key.get_keycode(),
                        godot::global::Key::ENTER | godot::global::Key::KP_ENTER
                    )
            });
        if submitted {
            pending.push(UiInput::Submit);
            edit.accept_event();
        }
    })
}

fn search_preview_keys(pending: PendingInputs, mut edit: Gd<Control>) -> Callable {
    Callable::from_fn("registry-search-preview-keys", move |args| {
        let Some(key) = args
            .first()
            .and_then(|event| event.try_to::<Gd<godot::classes::InputEventKey>>().ok())
        else {
            return;
        };
        if !key.is_pressed() {
            return;
        }
        let step = match key.get_keycode() {
            godot::global::Key::UP => -1,
            godot::global::Key::DOWN => 1,
            _ => return,
        };
        pending.push(UiInput::SearchPreviewStep(step));
        edit.accept_event();
    })
}

fn is_housing_search_field(name: Option<&str>) -> bool {
    matches!(
        name,
        Some("HouseEditorStorageSearchBox" | "HousingCatalogSearchBox")
    )
}

fn release_housing_search_focus(mut edit: Gd<Control>) -> Callable {
    Callable::from_fn("housing-search-focus-keys", move |args| {
        let released = args
            .first()
            .and_then(|event| event.try_to::<Gd<godot::classes::InputEventKey>>().ok())
            .is_some_and(|key| {
                use godot::global::Key;
                key.is_pressed()
                    && matches!(key.get_keycode(), Key::ENTER | Key::KP_ENTER | Key::ESCAPE)
            });
        if released {
            edit.release_focus();
            edit.accept_event();
        }
    })
}

/// Mainline GuildControlUI XML: Escape restores before Blur; Enter saves on Blur.
fn release_guild_field_focus(mut edit: Gd<Control>, pending: PendingInputs, id: u64) -> Callable {
    Callable::from_fn("guild-control-field-keys", move |args| {
        let Some(key) = args
            .first()
            .and_then(|event| event.try_to::<Gd<godot::classes::InputEventKey>>().ok())
        else {
            return Variant::nil();
        };
        use godot::global::Key;
        if key.is_pressed() && matches!(key.get_keycode(), Key::ENTER | Key::KP_ENTER | Key::ESCAPE)
        {
            if key.get_keycode() == Key::ESCAPE {
                pending.push(UiInput::CancelEdit(id));
            }
            edit.release_focus();
            edit.accept_event();
        }
        Variant::nil()
    })
}

fn release_focus_on_escape(mut edit: Gd<Control>, consume_escape: bool) -> Callable {
    Callable::from_fn("registry-editbox-escape", move |args| {
        let escaped = args
            .first()
            .and_then(|event| event.try_to::<Gd<godot::classes::InputEventKey>>().ok())
            .is_some_and(|key| key.is_pressed() && key.get_keycode() == godot::global::Key::ESCAPE);
        if escaped {
            edit.release_focus();
            // Journal search and Communities Chat own Escape; other edits retain their bindings.
            if consume_escape {
                edit.accept_event();
            }
        }
    })
}
