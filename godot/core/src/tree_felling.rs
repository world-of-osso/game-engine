//! Felling a placed tree (game-server `docs/specs/survival-mode.md` "Wood gathering"; client
//! `docs/specs/survival-wood-client.md`): the geometry and motion a felled map tree is drawn
//! with. Engine-free so it is tested without Godot.
//!
//! Retail never fells a placed tree by script; its felled trees are authored M2 animations
//! (`creature/tree/ashenvaletreefalling01.m2`). Here the doodad's own meshes are cut at chop
//! height ([`split_at_height`]): the part below stays as the stump from the moment the tree
//! falls, the part above hinges on the cut's far edge and falls ([`FellMotion`]) onto the
//! terrain, landing at the first angle its own vertices touch the ground
//! ([`landing_angle`]), its crown then pressed onto the slope ([`press_onto_ground`]). The
//! cut faces are capped with the end grain of the Elwynn stump's own texture
//! ([`END_GRAIN`]). Axes are the engine's: x, y up, z.

use glam::{Vec2, Vec3};

/// Yards above the trunk's base the axe cuts (the prototype's chop height; a survivor's
/// strikes land about waist high).
pub const CUT_HEIGHT: f32 = 1.0;
/// A point farther than this from the trunk's axis (model yards) lies on foliage, not the
/// trunk: triangles crossing the cut there are not split, they go whole to the side their
/// centre is on. elwynntreemid01's trunk is 0.6 yd across; its crown starts 3 yd up.
pub const TRUNK_RADIUS_LIMIT: f32 = 0.9;
/// The cut stays this share of the way up from the trunk base to the lowest foliage, so no
/// branch is cut (elwynnpine01's lowest branches start 1.15 yd above its base).
pub const BELOW_FOLIAGE: f32 = 0.7;

/// The trunk's axis (model x, z) and the height to cut it at: `preferred` yards above the
/// base, lowered below the lowest foliage. The axis is the middle of the model's lowest
/// vertices: elwynntreemid01's trunk stands about a yard off its model origin.
pub fn trunk_cut(surfaces: &[Surface], preferred: f32) -> Option<(Vec2, f32)> {
    let points = || surfaces.iter().flat_map(|surface| surface.positions.iter());
    let base = points().map(|point| point.y).reduce(f32::min)?;
    let low: Vec<Vec2> = points()
        .filter(|point| point.y <= base + 0.3)
        .map(|point| Vec2::new(point.x, point.z))
        .collect();
    let (min, max) = low.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(min, max), point| (min.min(*point), max.max(*point)),
    );
    let axis = (min + max) / 2.0;
    let foliage = points()
        .filter(|point| Vec2::new(point.x, point.z).distance(axis) > TRUNK_RADIUS_LIMIT)
        .map(|point| point.y)
        .reduce(f32::min)
        .unwrap_or(f32::INFINITY);
    let height = (base + preferred)
        .min(base + (foliage - base) * BELOW_FOLIAGE)
        .max(base + 0.25);
    Some((axis, height))
}

/// The end grain of `elwynntreestump01.blp` (FDID 189938): its top band holds half of a cut
/// face's rings, centred on the top edge. `world/azeroth/elwynn/passivedoodads/trees/stumps/
/// elwynntreestump01.m2` (FDID 189939) maps its cut top as a fan from (0.52, 0.008) to rim
/// points on the ellipse below it, mirrored across the band so a full turn covers the half
/// disc twice (its top vertices' UVs: rim (0.008|0.992, 0.008) and (0.252|0.78, 0.346)).
pub struct EndGrain {
    pub fdid: u32,
    pub centre: Vec2,
    /// Ellipse radii of the rim in UV space.
    pub radii: Vec2,
}

pub const END_GRAIN: EndGrain = EndGrain {
    fdid: 189_938,
    centre: Vec2::new(0.52, 0.008),
    radii: Vec2::new(0.49, 0.405),
};

impl EndGrain {
    /// The UV of a cap point at `angle` (radians about the trunk's axis) and `radius` (0 at
    /// the centre, 1 at the bark).
    pub fn uv(&self, angle: f32, radius: f32) -> Vec2 {
        let turned = angle.rem_euclid(std::f32::consts::TAU);
        // The band holds half a disc: the second half turn mirrors the first.
        let folded = if turned > std::f32::consts::PI {
            std::f32::consts::TAU - turned
        } else {
            turned
        };
        self.centre + Vec2::new(folded.cos(), folded.sin()) * self.radii * radius
    }
}

/// One mesh surface's vertex streams. Optional streams are empty when the surface has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    pub uv2: Vec<Vec2>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl Surface {
    fn vertex(&self, index: usize) -> Vertex {
        Vertex {
            position: self.positions[index],
            normal: self.normals.get(index).copied(),
            uv: self.uv.get(index).copied(),
            uv2: self.uv2.get(index).copied(),
            color: self.colors.get(index).copied(),
        }
    }

    fn push(&mut self, vertex: Vertex) -> u32 {
        let index = self.positions.len() as u32;
        self.positions.push(vertex.position);
        if let Some(normal) = vertex.normal {
            self.normals.push(normal);
        }
        if let Some(uv) = vertex.uv {
            self.uv.push(uv);
        }
        if let Some(uv2) = vertex.uv2 {
            self.uv2.push(uv2);
        }
        if let Some(color) = vertex.color {
            self.colors.push(color);
        }
        index
    }

    fn triangle(&mut self, corners: [Vertex; 3]) {
        for corner in corners {
            let index = self.push(corner);
            self.indices.push(index);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Highest point, for the fallen part's length.
    pub fn top(&self) -> f32 {
        self.positions
            .iter()
            .map(|position| position.y)
            .fold(f32::NEG_INFINITY, f32::max)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Vertex {
    position: Vec3,
    normal: Option<Vec3>,
    uv: Option<Vec2>,
    uv2: Option<Vec2>,
    color: Option<[f32; 4]>,
}

impl Vertex {
    fn lerp(self, other: Self, t: f32) -> Self {
        let mix = |a: Option<Vec2>, b: Option<Vec2>| a.zip(b).map(|(a, b)| a.lerp(b, t));
        Self {
            position: self.position.lerp(other.position, t),
            normal: self
                .normal
                .zip(other.normal)
                .map(|(a, b)| a.lerp(b, t).normalize_or_zero()),
            uv: mix(self.uv, other.uv),
            uv2: mix(self.uv2, other.uv2),
            color: self.color.zip(other.color).map(|(a, b)| {
                std::array::from_fn(|channel| a[channel] + (b[channel] - a[channel]) * t)
            }),
        }
    }
}

/// A surface cut in two at a height, and where the cut crossed the trunk.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Split {
    pub below: Surface,
    pub above: Surface,
    /// Each split triangle's cut edge (two points at the cut height).
    pub cut: Vec<[Vec3; 2]>,
}

/// Cut `surface` at `height` (model y): triangles wholly below go to the stump, wholly
/// above to the falling part, and triangles crossing the cut near the trunk's `axis` are
/// split along it. Triangles crossing it farther out than [`TRUNK_RADIUS_LIMIT`] (low
/// foliage) go whole to the side of their centre.
pub fn split_at_height(surface: &Surface, height: f32, axis: Vec2) -> Split {
    let mut split = Split::default();
    for triangle in surface.indices.chunks_exact(3) {
        let corners = [0, 1, 2].map(|corner| surface.vertex(triangle[corner] as usize));
        let sides = corners.map(|corner| corner.position.y - height);
        if sides.iter().all(|side| *side <= 0.0) {
            split.below.triangle(corners);
        } else if sides.iter().all(|side| *side >= 0.0) {
            split.above.triangle(corners);
        } else if let Some(edge) = cut_edge(&corners, &sides)
            && edge
                .iter()
                .all(|point| Vec2::new(point.x, point.z).distance(axis) <= TRUNK_RADIUS_LIMIT)
        {
            clip_into(&mut split.below, &corners, &sides, |side| side <= 0.0);
            clip_into(&mut split.above, &corners, &sides, |side| side >= 0.0);
            split.cut.push(edge);
        } else {
            let centre = sides.iter().sum::<f32>() / 3.0;
            if centre <= 0.0 {
                split.below.triangle(corners);
            } else {
                split.above.triangle(corners);
            }
        }
    }
    split
}

/// Where the plane crosses a triangle's edges: the two crossing points.
fn cut_edge(corners: &[Vertex; 3], sides: &[f32; 3]) -> Option<[Vec3; 2]> {
    let mut points = Vec::with_capacity(2);
    for edge in 0..3 {
        let (a, b) = (edge, (edge + 1) % 3);
        if (sides[a] < 0.0) != (sides[b] < 0.0) && sides[a] != sides[b] {
            let t = sides[a] / (sides[a] - sides[b]);
            points.push(corners[a].position.lerp(corners[b].position, t));
        }
    }
    (points.len() == 2).then(|| [points[0], points[1]])
}

/// Sutherland–Hodgman: the part of the triangle `keep` accepts, as a fan of triangles.
fn clip_into(
    out: &mut Surface,
    corners: &[Vertex; 3],
    sides: &[f32; 3],
    keep: impl Fn(f32) -> bool,
) {
    let mut polygon = Vec::with_capacity(4);
    for edge in 0..3 {
        let (a, b) = (edge, (edge + 1) % 3);
        if keep(sides[a]) {
            polygon.push(corners[a]);
        }
        if (sides[a] < 0.0) != (sides[b] < 0.0) && sides[a] != sides[b] {
            let t = sides[a] / (sides[a] - sides[b]);
            polygon.push(corners[a].lerp(corners[b], t));
        }
    }
    for fan in 1..polygon.len().saturating_sub(1) {
        out.triangle([polygon[0], polygon[fan], polygon[fan + 1]]);
    }
}

/// The cut face: a fan from the cut's centre to its rim points in turn about the trunk's
/// axis, mapped onto [`END_GRAIN`]. Facing up caps the stump; facing down caps the fallen
/// part's butt end. `None` when the cut crossed no trunk.
pub fn cut_cap(cut: &[[Vec3; 2]], up: bool) -> Option<Surface> {
    let mut rim: Vec<Vec3> = cut.iter().flatten().copied().collect();
    if rim.len() < 3 {
        return None;
    }
    let centre = rim.iter().copied().sum::<Vec3>() / rim.len() as f32;
    let angle = |point: &Vec3| (point.z - centre.z).atan2(point.x - centre.x);
    rim.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    rim.dedup_by(|a, b| a.distance(*b) < 1e-4);
    let radius = rim
        .iter()
        .map(|point| Vec2::new(point.x - centre.x, point.z - centre.z).length())
        .fold(0.0_f32, f32::max);
    if rim.len() < 3 || radius <= 0.0 {
        return None;
    }
    let normal = if up { Vec3::Y } else { Vec3::NEG_Y };
    let corner = |position: Vec3| {
        let offset = Vec2::new(position.x - centre.x, position.z - centre.z);
        Vertex {
            position,
            normal: Some(normal),
            uv: Some(END_GRAIN.uv(offset.y.atan2(offset.x), offset.length() / radius)),
            uv2: None,
            color: None,
        }
    };
    let mut cap = Surface::default();
    for index in 0..rim.len() {
        let (a, b) = (rim[index], rim[(index + 1) % rim.len()]);
        // Clockwise seen from the side the cap faces: Godot's front faces (M2 batches are
        // wound so too, `m2::SubmeshArrays`). Seen from above, rising angles turn clockwise.
        let (first, second) = if up { (a, b) } else { (b, a) };
        cap.triangle([corner(centre), corner(first), corner(second)]);
    }
    Some(cap)
}

/// The first angle from upright at which a part hinged at the origin and turned toward +x
/// touches the ground. `points` are its vertices in the fall plane (x along the fall, y up)
/// relative to the hinge; `ground[i]` is the terrain's height above the hinge at
/// x = i × `spacing`. Whatever touches first, crown or trunk, holds it up on that slope.
pub fn landing_angle(points: &[Vec2], ground: &[f32], spacing: f32) -> f32 {
    let step = 0.25_f32.to_radians();
    let mut angle = 0.0_f32;
    while angle < std::f32::consts::PI * 0.75 {
        angle += step;
        let (sin, cos) = angle.sin_cos();
        for point in points {
            let x = point.y * sin + point.x * cos;
            let y = point.y * cos - point.x * sin;
            if x < 0.0 {
                continue;
            }
            if y <= ground_height(ground, spacing, x) {
                return angle;
            }
        }
    }
    angle
}

fn ground_height(ground: &[f32], spacing: f32, x: f32) -> f32 {
    let Some(last) = ground.len().checked_sub(1) else {
        return f32::NEG_INFINITY;
    };
    let at = x / spacing;
    let low = (at.floor() as usize).min(last);
    let high = (low + 1).min(last);
    let t = (at - low as f32).clamp(0.0, 1.0);
    ground[low] + (ground[high] - ground[low]) * t
}

/// A rod released from [`ROD_RELEASE`] and pivoting on its base: θ'' ∝ sin θ. Its progress
/// to `final_angle` over normalised time, in [`CURVE_SAMPLES`] samples, so the duration is
/// the caller's and the shape the rod's slow tip then accelerating drop.
pub fn rod_fall_curve(final_angle: f32) -> Vec<f32> {
    let mut samples = vec![0.0_f32];
    let (mut angle, mut speed) = (ROD_RELEASE, 0.0_f32);
    let step = 0.0005_f32;
    let span = (final_angle - ROD_RELEASE).max(1e-3);
    while angle < final_angle {
        speed += angle.sin() * step;
        angle += speed * step;
        samples.push((angle - ROD_RELEASE) / span);
    }
    *samples.last_mut().expect("one sample") = 1.0;
    (0..CURVE_SAMPLES)
        .map(|index| {
            let at = index as f32 / (CURVE_SAMPLES - 1) as f32 * (samples.len() - 1) as f32;
            let low = at.floor() as usize;
            let high = (low + 1).min(samples.len() - 1);
            samples[low] + (samples[high] - samples[low]) * (at - low as f32)
        })
        .collect()
}

/// Radians a balanced rod is released from: a rod exactly upright never tips. The curve
/// plays the rod's progress from here, so the tree leaves upright without a jump.
pub const ROD_RELEASE: f32 = 0.1;
pub const CURVE_SAMPLES: usize = 121;

fn sample_curve(curve: &[f32], t: f32) -> f32 {
    let at = t.clamp(0.0, 1.0) * (curve.len() - 1) as f32;
    let low = at.floor() as usize;
    let high = (low + 1).min(curve.len() - 1);
    curve[low] + (curve[high] - curve[low]) * (at - low as f32)
}

/// Timings of a fall (chosen here, from the prototype's video: a 2 s fall on the rod curve,
/// two decaying rebounds of 2.5° over 0.55 s; once its wood is taken it lies at least 2 s
/// more, then fades over 1.5 s sinking 1.5 yd).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallTiming {
    pub fall_secs: f32,
    pub bounce_degrees: f32,
    pub bounce_secs: f32,
    pub rest_secs: f32,
    pub fade_secs: f32,
    pub sink_yards: f32,
}

impl Default for FallTiming {
    fn default() -> Self {
        Self {
            fall_secs: 2.0,
            bounce_degrees: 2.5,
            bounce_secs: 0.55,
            rest_secs: 2.0,
            fade_secs: 1.5,
            sink_yards: 1.5,
        }
    }
}

/// Where a fall is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallPhase {
    Falling,
    Bouncing,
    /// Lying on the ground while it holds wood.
    Resting,
    /// Its wood was taken: fading and sinking away.
    Fading,
    Gone,
}

/// What a step of the fall crossed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallEvent {
    Landed,
    Gone,
}

/// The fallen part's motion: the angle it is turned from upright about its hinge, the depth
/// it has sunk and its opacity.
#[derive(Clone, Debug, PartialEq)]
pub struct FellMotion {
    pub timing: FallTiming,
    pub rest_angle: f32,
    pub phase: FallPhase,
    time: f32,
    curve: Vec<f32>,
    /// Its wood was taken: it fades once it has rested.
    fade_requested: bool,
}

impl FellMotion {
    /// A fall from upright to `rest_angle`.
    pub fn falling(rest_angle: f32, timing: FallTiming) -> Self {
        Self {
            timing,
            rest_angle,
            phase: FallPhase::Falling,
            time: 0.0,
            curve: rod_fall_curve(rest_angle),
            fade_requested: false,
        }
    }

    /// A part that fell before it was seen: lying at rest.
    pub fn lying(rest_angle: f32, timing: FallTiming) -> Self {
        Self {
            phase: FallPhase::Resting,
            ..Self::falling(rest_angle, timing)
        }
    }

    /// A part whose wood was taken before it was seen: already gone.
    pub fn gone(rest_angle: f32, timing: FallTiming) -> Self {
        Self {
            phase: FallPhase::Gone,
            ..Self::falling(rest_angle, timing)
        }
    }

    /// Its wood was taken: once it has rested `rest_secs` it fades and sinks away.
    pub fn fade(&mut self) {
        self.fade_requested = true;
    }

    /// Whether it still moves or changes: falling, bouncing, fading, or resting with a fade
    /// to come.
    pub fn moving(&self) -> bool {
        match self.phase {
            FallPhase::Resting => self.fade_requested,
            FallPhase::Gone => false,
            _ => true,
        }
    }

    pub fn advance(&mut self, seconds: f32) -> Option<FallEvent> {
        self.time += seconds;
        let timing = self.timing;
        match self.phase {
            FallPhase::Falling if self.time >= timing.fall_secs => {
                self.enter(FallPhase::Bouncing);
                Some(FallEvent::Landed)
            }
            FallPhase::Bouncing if self.time >= timing.bounce_secs => {
                self.enter(FallPhase::Resting);
                None
            }
            FallPhase::Resting if self.fade_requested && self.time >= timing.rest_secs => {
                self.enter(FallPhase::Fading);
                None
            }
            FallPhase::Fading if self.time >= timing.fade_secs => {
                self.enter(FallPhase::Gone);
                Some(FallEvent::Gone)
            }
            _ => None,
        }
    }

    fn enter(&mut self, phase: FallPhase) {
        self.phase = phase;
        self.time = 0.0;
    }

    /// Radians from upright now.
    pub fn angle(&self) -> f32 {
        match self.phase {
            FallPhase::Falling => {
                self.rest_angle * sample_curve(&self.curve, self.time / self.timing.fall_secs)
            }
            FallPhase::Bouncing => {
                // Two decaying rebounds, then rest on the slope.
                let t = self.time / self.timing.bounce_secs;
                let lift = self.timing.bounce_degrees.to_radians()
                    * (std::f32::consts::TAU * t).sin().abs()
                    * (-3.0 * t).exp();
                self.rest_angle - lift
            }
            _ => self.rest_angle,
        }
    }

    /// The fade's eased progress: 0 until it fades, 1 once gone.
    fn fade_progress(&self) -> f32 {
        match self.phase {
            FallPhase::Fading => {
                let t = (self.time / self.timing.fade_secs).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            }
            FallPhase::Gone => 1.0,
            _ => 0.0,
        }
    }

    pub fn opacity(&self) -> f32 {
        1.0 - self.fade_progress()
    }

    /// Yards it has sunk into the ground.
    pub fn sunk(&self) -> f32 {
        self.timing.sink_yards * self.fade_progress()
    }
}

/// A small strike's shake of a standing tree (the prototype's: 1.5°, 4.5 Hz, damped e^-7t),
/// in radians, `seconds` after the strike.
pub fn strike_shake(seconds: f32) -> f32 {
    if seconds < 0.0 {
        return 0.0;
    }
    1.5_f32.to_radians() * (-7.0 * seconds).exp() * (std::f32::consts::TAU * 4.5 * seconds).sin()
}

/// The yaws a tree may fall at, nearest the preferred first: the preferred and every 15°
/// either side up to 90° (falling back toward the feller is never chosen).
pub fn fall_yaw_candidates(preferred: f32) -> Vec<f32> {
    let mut yaws = vec![preferred];
    for step in 1..=6 {
        let turn = (15.0 * step as f32).to_radians();
        yaws.push(preferred + turn);
        yaws.push(preferred - turn);
    }
    yaws
}

/// How one fall direction would go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallCandidate {
    pub yaw: f32,
    /// Its landing angle.
    pub rest_angle: f32,
    /// Yards the crown would sink into the slope at rest, summed over its vertices.
    pub buried: f32,
    /// Something solid (a building, a fence, another tree's trunk) stands in its way.
    pub blocked: bool,
    /// Radians away from the preferred yaw.
    pub turn: f32,
}

impl FallCandidate {
    /// Lower is better: never through something solid, then a fall that rests level (a
    /// landing near 90° keeps the crown on the ground beside the trunk, not buried in a
    /// hillside or hanging over a drop), little buried, and nearest away from the feller.
    pub fn cost(&self) -> f32 {
        let blocked = if self.blocked { 1000.0 } else { 0.0 };
        let level = (self.rest_angle - std::f32::consts::FRAC_PI_2)
            .abs()
            .to_degrees();
        blocked + level + self.buried * 2.0 + self.turn.to_degrees() * 0.1
    }
}

/// The best of `candidates` (the first of equal ones).
pub fn choose_fall(candidates: &[FallCandidate]) -> Option<FallCandidate> {
    candidates.iter().copied().reduce(|best, next| {
        if next.cost() < best.cost() {
            next
        } else {
            best
        }
    })
}

/// Branches bend on impact: every point of the fallen part below the ground (`ground(x, z)`)
/// is lifted onto it plus `clearance`. Points without ground below them stay.
pub fn press_onto_ground(
    points: &mut [Vec3],
    ground: impl Fn(f32, f32) -> Option<f32>,
    clearance: f32,
) {
    for point in points {
        if let Some(height) = ground(point.x, point.z)
            && point.y < height + clearance
        {
            point.y = height + clearance;
        }
    }
}

/// The yaw's horizontal direction: WoW orientation (counter-clockwise from north, +x) in
/// engine axes, where engine z is WoW −y.
pub fn yaw_direction(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, -yaw.sin())
}

/// Swing impacts of a chopping loop: the times in `(from, to]` (seconds since the loop
/// started) at which a loop of `loop_secs` reaches its strike at `impact_phase` of it.
pub fn swing_impacts(loop_secs: f32, impact_phase: f32, from: f32, to: f32) -> usize {
    if loop_secs <= 0.0 || to <= from {
        return 0;
    }
    let impact = loop_secs * impact_phase;
    let count = |time: f32| {
        if time < impact {
            0
        } else {
            ((time - impact) / loop_secs).floor() as i64 + 1
        }
    };
    (count(to) - count(from)).max(0) as usize
}

#[cfg(test)]
#[path = "tree_felling_tests.rs"]
mod tests;
