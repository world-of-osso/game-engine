//! Unit click selection against the triangles a unit draws. A click ray selects the unit
//! whose visible, currently posed triangle it reaches first; world geometry in front
//! occludes it; an M2 doodad's collision hull is not a drawn surface and never does.
//! Each unit's `UnitPick` box only rejects units the ray misses entirely
//! (the broad phase); it never decides a hit, so an animation-extent header box cannot
//! swallow a nearer unit. Like the Bevy client's `MeshRayCast`, triangles are skinned
//! on the CPU with the skeleton's current bone palette, the pose that is rendered.

type UnitPickCandidates = Option<(Vec<(u64, Gd<Node3D>)>, f32)>;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use godot::{
    classes::{
        Camera3D, CollisionObject3D, Mesh, MeshInstance3D, Node3D, PhysicsRayQueryParameters3D,
        ShaderMaterial, Skeleton3D, mesh,
    },
    prelude::*,
};

use crate::{
    targeting::UNIT_PICK_LAYER,
    wmo::collision::{TERRAIN_LAYER, WMO_LAYER},
};

/// Area metadata: the unit's server id; the broad-phase box of its visual.
pub(crate) const UNIT_ID_META: &str = "unit_server_id";
/// Area metadata: instance id of the unit visual whose triangles are tested.
pub(crate) const UNIT_VISUAL_META: &str = "unit_visual";

thread_local! {
    /// Duration of the last pick in microseconds, and the units its broad phase passed.
    static LAST_PICK: Cell<(u64, u32)> = const { Cell::new((0, 0)) };
}

/// `(microseconds, broad-phase units)` of the last pick, for automation.
pub(crate) fn last_pick_stats() -> (u64, u32) {
    LAST_PICK.with(Cell::get)
}

struct Ray {
    origin: Vector3,
    direction: Vector3,
}

/// The topmost world hit. Nameplates act on their owning unit, never on the model
/// underneath them. Healer rings only select on left-click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldPointerHit {
    Nameplate(u64),
    HealerRing(u64),
    Model(u64),
}

impl WorldPointerHit {
    pub(crate) fn id(self) -> u64 {
        match self {
            Self::Nameplate(id) | Self::HealerRing(id) | Self::Model(id) => id,
        }
    }

    pub(crate) fn tooltip_unit(self) -> Option<u64> {
        match self {
            Self::Nameplate(id) | Self::Model(id) => Some(id),
            Self::HealerRing(_) => None,
        }
    }
}

impl crate::GameClient {
    /// Pick once after motion, camera and culling for the cursor, click and tooltip.
    pub(crate) fn update_world_hover(&mut self) -> Result<(), crate::frame_error::FrameError> {
        self.world_hover_pick = self.pick_world_pointer();
        let cursor = self.update_hover_cursor();
        if let Some(hit) = self.world_hover_pick {
            self.apply_world_pointer_click(hit, cursor)?;
        }
        Ok(())
    }

    fn pick_world_pointer(&self) -> Option<WorldPointerHit> {
        if self.account.session.screen != game_engine_session::SessionScreen::InWorld {
            return None;
        }
        let viewport = self.base().get_viewport()?;
        if viewport.gui_get_hovered_control().is_some() {
            return None;
        }
        let camera = viewport.get_camera_3d()?;
        let point = Vector2::from_array(self.physical_input.pointer());
        if let Some(id) = self.nameplate_at(&camera, point) {
            return Some(WorldPointerHit::Nameplate(id));
        }
        if let Some(id) = self.healer_ring_under_pointer(&camera, point) {
            return Some(WorldPointerHit::HealerRing(id));
        }
        pick_unit(&camera, point).map(WorldPointerHit::Model)
    }
}

/// The unit under `screen_point`: the nearest visible unit triangle on the camera ray
/// in front of the first visible world surface.
pub(crate) fn pick_unit(camera: &Gd<Camera3D>, screen_point: Vector2) -> Option<u64> {
    pick_unit_where(camera, screen_point, |_| true)
}

/// The nearest unit under `screen_point` that `accept` takes, so a nearer one it rejects
/// (the player in front of its structure) does not hide it.
pub(crate) fn pick_unit_where(
    camera: &Gd<Camera3D>,
    screen_point: Vector2,
    accept: impl Fn(u64) -> bool,
) -> Option<u64> {
    let started = Instant::now();
    let ray = Ray {
        origin: camera.project_ray_origin(screen_point),
        direction: camera.project_ray_normal(screen_point),
    };
    let (candidates, world_distance) = broad_phase(camera, &ray, camera.get_far())?;
    let count = candidates.len() as u32;
    let picked = candidates
        .into_iter()
        .filter(|(id, _)| accept(*id))
        .filter_map(|(id, visual)| Some((id, nearest_triangle(&visual, &ray)?)))
        .filter(|&(_, distance)| distance < world_distance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id);
    LAST_PICK.with(|last| last.set((started.elapsed().as_micros() as u64, count)));
    picked
}

/// Visible units whose pick box the ray crosses before the first visible world surface,
/// and that surface's distance. The physics box rejects misses before any skin palette
/// or triangle is evaluated.
fn broad_phase(camera: &Gd<Camera3D>, ray: &Ray, far: f32) -> UnitPickCandidates {
    let mut space = camera.get_world_3d()?.get_direct_space_state()?;
    let end = ray.origin + ray.direction * far;
    let mut query = PhysicsRayQueryParameters3D::create(ray.origin, end)
        .expect("Godot could not allocate the pick ray parameters");
    query.set_collide_with_areas(true);
    query.set_collision_mask(TERRAIN_LAYER | WMO_LAYER | UNIT_PICK_LAYER);
    // The camera can sit inside a unit's box.
    query.set_hit_from_inside(true);
    let mut excluded = Array::new();
    let mut candidates = Vec::new();
    loop {
        let hit = space.intersect_ray(&query);
        let Some(collider) = hit.get("collider") else {
            return Some((candidates, f32::INFINITY));
        };
        let collider = collider.to::<Gd<CollisionObject3D>>();
        excluded.push(collider.get_rid());
        query.set_exclude(&excluded);
        let visible = collider.is_visible_in_tree();
        if collider.has_meta(UNIT_ID_META) {
            if visible && let Some(visual) = unit_visual(&collider) {
                let id = collider.get_meta(UNIT_ID_META).to::<i64>() as u64;
                candidates.push((id, visual));
            }
        } else if visible && !collider.is_class("Area3D") {
            let position = hit
                .get("position")
                .map_or(ray.origin, |p| p.to::<Vector3>());
            return Some((candidates, position.distance_to(ray.origin)));
        }
    }
}

fn unit_visual(area: &Gd<CollisionObject3D>) -> Option<Gd<Node3D>> {
    let id = area.get_meta(UNIT_VISUAL_META).try_to::<i64>().ok()?;
    Gd::<Node3D>::try_from_instance_id(InstanceId::from_i64(id)).ok()
}

/// Distance along the ray to the nearest visible triangle of `visual`'s meshes. Batches
/// of one model share a skin, so its palette is built once per pick.
fn nearest_triangle(visual: &Gd<Node3D>, ray: &Ray) -> Option<f32> {
    let mut palettes = HashMap::new();
    visual
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done()
        .iter_shared()
        .map(|node| node.cast::<MeshInstance3D>())
        .filter(drawn)
        .filter_map(|instance| mesh_hit(&instance, ray, &mut palettes))
        .min_by(f32::total_cmp)
}

/// Shown in the tree (hidden geosets are hidden batches) and not fully transparent.
fn drawn(instance: &Gd<MeshInstance3D>) -> bool {
    instance.is_visible_in_tree()
        && instance
            .get_active_material(0)
            .and_then(|material| material.try_cast::<ShaderMaterial>().ok())
            .map(|material| material.get_shader_parameter("transparency"))
            .filter(|value| !value.is_nil())
            .is_none_or(|value| value.to::<f32>() > 0.0)
}

type Palettes = HashMap<(InstanceId, InstanceId), Rc<Vec<Transform3D>>>;

fn mesh_hit(instance: &Gd<MeshInstance3D>, ray: &Ray, palettes: &mut Palettes) -> Option<f32> {
    let mesh = instance.get_mesh()?;
    let to_world = instance.get_global_transform();
    let palette = bone_palette(instance, palettes);
    (0..mesh.get_surface_count())
        .filter_map(|surface| {
            let data = surface_data(&mesh, surface)?;
            surface_hit(&data, to_world, palette.as_deref().map(Vec::as_slice), ray)
        })
        .min_by(f32::total_cmp)
}

/// Skin bind transforms in the skeleton's current pose (`pose_global * bind_pose`,
/// what Godot uploads for skinning); `None` for an unskinned mesh.
fn bone_palette(
    instance: &Gd<MeshInstance3D>,
    palettes: &mut Palettes,
) -> Option<Rc<Vec<Transform3D>>> {
    let skin = instance.get_skin()?;
    let skeleton = instance
        .get_node_or_null(&instance.get_skeleton_path())?
        .try_cast::<Skeleton3D>()
        .ok()?;
    let key = (skeleton.instance_id(), skin.instance_id());
    let palette = palettes.entry(key).or_insert_with(|| {
        Rc::new(
            (0..skin.get_bind_count())
                .map(|bind| {
                    skeleton.get_bone_global_pose(skin.get_bind_bone(bind))
                        * skin.get_bind_pose(bind)
                })
                .collect(),
        )
    });
    Some(palette.clone())
}

/// A mesh surface's rest vertices, skin weights and triangles.
struct SurfaceData {
    vertices: Vec<Vector3>,
    bones: Vec<i32>,
    weights: Vec<f32>,
    indices: Vec<i32>,
    /// Bounds of all rest vertices, for an unskinned draw.
    rest: Bounds,
    /// Rest bounds of the vertices each bone moves; `None` when some vertex's weights
    /// do not sum to one, so its skinned position may leave its bones' boxes.
    bone_bounds: Option<Vec<(usize, Bounds)>>,
}

/// An axis-aligned box `[min, max]`.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: Vector3,
    max: Vector3,
}

/// Rest-space slack for the weight-sum tolerance and float rounding.
const BOUNDS_MARGIN: f32 = 0.02;

/// Meshes kept before freed ones are pruned from the surface cache.
const SURFACE_CACHE_PRUNE: usize = 4096;

thread_local! {
    /// Surface arrays by mesh and surface: loaded meshes never change, and copying
    /// them out of Godot dominated the pick.
    static SURFACES: RefCell<HashMap<(InstanceId, i32), Rc<SurfaceData>>> =
        RefCell::new(HashMap::new());
}

fn surface_data(mesh: &Gd<Mesh>, surface: i32) -> Option<Rc<SurfaceData>> {
    let key = (mesh.instance_id(), surface);
    if let Some(data) = SURFACES.with(|cache| cache.borrow().get(&key).cloned()) {
        return Some(data);
    }
    let data = Rc::new(read_surface(mesh, surface)?);
    SURFACES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= SURFACE_CACHE_PRUNE {
            cache.retain(|(id, _), _| Gd::<Mesh>::try_from_instance_id(*id).is_ok());
        }
        cache.insert(key, data.clone());
    });
    Some(data)
}

fn read_surface(mesh: &Gd<Mesh>, surface: i32) -> Option<SurfaceData> {
    let arrays = mesh.surface_get_arrays(surface);
    let array = |kind: mesh::ArrayType| arrays.get(kind.ord() as usize);
    let vertices = array(mesh::ArrayType::VERTEX)?
        .try_to::<PackedVector3Array>()
        .ok()?
        .to_vec();
    let packed = |kind| array(kind).and_then(|value| value.try_to::<PackedInt32Array>().ok());
    let bones = packed(mesh::ArrayType::BONES).map_or_else(Vec::new, |bones| bones.to_vec());
    let weights = array(mesh::ArrayType::WEIGHTS)
        .and_then(|value| value.try_to::<PackedFloat32Array>().ok())
        .map_or_else(Vec::new, |weights| weights.to_vec());
    let indices = packed(mesh::ArrayType::INDEX)
        .filter(|indices| !indices.is_empty())
        .map_or_else(
            || (0..vertices.len() as i32).collect(),
            |indices| indices.to_vec(),
        );
    Some(SurfaceData::new(vertices, bones, weights, indices))
}

impl SurfaceData {
    fn new(vertices: Vec<Vector3>, bones: Vec<i32>, weights: Vec<f32>, indices: Vec<i32>) -> Self {
        Self {
            rest: bounds_of(vertices.iter().copied()),
            bone_bounds: bone_bounds(&vertices, &bones, &weights),
            vertices,
            bones,
            weights,
            indices,
        }
    }
}

fn bounds_of(points: impl Iterator<Item = Vector3>) -> Bounds {
    let mut bounds = Bounds {
        min: Vector3::splat(f32::INFINITY),
        max: Vector3::splat(f32::NEG_INFINITY),
    };
    for point in points {
        bounds.min = bounds.min.coord_min(point);
        bounds.max = bounds.max.coord_max(point);
    }
    Bounds {
        min: bounds.min - Vector3::splat(BOUNDS_MARGIN),
        max: bounds.max + Vector3::splat(BOUNDS_MARGIN),
    }
}

/// Per bone, the rest box of the vertices it moves with a positive weight. A linear
/// blend whose weights sum to one stays in the hull of its bones' posed boxes.
fn bone_bounds(
    vertices: &[Vector3],
    bones: &[i32],
    weights: &[f32],
) -> Option<Vec<(usize, Bounds)>> {
    if vertices.is_empty() || bones.is_empty() {
        return None;
    }
    let per_vertex = bones.len() / vertices.len();
    let mut moved: HashMap<usize, Vec<Vector3>> = HashMap::new();
    for (index, &vertex) in vertices.iter().enumerate() {
        let mut total = 0.0;
        for slot in index * per_vertex..(index + 1) * per_vertex {
            let (Some(&bone), Some(&weight)) = (bones.get(slot), weights.get(slot)) else {
                continue;
            };
            if weight > 0.0 {
                total += weight;
                moved.entry(bone as usize).or_default().push(vertex);
            }
        }
        if (total - 1.0f32).abs() > 1e-4 {
            return None;
        }
    }
    Some(
        moved
            .into_iter()
            .map(|(bone, points)| (bone, bounds_of(points.into_iter())))
            .collect(),
    )
}

/// False only when the ray misses every box that holds the surface's drawn vertices,
/// so the surface cannot be hit and need not be skinned.
fn ray_may_hit(
    data: &SurfaceData,
    to_world: Transform3D,
    palette: Option<&[Transform3D]>,
    ray: &Ray,
) -> bool {
    let Some(palette) = palette.filter(|_| !data.bones.is_empty()) else {
        return ray_crosses_box(ray, to_world, data.rest);
    };
    data.bone_bounds.as_ref().is_none_or(|boxes| {
        boxes.iter().any(|&(bone, bounds)| {
            // A bone outside the palette drops its weight from the blend.
            palette
                .get(bone)
                .is_none_or(|&pose| ray_crosses_box(ray, to_world * pose, bounds))
        })
    })
}

/// Whether the ray crosses `bounds` placed by `transform` (slab test in box space,
/// where the ray parameter is unchanged); true for a degenerate transform.
fn ray_crosses_box(ray: &Ray, transform: Transform3D, bounds: Bounds) -> bool {
    if transform.basis.determinant().abs() < 1e-12 {
        return true;
    }
    let local = transform.affine_inverse();
    let origin = local * ray.origin;
    let direction = local.basis * ray.direction;
    let (origin, direction) = (origin.to_array(), direction.to_array());
    let (min, max) = (bounds.min.to_array(), bounds.max.to_array());
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        let (min, max) = (min[axis], max[axis]);
        if d.abs() < 1e-12 {
            if o < min || o > max {
                return false;
            }
            continue;
        }
        let (t1, t2) = ((min - o) / d, (max - o) / d);
        near = near.max(t1.min(t2));
        far = far.min(t1.max(t2));
        if near > far {
            return false;
        }
    }
    true
}

fn surface_hit(
    data: &SurfaceData,
    to_world: Transform3D,
    palette: Option<&[Transform3D]>,
    ray: &Ray,
) -> Option<f32> {
    if !ray_may_hit(data, to_world, palette, ray) {
        return None;
    }
    let skinned = palette
        .filter(|_| !data.bones.is_empty())
        .map(|palette| skin_vertices(&data.vertices, &data.bones, &data.weights, palette));
    let world: Vec<Vector3> = skinned
        .unwrap_or_else(|| data.vertices.clone())
        .into_iter()
        .map(|vertex| to_world * vertex)
        .collect();
    data.indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter_map(|triangle| {
            let corner = |i: usize| world.get(triangle[i] as usize).copied();
            ray_triangle(ray, corner(0)?, corner(1)?, corner(2)?)
        })
        .min_by(f32::total_cmp)
}

/// Linear blend skinning: each vertex is the weighted sum of its bones' palette transforms.
fn skin_vertices(
    vertices: &[Vector3],
    bones: &[i32],
    weights: &[f32],
    palette: &[Transform3D],
) -> Vec<Vector3> {
    let per_vertex = if vertices.is_empty() {
        0
    } else {
        bones.len() / vertices.len()
    };
    vertices
        .iter()
        .enumerate()
        .map(|(index, &vertex)| {
            let influences = (index * per_vertex..(index + 1) * per_vertex)
                .filter_map(|slot| {
                    Some((
                        palette.get(*bones.get(slot)? as usize)?,
                        *weights.get(slot)?,
                    ))
                })
                .filter(|&(_, weight)| weight > 0.0);
            influences.fold(Vector3::ZERO, |sum, (bone, weight)| {
                sum + (*bone * vertex) * weight
            })
        })
        .collect()
}

/// Möller-Trumbore, both faces: the ray distance to triangle `abc`.
fn ray_triangle(ray: &Ray, a: Vector3, b: Vector3, c: Vector3) -> Option<f32> {
    const EPSILON: f32 = 1e-7;
    let (edge1, edge2) = (b - a, c - a);
    let p = ray.direction.cross(edge2);
    let determinant = edge1.dot(p);
    if determinant.abs() < EPSILON {
        return None;
    }
    let inverse = 1.0 / determinant;
    let offset = ray.origin - a;
    let u = offset.dot(p) * inverse;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = offset.cross(edge1);
    let v = ray.direction.dot(q) * inverse;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let distance = edge2.dot(q) * inverse;
    (distance > 0.0).then_some(distance)
}

#[cfg(test)]
#[path = "unit_pick_tests.rs"]
mod tests;
