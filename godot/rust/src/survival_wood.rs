//! Survival wood gathering in the world (game-server `docs/specs/survival-mode.md`, section
//! 22). A fellable tree is a server object
//! bound to the map doodad it stands for (`SurvivalTree::doodad`, the ADT MDDF uniqueId):
//! the doodad takes the object's pick area, shakes and throws chips at each strike, and once
//! the tree is felled it is hidden and its own meshes are cut at chop height
//! (`game_engine_core::tree_felling`): the stump stays standing from the first frame of the
//! fall, the part above falls away from the feller onto open, level ground and settles on
//! the terrain, and fades away once its wood is taken. A regrowing tree grows back from the
//! stump. Everything here is change-driven: replicated or listed tree states and the
//! terrain objects' spawn epoch.

use std::collections::HashMap;
use std::path::PathBuf;

use game_engine_core::tree_felling::{
    self, CUT_HEIGHT, FallCandidate, FallEvent, FallPhase, FallTiming, FellMotion, Surface,
    TRUNK_RADIUS_LIMIT,
};
use glam::{Vec2, Vec3};
use godot::classes::{
    ArrayMesh, Material, MeshInstance3D, Node3D, PhysicsDirectSpaceState3D,
    PhysicsRayQueryParameters3D, ShaderMaterial, StaticBody3D, mesh,
};
use godot::prelude::*;
use shared::protocol::{SurvivalTree, SurvivalTreeState, SurvivalTrees};

use crate::assets::material::{SceneryFade, copy_material, shared_texture};
use crate::spell_effects::{PlacedKit, PlacedModels};
use crate::terrain::objects::TerrainObjects;

const TIMBER_SPELL: u32 = 269_331;
const TIMBER_VISUAL: u32 = 70_228;
/// Retail `SpellVisualKitModelAttach` 365955: splinters 1.5 yd in front of the
/// caster after a 1 s wind-up. Our anchor already marks the cut at contact.
const CHIPS: PlacedKit = PlacedKit {
    visual: TIMBER_VISUAL,
    kit: 97_409,
    spell: TIMBER_SPELL,
    advance_seconds: 1.0,
    models: PlacedModels::AtAnchor,
};
/// Lumberjackin' visual 77582 kit 98909: SoundKit 107345 at the cut, not its
/// separate caster model effects.
const CHOP_SOUND: PlacedKit = PlacedKit {
    visual: 77_582,
    kit: 98_909,
    spell: TIMBER_SPELL,
    advance_seconds: 0.0,
    models: PlacedModels::SoundOnly,
};
/// Keep the final kit's splinters. `xplosion_dust_impact_noflash.m2` (522081)
/// drew a dark disc in the prototype.
const LANDING: PlacedKit = PlacedKit {
    visual: TIMBER_VISUAL,
    kit: 99_849,
    spell: TIMBER_SPELL,
    advance_seconds: 0.0,
    models: PlacedModels::Without(522_081),
};
const WOOD_KITS: [PlacedKit; 3] = [CHIPS, CHOP_SOUND, LANDING];
/// The crown's branches bend: in the landing test they count at this share of their
/// spread (the prototype's 35%, with the landed crown then pressed onto the terrain).
const CROWN_GIVE: f32 = 0.35;
/// Yards above the terrain the pressed crown rests at.
const PRESS_CLEARANCE: f32 = 0.05;
/// Terrain profile sample spacing along a fall, yards.
const PROFILE_SPACING: f32 = 0.5;
/// What blocks a fall: doodads, WMOs and solid game objects (`DOODAD_LAYER`, `WMO_LAYER`,
/// `GAME_OBJECT_LAYER`).
const OBSTACLE_MASK: u32 = crate::terrain::doodad_collision::DOODAD_LAYER
    | crate::wmo::collision::WMO_LAYER
    | crate::game_objects::GAME_OBJECT_LAYER;
/// A regrowing tree's size is redrawn when its growth moved this much.
const GROWTH_STEP: f32 = 0.02;
/// A sapling starts at this share of its grown size.
const SAPLING: f32 = 0.15;
/// Seconds a strike's or landing's effects play before their anchor is freed.
const WOOD_EFFECT_SECS: f32 = 6.0;
/// Felled parts are drawn to this distance (yards).
const DRAW_DISTANCE: f32 = 300.0;
/// The landing effect sits 60% of the tree height along its fall.
const FALL_LANDING_EFFECT_FRACTION: f32 = 0.6;
/// Check for obstacles at two heights above the hinge, over most of the trunk length.
const FALL_OBSTACLE_RAY_HEIGHTS: [f32; 2] = [1.5, 4.0];
const FALL_OBSTACLE_RAY_LENGTH_FRACTION: f32 = 0.85;
/// Missing terrain samples are treated as a 50-yard drop.
const NO_GROUND_DROP_YARDS: f32 = -50.0;

/// The ground and obstacles a fall is fitted to.
pub(crate) struct FallSite<'a> {
    pub height: &'a dyn Fn(f32, f32) -> Option<f32>,
    pub space: Option<Gd<PhysicsDirectSpaceState3D>>,
}

/// One tree the client knows: from its replicated object, the world's tree list, or both.
struct TreeView {
    tree: SurvivalTree,
    /// The replicated object, while it is in view.
    object: Option<u64>,
    /// The doodad node carrying this tree's pick area.
    picked: Option<Gd<Node3D>>,
    /// The doodad's own transform, restored after a shake or regrowth.
    rest: Option<Transform3D>,
    /// Its trunk's base in the world, read when first needed (reading a mesh's arrays
    /// waits for the renderer).
    trunk: Option<TrunkPlacement>,
    /// The fall was seen live: its object in view went from standing to felled.
    fell_live: bool,
    felled: Option<Felled>,
    /// Growth last drawn of a regrowing tree.
    growth: Option<f32>,
    /// Seconds since the last strike while it shakes, and the shake's axis.
    shake: Option<(f32, Vector3)>,
    /// A strike to show once the doodad is spawned.
    strikes: u8,
}

/// A felled tree's stump, its falling part and the motion of the fall.
struct Felled {
    container: Gd<Node3D>,
    stump: Gd<Node3D>,
    pivot: Gd<Node3D>,
    part: Gd<Node3D>,
    hinge: Vector3,
    axis: Vector3,
    motion: FellMotion,
    fade: SceneryFade,
    /// The part's batches and their meshes pressed onto the terrain at rest, swapped in on
    /// landing.
    pressed: Vec<(Gd<MeshInstance3D>, Gd<ArrayMesh>)>,
    /// Where the crown lands and the cut is, for the dust and chips.
    landing: Vector3,
    cut: Vector3,
}

impl Felled {
    fn free(self) {
        if self.container.is_instance_valid() {
            self.container.free();
        }
    }

    fn pose(&mut self) {
        let turn = Basis::from_axis_angle(self.axis, self.motion.angle());
        let sunk = Vector3::DOWN * self.motion.sunk();
        self.pivot
            .set_global_transform(Transform3D::new(turn, self.hinge + sunk));
        self.fade.set_opacity(self.motion.opacity());
        let gone = self.motion.phase == FallPhase::Gone;
        if gone == self.part.is_visible() {
            self.part.set_visible(!gone);
        }
    }
}

/// Effects asked for by tree changes, played by the client with its spell effects.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WoodEffect {
    /// A strike's chips and sound at a cut.
    Strike(Vector3),
    /// The crown's landing: splinters and dust.
    Landed(Vector3),
}

/// Every tree the client knows of its survival world.
#[derive(Default)]
pub(crate) struct SurvivalWood {
    trees: HashMap<u32, TreeView>,
    /// Doodad of each replicated tree object.
    objects: HashMap<u64, u32>,
    /// The terrain objects' surface epoch the doodad bindings were last checked at.
    epoch: Option<u64>,
    kits_prefetched: bool,
    effects: Vec<WoodEffect>,
    root: Option<Gd<Node3D>>,
}

impl SurvivalWood {
    /// Whether `id` is a fellable tree's object (using it fells or searches the tree).
    pub fn is_tree(&self, id: u64) -> bool {
        self.objects.contains_key(&id)
    }

    /// A replicated tree object changed or came into view.
    pub fn observe_object(&mut self, id: u64, tree: SurvivalTree) {
        self.objects.insert(id, tree.doodad);
        self.apply(tree, Some(id));
    }

    /// A tree object left view; the tree keeps its state from the world's list.
    pub fn forget_object(&mut self, id: u64) {
        let Some(doodad) = self.objects.remove(&id) else {
            return;
        };
        if let Some(view) = self.trees.get_mut(&doodad) {
            view.object = None;
            drop_pick_area(view);
        }
    }

    /// The world's list of trees that are not standing.
    pub fn receive_list(&mut self, list: SurvivalTrees) {
        if list.full {
            let listed: Vec<u32> = list.trees.iter().map(|tree| tree.doodad).collect();
            let stale: Vec<SurvivalTree> = self
                .trees
                .values()
                .filter(|view| view.object.is_none() && !listed.contains(&view.tree.doodad))
                .map(|view| SurvivalTree {
                    state: SurvivalTreeState::Standing,
                    cuts: 0,
                    ..view.tree
                })
                .collect();
            for tree in stale {
                self.apply(tree, None);
            }
        }
        for tree in list.trees {
            let object = self.trees.get(&tree.doodad).and_then(|view| view.object);
            self.apply(tree, object);
        }
    }

    fn apply(&mut self, tree: SurvivalTree, object: Option<u64>) {
        let known = self.trees.get(&tree.doodad).map(|view| view.tree);
        let view = self.trees.entry(tree.doodad).or_insert_with(|| TreeView {
            tree: SurvivalTree {
                state: SurvivalTreeState::Standing,
                cuts: 0,
                ..tree
            },
            object: None,
            picked: None,
            rest: None,
            trunk: None,
            fell_live: false,
            felled: None,
            growth: None,
            shake: None,
            strikes: 0,
        });
        if object.is_some() {
            view.object = object;
        }
        let before = view.tree;
        view.tree = tree;
        if before.standing() && tree.standing() && tree.cuts > before.cuts {
            view.strikes = view.strikes.saturating_add(tree.cuts - before.cuts);
        }
        let felled = matches!(tree.state, SurvivalTreeState::Felled { .. });
        if felled && view.object.is_some() && known.is_some_and(|known| known.standing()) {
            view.fell_live = true;
        }
        // Replication can precede terrain loading; the next terrain epoch binds it.
        self.epoch = None;
    }

    pub fn take_effects(&mut self) -> Vec<WoodEffect> {
        std::mem::take(&mut self.effects)
    }

    /// Leaving the world: every tree view goes, the doodads are left to the terrain reset.
    pub fn reset(&mut self) {
        for (_, mut view) in self.trees.drain() {
            if let Some(felled) = view.felled.take() {
                felled.free();
            }
            drop_pick_area(&mut view);
        }
        self.objects.clear();
        self.epoch = None;
        self.kits_prefetched = false;
        self.effects.clear();
        if let Some(root) = self.root.take()
            && root.is_instance_valid()
        {
            root.free();
        }
    }

    /// One frame: bind trees to doodads that spawned, draw changed trees, advance falls and
    /// shakes. `minutes` is the world's game clock for regrowth.
    pub fn update(
        &mut self,
        parent: &mut Gd<Node3D>,
        objects: &mut TerrainObjects,
        site: &FallSite<'_>,
        data_root: &PathBuf,
        minutes: Option<f64>,
        delta: f32,
    ) -> Result<(), String> {
        let epoch = objects.surface_epoch();
        let rebind = self.epoch != Some(epoch);
        let regrowing = self
            .trees
            .values()
            .any(|view| matches!(view.tree.state, SurvivalTreeState::Regrowing { .. }));
        let animating = self.trees.values().any(|view| {
            view.shake.is_some()
                || view
                    .felled
                    .as_ref()
                    .is_some_and(|felled| felled.motion.moving())
        });
        if !rebind && !regrowing && !animating {
            return Ok(());
        }
        let root = self.root(parent);
        let mut errors = Vec::new();
        if rebind {
            self.epoch = Some(epoch);
            for view in self.trees.values_mut() {
                if let Err(error) =
                    sync_view(view, objects, site, data_root, &root, &mut self.effects)
                {
                    errors.push(format!("Tree {}: {error}", view.tree.doodad));
                }
            }
        }
        for view in self.trees.values_mut() {
            animate_view(view, objects, minutes, delta, &mut self.effects);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }

    fn root(&mut self, parent: &mut Gd<Node3D>) -> Gd<Node3D> {
        if let Some(root) = self.root.as_ref().filter(|root| root.is_instance_valid()) {
            return root.clone();
        }
        let mut root = Node3D::new_alloc();
        root.set_name("SurvivalTrees");
        parent.add_child(&root);
        self.root = Some(root.clone());
        root
    }
}

fn drop_pick_area(view: &mut TreeView) {
    if let Some(node) = view.picked.take()
        && node.is_instance_valid()
        && let Some(area) = node.get_node_or_null("UnitPick")
    {
        area.free();
    }
}

/// Bring `view`'s doodad, pick area and felled parts in line with its state.
fn sync_view(
    view: &mut TreeView,
    objects: &mut TerrainObjects,
    site: &FallSite<'_>,
    data_root: &PathBuf,
    root: &Gd<Node3D>,
    effects: &mut Vec<WoodEffect>,
) -> Result<(), String> {
    let doodad = view.tree.doodad;
    let Some(node) = objects.doodad_node(doodad) else {
        return Ok(());
    };
    let rest = *view.rest.get_or_insert_with(|| node.get_global_transform());
    match view.tree.state {
        SurvivalTreeState::Standing => {
            if let Some(felled) = view.felled.take() {
                felled.free();
            }
            view.growth = None;
            let mut node = node.clone();
            node.set_global_transform(rest);
            objects.set_doodad_suppressed(doodad, false);
        }
        SurvivalTreeState::Felled {
            fall_yaw,
            wood_left,
            ..
        } => {
            objects.set_doodad_suppressed(doodad, true);
            view.growth = None;
            if view.felled.is_none() {
                // A fall seen now animates; one that happened before falls already lying.
                let animate = std::mem::take(&mut view.fell_live);
                let shown = if animate {
                    Shown::Falling
                } else if wood_left {
                    Shown::Lying
                } else {
                    Shown::Gone
                };
                let felled = build_felled(&node, rest, fall_yaw, site, data_root, root, shown)?;
                if animate {
                    effects.push(WoodEffect::Strike(felled.cut));
                }
                view.felled = Some(felled);
            }
            view.strikes = 0;
            if !wood_left && let Some(felled) = &mut view.felled {
                felled.motion.fade();
            }
        }
        SurvivalTreeState::Regrowing { .. } => {
            if view.felled.is_none() {
                let felled = build_felled(&node, rest, 0.0, site, data_root, root, Shown::Gone)?;
                view.felled = Some(felled);
            }
            // Only the stump is left: the fallen part rotted away.
            if let Some(felled) = &mut view.felled
                && felled.motion.phase != FallPhase::Gone
            {
                felled.motion = FellMotion::gone(felled.motion.rest_angle, felled.motion.timing);
                felled.pose();
            }
            // The tree grows back from the stump: shown again at its growth.
            objects.set_doodad_suppressed(doodad, false);
            view.growth = None;
        }
    }
    if view.object.is_some() {
        let target = view
            .felled
            .as_ref()
            .map_or(node.clone(), |felled| felled.container.clone());
        let target_id = target.instance_id();
        let pick_is_current = view
            .picked
            .as_ref()
            .is_some_and(|picked| picked.is_instance_valid() && picked.instance_id() == target_id);
        if !pick_is_current {
            drop_pick_area(view);
            attach_pick(&target, view)?;
        }
    }
    Ok(())
}

fn attach_pick(target: &Gd<Node3D>, view: &mut TreeView) -> Result<(), String> {
    let Some(object) = view.object else {
        return Ok(());
    };
    crate::targeting::attach_pick_area(target, object)?;
    view.picked = Some(target.clone());
    Ok(())
}

/// Strikes, falls, fades and regrowth this frame.
fn animate_view(
    view: &mut TreeView,
    objects: &mut TerrainObjects,
    minutes: Option<f64>,
    delta: f32,
    effects: &mut Vec<WoodEffect>,
) {
    let Some(mut node) = objects.doodad_node(view.tree.doodad) else {
        return;
    };
    let Some(rest) = view.rest else {
        return;
    };
    let needs_base = (view.strikes > 0 && view.tree.standing())
        || view.shake.is_some()
        || matches!(view.tree.state, SurvivalTreeState::Regrowing { .. });
    if !needs_base {
        return animate_fall(view, delta, effects);
    }
    let trunk = view
        .trunk
        .get_or_insert_with(|| trunk_placement(&node, rest));
    let base = trunk.base;
    if view.strikes > 0 && view.tree.standing() {
        view.strikes = 0;
        effects.push(WoodEffect::Strike(trunk.cut));
        // The tree shakes in the plane of the camera's view of it: any horizontal axis.
        let axis = Vector3::new(base.z.sin(), 0.0, base.x.cos()).normalized_or_zero();
        view.shake = Some((
            0.0,
            if axis == Vector3::ZERO {
                Vector3::RIGHT
            } else {
                axis
            },
        ));
    }
    if let Some((seconds, axis)) = &mut view.shake {
        *seconds += delta;
        let angle = tree_felling::strike_shake(*seconds);
        let turn = Transform3D::new(Basis::from_axis_angle(*axis, angle), base)
            * Transform3D::new(Basis::IDENTITY, -base);
        node.set_global_transform(turn * rest);
        if *seconds > 1.0 {
            view.shake = None;
            node.set_global_transform(rest);
        }
    }
    animate_fall(view, delta, effects);
    if let (SurvivalTreeState::Regrowing { .. }, Some(minutes)) = (view.tree.state, minutes) {
        let growth = SAPLING + (1.0 - SAPLING) * view.tree.growth_at(minutes);
        if view
            .growth
            .is_none_or(|drawn| (growth - drawn).abs() >= GROWTH_STEP)
        {
            view.growth = Some(growth);
            let scale = Transform3D::new(Basis::from_scale(Vector3::ONE * growth), base)
                * Transform3D::new(Basis::IDENTITY, -base);
            node.set_global_transform(scale * rest);
        }
    }
}

/// A fall in progress: its angle, its landing and its fade.
fn animate_fall(view: &mut TreeView, delta: f32, effects: &mut Vec<WoodEffect>) {
    if let Some(felled) = &mut view.felled {
        if felled.motion.moving() {
            match felled.motion.advance(delta) {
                Some(FallEvent::Landed) => {
                    for (mut batch, pressed) in std::mem::take(&mut felled.pressed) {
                        batch.set_mesh(&pressed);
                    }
                    effects.push(WoodEffect::Landed(felled.landing));
                }
                Some(FallEvent::Gone) | None => {}
            }
            felled.pose();
        }
    }
}

struct TrunkPlacement {
    base: Vector3,
    cut: Vector3,
}

/// World-space pivot and cut, using the same foliage-adjusted cut as the stump mesh.
fn trunk_placement(node: &Gd<Node3D>, rest: Transform3D) -> TrunkPlacement {
    let surfaces = batch_surfaces(node)
        .into_iter()
        .map(|(_, surface)| surface)
        .collect::<Vec<_>>();
    let base = surfaces
        .iter()
        .flat_map(|surface| surface.positions.iter())
        .map(|point| point.y)
        .reduce(f32::min)
        .unwrap_or(0.0);
    let scale = rest.basis.get_scale().x;
    let (axis, cut) = tree_felling::trunk_cut(&surfaces, CUT_HEIGHT / scale)
        .unwrap_or((Vec2::ZERO, CUT_HEIGHT / scale));
    TrunkPlacement {
        base: rest * Vector3::new(axis.x, base, axis.y),
        cut: rest * Vector3::new(axis.x, cut, axis.y),
    }
}

/// The doodad's M2 batch meshes with their vertex streams in the doodad's model space.
fn batch_surfaces(node: &Gd<Node3D>) -> Vec<(Gd<MeshInstance3D>, Surface)> {
    node.get_children()
        .iter_shared()
        .filter_map(|child| child.try_cast::<MeshInstance3D>().ok())
        .filter(|batch| batch.get_name().to_string().starts_with("Batch"))
        .filter_map(|batch| {
            let mesh = batch.get_mesh()?.try_cast::<ArrayMesh>().ok()?;
            let surface = read_surface(&mesh, batch.get_transform())?;
            Some((batch, surface))
        })
        .collect()
}

fn read_surface(mesh: &Gd<ArrayMesh>, local: Transform3D) -> Option<Surface> {
    if mesh.get_surface_count() == 0 {
        return None;
    }
    let arrays = mesh.surface_get_arrays(0);
    let stream = |kind: mesh::ArrayType| {
        arrays
            .get(kind.ord() as usize)
            .filter(|value| !value.is_nil())
    };
    let positions = stream(mesh::ArrayType::VERTEX)?
        .try_to::<PackedVector3Array>()
        .ok()?;
    let to_glam = |value: Vector3| Vec3::new(value.x, value.y, value.z);
    let normal_basis = local.basis;
    Some(Surface {
        positions: positions
            .as_slice()
            .iter()
            .map(|position| to_glam(local * *position))
            .collect(),
        normals: stream(mesh::ArrayType::NORMAL)
            .and_then(|value| value.try_to::<PackedVector3Array>().ok())
            .map(|normals| {
                normals
                    .as_slice()
                    .iter()
                    .map(|normal| to_glam((normal_basis * *normal).normalized_or_zero()))
                    .collect()
            })
            .unwrap_or_default(),
        uv: stream(mesh::ArrayType::TEX_UV)
            .and_then(|value| value.try_to::<PackedVector2Array>().ok())
            .map(|uv| {
                uv.as_slice()
                    .iter()
                    .map(|uv| Vec2::new(uv.x, uv.y))
                    .collect()
            })
            .unwrap_or_default(),
        uv2: stream(mesh::ArrayType::TEX_UV2)
            .and_then(|value| value.try_to::<PackedVector2Array>().ok())
            .map(|uv| {
                uv.as_slice()
                    .iter()
                    .map(|uv| Vec2::new(uv.x, uv.y))
                    .collect()
            })
            .unwrap_or_default(),
        colors: stream(mesh::ArrayType::COLOR)
            .and_then(|value| value.try_to::<PackedColorArray>().ok())
            .map(|colors| {
                colors
                    .as_slice()
                    .iter()
                    .map(|c| [c.r, c.g, c.b, c.a])
                    .collect()
            })
            .unwrap_or_default(),
        indices: stream(mesh::ArrayType::INDEX)?
            .try_to::<PackedInt32Array>()
            .ok()?
            .as_slice()
            .iter()
            .map(|&index| index as u32)
            .collect(),
    })
}

/// A static mesh of `surface` (no bones: the cut parts are rigid).
fn build_mesh(surface: &Surface) -> Gd<ArrayMesh> {
    let mut arrays = VarArray::new();
    arrays.resize(mesh::ArrayType::MAX.ord() as usize, &Variant::nil());
    let vector = |value: &Vec3| Vector3::new(value.x, value.y, value.z);
    arrays.set(
        mesh::ArrayType::VERTEX.ord() as usize,
        &PackedVector3Array::from_iter(surface.positions.iter().map(vector)).to_variant(),
    );
    if surface.normals.len() == surface.positions.len() {
        arrays.set(
            mesh::ArrayType::NORMAL.ord() as usize,
            &PackedVector3Array::from_iter(surface.normals.iter().map(vector)).to_variant(),
        );
    }
    let uv = |values: &[Vec2]| {
        PackedVector2Array::from_iter(values.iter().map(|uv| Vector2::new(uv.x, uv.y)))
    };
    if surface.uv.len() == surface.positions.len() {
        arrays.set(
            mesh::ArrayType::TEX_UV.ord() as usize,
            &uv(&surface.uv).to_variant(),
        );
    }
    if surface.uv2.len() == surface.positions.len() {
        arrays.set(
            mesh::ArrayType::TEX_UV2.ord() as usize,
            &uv(&surface.uv2).to_variant(),
        );
    }
    if surface.colors.len() == surface.positions.len() {
        let colors = PackedColorArray::from_iter(
            surface
                .colors
                .iter()
                .map(|[r, g, b, a]| Color::from_rgba(*r, *g, *b, *a)),
        );
        arrays.set(mesh::ArrayType::COLOR.ord() as usize, &colors.to_variant());
    }
    let indices = PackedInt32Array::from_iter(surface.indices.iter().map(|&index| index as i32));
    arrays.set(mesh::ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = crate::rebuild_guard::new_array_mesh();
    mesh.add_surface_from_arrays(mesh::PrimitiveType::TRIANGLES, &arrays);
    mesh
}

fn batch_node(
    name: &str,
    surface: &Surface,
    material: &Gd<ShaderMaterial>,
    source: &Gd<MeshInstance3D>,
) -> Gd<MeshInstance3D> {
    let mut batch = MeshInstance3D::new_alloc();
    batch.set_name(name);
    batch.set_mesh(&build_mesh(surface));
    batch.set_material_override(material);
    batch.set_cast_shadows_setting(source.get_cast_shadows_setting());
    batch.set_visibility_range_end(DRAW_DISTANCE);
    batch
}

fn batch_material(batch: &Gd<MeshInstance3D>) -> Result<Gd<ShaderMaterial>, String> {
    batch
        .get_active_material(0)
        .and_then(|material: Gd<Material>| material.try_cast::<ShaderMaterial>().ok())
        .map(|material| copy_material(&material))
        .ok_or_else(|| format!("batch {} has no M2 material", batch.get_name()))
}

/// How a felled tree is first shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// Its fall was seen: it falls.
    Falling,
    /// It fell before it was seen and still holds wood.
    Lying,
    /// Its wood was taken before it was seen: only the stump.
    Gone,
}

/// The cut doodad: its stump and capped butt end, the part above hinged on the cut's far
/// edge facing the fall, the fall direction fitted to the ground, and the motion.
fn build_felled(
    node: &Gd<Node3D>,
    rest: Transform3D,
    fall_yaw: f32,
    site: &FallSite<'_>,
    data_root: &PathBuf,
    root: &Gd<Node3D>,
    shown: Shown,
) -> Result<Felled, String> {
    let batches = batch_surfaces(node);
    let surfaces: Vec<Surface> = batches.iter().map(|(_, surface)| surface.clone()).collect();
    let scale = rest.basis.get_scale().x;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(format!(
            "tree {} has invalid scale {scale}",
            node.get_name()
        ));
    }
    let (axis, cut_y) = tree_felling::trunk_cut(&surfaces, CUT_HEIGHT / scale)
        .ok_or("the doodad has no batch meshes")?;
    let splits: Vec<_> = surfaces
        .iter()
        .map(|surface| tree_felling::split_at_height(surface, cut_y, axis))
        .collect();
    let cut: Vec<[Vec3; 2]> = splits
        .iter()
        .flat_map(|split| split.cut.iter().copied())
        .collect();
    let world = |point: Vec3| rest * Vector3::new(point.x, point.y, point.z);
    let axis_world = world(Vec3::new(axis.x, cut_y, axis.y));
    let trunk_radius = cut
        .iter()
        .flatten()
        .map(|point| Vec2::new(point.x, point.z).distance(axis))
        .fold(0.0_f32, f32::max)
        * scale;
    let above: Vec<Vector3> = splits
        .iter()
        .flat_map(|split| split.above.positions.iter())
        .map(|point| world(*point))
        .collect();
    let foliage = |point: &Vector3| {
        Vec2::new(point.x - axis_world.x, point.z - axis_world.z).length()
            > TRUNK_RADIUS_LIMIT * scale
    };
    let source_body = node
        .try_get_node_as::<StaticBody3D>("M2Collision")
        .map(|body| body.get_rid());
    let fit = |yaw: f32| {
        fit_fall(
            yaw,
            fall_yaw,
            axis_world,
            trunk_radius,
            &above,
            &foliage,
            source_body,
            site,
        )
    };
    let candidates: Vec<FallCandidate> = tree_felling::fall_yaw_candidates(fall_yaw)
        .into_iter()
        .map(fit)
        .collect();
    let chosen = tree_felling::choose_fall(&candidates).ok_or("no fall direction")?;
    let direction = to_godot(tree_felling::yaw_direction(chosen.yaw));
    let hinge = axis_world + direction * trunk_radius;
    let fall_axis = Vector3::UP.cross(direction).normalized();

    let mut container = Node3D::new_alloc();
    container.set_name(&format!("FelledTree{}", node.get_name()));
    let mut stump = Node3D::new_alloc();
    stump.set_name("Stump");
    let mut pivot = Node3D::new_alloc();
    pivot.set_name("Fall");
    let mut part = Node3D::new_alloc();
    part.set_name("Part");
    container.add_child(&stump);
    container.add_child(&pivot);
    pivot.add_child(&part);
    root.clone().add_child(&container);
    stump.set_global_transform(rest);
    pivot.set_global_transform(Transform3D::new(Basis::IDENTITY, hinge));
    part.set_transform(Transform3D::new(Basis::IDENTITY, -hinge) * rest);

    let turn = Basis::from_axis_angle(fall_axis, chosen.rest_angle);
    let rested = |local: Vec3| {
        let at = world(local);
        turn * (at - hinge) + hinge
    };
    let mut pressed = Vec::new();
    let mut trunk_material = None;
    for (index, ((source, _), split)) in batches.iter().zip(&splits).enumerate() {
        let material = batch_material(source)?;
        if !split.cut.is_empty() && trunk_material.is_none() {
            trunk_material = Some(material.clone());
        }
        if !split.below.is_empty() {
            stump.add_child(&batch_node(
                &format!("Batch{index}"),
                &split.below,
                &material,
                source,
            ));
        }
        if !split.above.is_empty() {
            let batch = batch_node(&format!("Batch{index}"), &split.above, &material, source);
            part.add_child(&batch);
            let mut lying = split.above.clone();
            let mut points: Vec<Vec3> = lying
                .positions
                .iter()
                .map(|point| to_glam(rested(*point)))
                .collect();
            tree_felling::press_onto_ground(
                &mut points,
                |x, z| (site.height)(x, z),
                PRESS_CLEARANCE,
            );
            let back = turn.inverse();
            let local_from_world = rest.affine_inverse();
            for (position, pressed_point) in lying.positions.iter_mut().zip(points) {
                let at = back * (to_godot(pressed_point) - hinge) + hinge;
                *position = to_glam(local_from_world * at);
            }
            pressed.push((batch, build_mesh(&lying)));
        }
    }
    if let Some(material) = trunk_material {
        add_caps(&cut, &material, data_root, &mut stump, &mut part)?;
    }
    let fade = SceneryFade::from_model(&part, false);
    let height = above
        .iter()
        .map(|point| point.y - hinge.y)
        .fold(0.0_f32, f32::max);
    let land = hinge + direction * height * FALL_LANDING_EFFECT_FRACTION;
    let landing = Vector3::new(
        land.x,
        (site.height)(land.x, land.z).unwrap_or(hinge.y),
        land.z,
    );
    let timing = FallTiming::default();
    let motion = match shown {
        Shown::Falling => FellMotion::falling(chosen.rest_angle, timing),
        Shown::Lying => FellMotion::lying(chosen.rest_angle, timing),
        Shown::Gone => FellMotion::gone(chosen.rest_angle, timing),
    };
    let mut felled = Felled {
        container,
        stump,
        pivot,
        part,
        hinge,
        axis: fall_axis,
        motion,
        fade,
        pressed,
        landing,
        cut: axis_world,
    };
    if shown != Shown::Falling {
        for (mut batch, mesh) in std::mem::take(&mut felled.pressed) {
            batch.set_mesh(&mesh);
        }
    }
    set_pick_bounds(&felled);
    felled.pose();
    Ok(felled)
}

/// The container's pick box: the stump and the part as it will lie, in the stump's space.
fn set_pick_bounds(felled: &Felled) {
    let to_local = felled.container.get_global_transform().affine_inverse();
    let mut bounds: Option<Aabb> = None;
    for parent in [&felled.stump, &felled.part] {
        let meshes = parent
            .find_children_ex("*")
            .type_("MeshInstance3D")
            .owned(false)
            .done();
        for child in meshes.iter_shared() {
            let Ok(batch) = child.try_cast::<MeshInstance3D>() else {
                continue;
            };
            let box_world = batch.get_global_transform() * batch.get_aabb();
            let local = to_local * box_world;
            bounds = Some(bounds.map_or(local, |bounds| bounds.merge(local)));
        }
    }
    if let Some(bounds) = bounds {
        felled
            .container
            .clone()
            .set_meta(crate::assets::M2_BOUNDS_META, &bounds.to_variant());
    }
}

/// Cap the stump's top and the part's butt end with the stump's end grain.
fn add_caps(
    cut: &[[Vec3; 2]],
    trunk: &Gd<ShaderMaterial>,
    data_root: &PathBuf,
    stump: &mut Gd<Node3D>,
    part: &mut Gd<Node3D>,
) -> Result<(), String> {
    let (Some(top), Some(butt)) = (
        tree_felling::cut_cap(cut, true),
        tree_felling::cut_cap(cut, false),
    ) else {
        return Ok(());
    };
    let mut missing = PackedInt32Array::new();
    let grain = shared_texture(
        tree_felling::END_GRAIN.fdid,
        &data_root.join("textures"),
        &mut missing,
    )?
    .ok_or_else(|| {
        format!(
            "end grain texture {} is missing",
            tree_felling::END_GRAIN.fdid
        )
    })?;
    let mut material = copy_material(trunk);
    material.set_shader_parameter("base_texture", &grain.to_variant());
    material.set_shader_parameter("pixel_shader", &0_i32.to_variant());
    material.set_shader_parameter("texture_count", &1_i32.to_variant());
    material.set_shader_parameter("texture_weights", &Vector3::new(1.0, 0.0, 0.0).to_variant());
    material.set_shader_parameter("texture_matrix_1", &Basis::IDENTITY.to_variant());
    material.set_shader_parameter("texture_matrix_2", &Basis::IDENTITY.to_variant());
    let mut cap = MeshInstance3D::new_alloc();
    cap.set_name("CutCap");
    cap.set_mesh(&build_mesh(&top));
    cap.set_material_override(&material);
    cap.set_visibility_range_end(DRAW_DISTANCE);
    stump.add_child(&cap);
    let mut butt_cap = MeshInstance3D::new_alloc();
    butt_cap.set_name("BatchCutCap");
    butt_cap.set_mesh(&build_mesh(&butt));
    butt_cap.set_material_override(&copy_material(&material));
    butt_cap.set_visibility_range_end(DRAW_DISTANCE);
    part.add_child(&butt_cap);
    Ok(())
}

/// How a fall toward `yaw` would go: the ground profile, the landing angle, how deep the
/// crown would sink and whether something solid stands in the way.
fn fit_fall(
    yaw: f32,
    preferred: f32,
    axis: Vector3,
    trunk_radius: f32,
    above: &[Vector3],
    foliage: &dyn Fn(&Vector3) -> bool,
    source_body: Option<Rid>,
    site: &FallSite<'_>,
) -> FallCandidate {
    let direction = to_godot(tree_felling::yaw_direction(yaw));
    let hinge = axis + direction * trunk_radius;
    let length = above
        .iter()
        .map(|point| (*point - hinge).length())
        .fold(0.0_f32, f32::max);
    let samples = (length / PROFILE_SPACING).ceil() as usize + 1;
    let profile: Vec<f32> = (0..samples)
        .map(|index| {
            let at = hinge + direction * (index as f32 * PROFILE_SPACING);
            (site.height)(at.x, at.z).map_or(NO_GROUND_DROP_YARDS, |height| height - hinge.y)
        })
        .collect();
    let side = Vector3::UP.cross(direction);
    let points: Vec<Vec2> = above
        .iter()
        .map(|point| {
            let offset = *point - hinge;
            let along = offset.dot(direction);
            let give = if foliage(point) { CROWN_GIVE } else { 1.0 };
            Vec2::new(along * give, offset.y)
        })
        .collect();
    let rest_angle = tree_felling::landing_angle(&points, &profile, PROFILE_SPACING);
    let turn = Basis::from_axis_angle(side.normalized(), rest_angle);
    let (mut buried, mut counted) = (0.0, 0);
    for point in above.iter().filter(|point| foliage(point)) {
        let lying = turn * (*point - hinge) + hinge;
        if let Some(height) = (site.height)(lying.x, lying.z) {
            buried += (height - lying.y).max(0.0);
            counted += 1;
        }
    }
    let blocked = site.space.as_ref().is_some_and(|space| {
        FALL_OBSTACLE_RAY_HEIGHTS.into_iter().any(|lift| {
            let from = hinge + Vector3::UP * lift;
            let ray_length = length * FALL_OBSTACLE_RAY_LENGTH_FRACTION;
            ray_blocked(space, from, from + direction * ray_length, source_body)
        })
    });
    let turned = (yaw - preferred).abs();
    FallCandidate {
        yaw,
        rest_angle,
        buried: if counted > 0 {
            buried / counted as f32
        } else {
            0.0
        },
        blocked,
        turn: turned,
    }
}

fn ray_blocked(
    space: &Gd<PhysicsDirectSpaceState3D>,
    from: Vector3,
    to: Vector3,
    source_body: Option<Rid>,
) -> bool {
    let mut query = PhysicsRayQueryParameters3D::create(from, to)
        .expect("Godot could not allocate tree-fall ray parameters");
    query.set_collision_mask(OBSTACLE_MASK);
    if let Some(source) = source_body {
        let mut excluded = Array::new();
        excluded.push(source);
        query.set_exclude(&excluded);
    }
    !space.clone().intersect_ray(&query).is_empty()
}

fn to_godot(value: Vec3) -> Vector3 {
    Vector3::new(value.x, value.y, value.z)
}

fn to_glam(value: Vector3) -> Vec3 {
    Vec3::new(value.x, value.y, value.z)
}

impl crate::GameClient {
    /// Trees bound, cut and animated this frame; their strike and landing effects played.
    pub(crate) fn update_survival_wood(&mut self, delta: f32) -> Result<(), String> {
        self.prefetch_wood_kits()?;
        let minutes = self.survival_world_minutes();
        let space = self
            .base()
            .get_world_3d()
            .and_then(|world| world.get_direct_space_state());
        let terrain = &self.terrain;
        let height = |x: f32, z: f32| terrain.height_at(x, z);
        let site = FallSite {
            height: &height,
            space,
        };
        let mut parent = self.to_gd().upcast::<Node3D>();
        let result = self.survival_wood.update(
            &mut parent,
            &mut self.world_objects,
            &site,
            &self.data_root,
            minutes,
            delta,
        );
        for effect in self.survival_wood.take_effects() {
            self.play_wood_effect(effect)?;
        }
        result
    }

    fn prefetch_wood_kits(&mut self) -> Result<(), String> {
        if self.survival_wood.kits_prefetched || !self.account.is_survivor() {
            return Ok(());
        }
        for kit in WOOD_KITS {
            if !self.spell_effects.prefetch_placed_kit(kit)? {
                return Ok(());
            }
        }
        self.survival_wood.kits_prefetched = true;
        Ok(())
    }

    /// The survival world's game minutes now, from its last clock message.
    fn survival_world_minutes(&self) -> Option<f64> {
        let clock = self.survival.clock()?;
        let (_, _, at) = self.world_clock?;
        Some(clock.game_minutes + at.elapsed().as_secs_f64() * f64::from(clock.minutes_per_second))
    }

    fn play_wood_effect(&mut self, effect: WoodEffect) -> Result<(), String> {
        let (at, kits): (Vector3, &[PlacedKit]) = match effect {
            WoodEffect::Strike(at) => (at, &[CHIPS, CHOP_SOUND]),
            WoodEffect::Landed(at) => (at, &[LANDING]),
        };
        let anchor = crate::spell_effects::effect_anchor("SurvivalWoodEffect", at);
        let mut parent = self.to_gd().upcast::<Node3D>();
        parent.add_child(&anchor);
        self.survival_wood_anchors
            .push((anchor.clone(), WOOD_EFFECT_SECS));
        for &kit in kits {
            if !self.spell_effects.play_placed_kit(kit, &anchor)? {
                godot_print!(
                    "survival wood: kit {} still loading, skipped at {at}",
                    kit.kit
                );
            }
        }
        Ok(())
    }

    /// Free effect anchors whose effects have played out.
    pub(crate) fn expire_survival_wood_anchors(&mut self, delta: f32) {
        let mut expired = Vec::new();
        self.survival_wood_anchors.retain_mut(|(anchor, left)| {
            *left -= delta;
            if *left > 0.0 {
                return true;
            }
            if anchor.is_instance_valid() {
                expired.push(anchor.clone());
            }
            false
        });
        for anchor in expired {
            self.spell_effects.census_clear(anchor.instance_id());
            if anchor.is_instance_valid() {
                anchor.free();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_engine_core::spell_visual::SpellVisualCatalog;
    use std::path::Path;

    #[test]
    fn survival_chop_contact_uses_retail_splinters_without_caster_windup_or_dark_disc() {
        const SPLINTERS: u32 = 517_176;
        const DARK_DISC: u32 = 522_081;
        let db2 = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/data/db2/active");
        let catalog = SpellVisualCatalog::build(&db2).unwrap();
        let authored = |spec: PlacedKit| catalog.diagnostic_kit(spec.visual, spec.kit).unwrap();

        let timber = authored(CHIPS);
        assert_eq!(timber.models[0].attachment, Some(34));
        assert_eq!(timber.models[0].offset, [1.5, 0.0, 0.5]);
        assert_eq!(timber.models[0].start_delay, 1.0);
        let contact = CHIPS.project(timber);
        assert_eq!(contact.models.len(), 1);
        let chips = &contact.models[0];
        assert_eq!(chips.model_fdid, SPLINTERS);
        assert_eq!(chips.attachment, None);
        assert_eq!(chips.offset, [0.0; 3]);
        assert_eq!(chips.start_delay, 0.0);

        let retail_landing = authored(LANDING);
        assert!(
            retail_landing
                .models
                .iter()
                .any(|model| model.model_fdid == DARK_DISC)
        );
        let impact = LANDING.project(retail_landing);
        assert_eq!(impact.models.len(), 1);
        assert_eq!(impact.models[0].model_fdid, SPLINTERS);
        assert_eq!(impact.models[0].offset, [0.0, 0.0, 0.5]);

        let chop = authored(CHOP_SOUND);
        assert!(!chop.sounds.is_empty());
        let sound = CHOP_SOUND.project(chop.clone());
        assert_eq!(sound.sounds.len(), chop.sounds.len());
        assert!(sound.models.is_empty());
    }
}
