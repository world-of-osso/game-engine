type EffectPhase = Option<(Phase, Option<(u16, bool, f32)>)>;

use super::*;
use crate::assets::attachments::{attachment_point, visual_attachment_point};

impl SpellEffects {
    /// A node of kit model `effect` (FDID `fdid`) under `parent`, with its particles
    /// placed.
    pub(super) fn build_effect(
        &mut self,
        effect: &EffectModel,
        fdid: u32,
        parent: &Gd<Node3D>,
    ) -> Result<(Gd<Node3D>, Option<PlacedParticles>), String> {
        let effect = match effect {
            EffectModel::M2(effect) => effect,
            EffectModel::Wmo(files) => {
                let built = crate::wmo::scene::build_wmo_node(
                    &files.asset,
                    &files.resolver,
                    &self.data_root,
                    Some(game_engine_core::asset_product::AssetProduct::Retail),
                    &[0],
                    None,
                )?;
                let mut node = built.node;
                if !built.batch_errors.is_empty() {
                    node.free();
                    return Err(format!(
                        "Spell WMO {fdid}: {}",
                        built.batch_errors.join("; ")
                    ));
                }
                node.set_name(&format!("SpellEffect{fdid}"));
                parent.clone().add_child(&node);
                return Ok((node, None));
            }
        };
        let (mut node, missing) = build_model(&effect.model, &effect.path, &[0; 3], None)?;
        if !missing.is_empty() {
            godot_error!("Spell effect model {fdid}: missing textures {missing:?}");
        }
        node.set_name(&format!("SpellEffect{fdid}"));
        parent.clone().add_child(&node);
        let particles = effect.particles.as_ref().map(|particles| {
            self.seed = self.seed.wrapping_add(1);
            let (placed, errors) = self.pools.place(particles, &node, self.seed);
            for error in errors {
                godot_error!("Spell effect model {fdid}: {error}");
            }
            placed
        });
        Ok((node, particles))
    }

    pub(super) fn effects_root(&mut self, world: &WorldUnits) -> Result<Gd<Node3D>, String> {
        if let Some(root) = &self.root
            && root.is_instance_valid()
        {
            return Ok(root.clone());
        }
        let mut parent = world
            .root()
            .ok_or("Spell effects need the world units root")?;
        let mut root = Node3D::new_alloc();
        root.set_name("SpellEffects");
        parent.add_child(&root);
        self.pools.attach(&mut root);
        self.root = Some(root.clone());
        Ok(root)
    }

    /// Spawn the pending models that are due and loaded.
    pub(super) fn spawn_due(&mut self, world: &WorldUnits) -> Result<(), String> {
        let mut errors = Vec::new();
        for pending in std::mem::take(&mut self.pending) {
            let owner_loading = match pending.owner {
                EffectOwner::Unit(unit) => world.unit_visual_loading(unit),
                EffectOwner::Detached(_) => false,
            };
            if !pending.is_due(self.clock, owner_loading) {
                self.pending.push(pending);
                continue;
            }
            match self.assets.model(pending.model.model_fdid) {
                None => self.pending.push(pending),
                Some(Err(error)) => errors.push(format!(
                    "Spell {} kit {}: {error}",
                    pending.spell_id, pending.kit_id
                )),
                Some(Ok(effect)) => {
                    if let Err(error) = self.spawn_kit_model(pending, &effect, world) {
                        errors.push(error);
                    }
                }
            }
        }
        join_errors(errors)
    }

    /// Spawn `pending` at the point of its timeline it has reached since it was due.
    pub(super) fn spawn_kit_model(
        &mut self,
        pending: PendingModel,
        effect: &EffectModel,
        world: &WorldUnits,
    ) -> Result<(), String> {
        let model = &pending.model;
        let late = self.clock - pending.due_at;
        let held = pending.lifetime != Lifetime::OneShot;
        let (clips, timeline) = match effect {
            EffectModel::M2(m2) => {
                let clips = effect_clips(&m2.model, model);
                (clips, phase_at(&clips, held, late))
            }
            EffectModel::Wmo(_) if held => (
                EffectClips {
                    start: (0, 0.0),
                    hold: None,
                    end: None,
                    particle_tail: 0.0,
                },
                Some((Phase::Hold, None)),
            ),
            EffectModel::Wmo(_) => {
                return Err(format!(
                    "Spell {} kit {} WMO {}: one-shot lifetime has no authored clip",
                    pending.spell_id, pending.kit_id, model.model_fdid
                ));
            }
        };
        let Some((phase, clip)) = timeline else {
            godot_print!(
                "Spell {} kit {}: model {} loaded {late:.3} s late, after its kit ended; not shown",
                pending.spell_id,
                pending.kit_id,
                model.model_fdid
            );
            return Ok(());
        };
        let active = self.build_kit_effect(pending, effect, world, clips, phase)?;
        if let Some((clip, looping, seconds)) = clip {
            active.play(clip, looping);
            active.seek(seconds);
        }
        self.active.push(active);
        Ok(())
    }

    pub(super) fn build_kit_effect(
        &mut self,
        pending: PendingModel,
        effect: &EffectModel,
        world: &WorldUnits,
        clips: EffectClips,
        phase: Phase,
    ) -> Result<ActiveEffect, String> {
        let model = &pending.model;
        let parent =
            effect_attachment_node(world, pending.owner, model.attachment).ok_or_else(|| {
                format!(
                    "Spell {} kit {}: owner {:?} has no attachment {:?} for model {}",
                    pending.spell_id,
                    pending.kit_id,
                    pending.owner,
                    model.attachment,
                    model.model_fdid
                )
            })?;
        let owner_scale = owner_model_scale(world, pending.owner)?;
        self.effects_root(world)?;
        let (mut node, particles) = self.build_effect(effect, model.model_fdid, &parent)?;
        node.set_transform(kit_model_transform(model, owner_scale));
        apply_kit_model_alpha(&mut node, model.alpha);
        let ribbons = match effect {
            EffectModel::M2(effect) => {
                match PlacedRibbons::place(&effect.model, &node, &effect.texture_dir) {
                    Ok(ribbons) => ribbons,
                    Err(error) => {
                        node.free();
                        return Err(error);
                    }
                }
            }
            EffectModel::Wmo(_) => None,
        };
        if matches!(effect, EffectModel::M2(_)) {
            self.drape_pending.push(super::DrapeCandidate {
                node: node.clone(),
                last_epoch: None,
                base_plane: 0.0,
                hidden: Vec::new(),
            });
        }
        Ok(ActiveEffect {
            node,
            particles,
            ribbons,
            owner: pending.owner,
            spell_id: pending.spell_id,
            kit_id: pending.kit_id,
            model_fdid: model.model_fdid,
            alpha: model.alpha,
            lifetime: pending.lifetime,
            clips,
            phase,
        })
    }

    /// Re-issue the kits an area trigger replays at `position`, one pass per server pulse.
    /// Retail re-runs the spell's one-shot kits instead of holding them
    /// (native-evidence-12.1.5/AT-visual-held-kit.md).
    pub(crate) fn replay_area_trigger(
        &mut self,
        trigger: u64,
        spell_id: u32,
        position: [f32; 3],
        world: &mut WorldUnits,
    ) -> Result<(), String> {
        let Some(catalog) = self.catalog()? else {
            return Ok(());
        };
        let kits = catalog.area_trigger_kits(spell_id);
        godot_print!(
            "area trigger {trigger} spell {spell_id}: kits {:?} at {position:?}",
            kits.iter().map(|kit| kit.kit_id).collect::<Vec<_>>()
        );
        if kits.is_empty() {
            return Ok(());
        }
        let mut root = self.effects_root(world)?;
        let anchor = match self.area_trigger_anchors.get(&trigger) {
            Some(anchor) if anchor.is_instance_valid() => anchor.clone(),
            _ => {
                let anchor = effect_anchor(
                    &format!("AreaTrigger{trigger}"),
                    Vector3::new(position[0], position[1], position[2]),
                );
                root.add_child(&anchor);
                self.area_trigger_anchors.insert(trigger, anchor.clone());
                anchor
            }
        };
        let visual_id = anchor.instance_id();
        let owner = EffectOwner::Detached(visual_id);
        for kit in &kits {
            // A held display kit already on this anchor is the ground look itself, so a
            // server pulse must not stack a second copy of it.
            if self
                .active
                .iter()
                .any(|effect| effect.owner == owner && effect.kit_id == kit.kit_id)
            {
                continue;
            }
            let apply_allowed_scale_range = kit.end == VisualEvent::DisplayEnd;
            self.census_start(kit, visual_id, spell_id, apply_allowed_scale_range);
        }
        Ok(())
    }

    /// The anchors of the area triggers currently shown, for the offline fixtures.
    pub(crate) fn area_trigger_nodes(&self) -> Vec<Gd<Node3D>> {
        self.area_trigger_anchors
            .values()
            .filter(|anchor| anchor.is_instance_valid())
            .cloned()
            .collect()
    }

    /// Free the anchors of triggers the replica stopped reporting. Only those may be freed:
    /// a trigger the replica never saw (a preview fixture injecting one directly) must keep
    /// its anchor, or the models it queued resolve against a freed node and never draw.
    pub(crate) fn retain_area_triggers(&mut self, retired: &[u64]) {
        self.area_trigger_anchors.retain(|trigger, anchor| {
            let keep = !retired.contains(trigger);
            if !keep && anchor.is_instance_valid() {
                anchor.clone().free();
            }
            keep
        });
    }

    pub(super) fn advance_models(&mut self, delta: f32) {
        self.active.retain_mut(|effect| {
            let alive = effect.node.is_instance_valid() && effect.tick(delta);
            if !alive && effect.node.is_instance_valid() {
                effect.node.clone().free();
            }
            alive
        });
    }

    pub(super) fn draw_particles(&mut self, delta: f32, camera: Transform3D) {
        let view = view_basis(camera);
        self.pools.begin_frame();
        for effect in &mut self.active {
            if let Some(ribbons) = &mut effect.ribbons {
                let emitting = !matches!(effect.phase, Phase::End(_) | Phase::Tail(_));
                if let Err(error) =
                    ribbons.update_and_draw(&effect.node, delta, effect.alpha, emitting)
                {
                    godot_error!("Spell ribbon model{}: {error}", effect.model_fdid);
                }
            }
            if let Some(particles) = &mut effect.particles {
                particles.update_and_draw(
                    &effect.node,
                    delta,
                    effect.alpha,
                    &view,
                    &mut self.pools,
                );
            }
        }
        for missile in &mut self.missiles {
            if let MissileModel::Shown(model, Some(particles)) = &mut missile.model {
                particles.update_and_draw(model, delta, 1.0, &view, &mut self.pools);
            }
        }
        self.pools.end_frame();
    }
}

fn apply_kit_model_alpha(node: &mut Gd<Node3D>, alpha: f32) {
    let meshes = node
        .find_children_ex("*")
        .type_("MeshInstance3D")
        .owned(false)
        .done();
    for mesh in meshes.iter_shared() {
        mesh.cast::<godot::classes::MeshInstance3D>()
            .set_transparency(1.0 - alpha);
    }
}

impl PendingModel {
    pub(super) fn is_due(&self, clock: f32, owner_loading: bool) -> bool {
        self.due_at <= clock && (self.model.attachment.is_none() || !owner_loading)
    }
}

impl ActiveEffect {
    fn play(&self, clip: u16, looping: bool) {
        if let Some(mut player) = self
            .node
            .try_get_node_as::<WowAnimationPlayer>("M2Animation")
            && let Err(error) = player.bind_mut().play_clip(clip, looping)
        {
            godot_error!("Spell effect model {}: {error}", self.model_fdid);
        }
    }

    /// Jump `seconds` into the clip just played (a late model catching up).
    fn seek(&self, seconds: f32) {
        if seconds > 0.0
            && let Some(mut player) = self
                .node
                .try_get_node_as::<WowAnimationPlayer>("M2Animation")
        {
            player
                .bind_mut()
                .advance_time_ms(f64::from(seconds) * 1000.0);
        }
    }

    /// The kit ended: its end clip, else the particle tail.
    pub(super) fn finish(&mut self) {
        self.phase = match self.clips.end {
            Some((clip, seconds)) => {
                self.play(clip, false);
                Phase::End(seconds)
            }
            None => Phase::Tail(self.clips.particle_tail),
        };
    }

    /// Advance the phase; `false` once the model is done.
    fn tick(&mut self, delta: f32) -> bool {
        match &mut self.phase {
            Phase::Start(left) => {
                *left -= delta;
                if *left <= 0.0 {
                    if self.lifetime == Lifetime::OneShot {
                        self.finish();
                    } else {
                        // Held: Hold loops, else the start clip does.
                        self.play(self.clips.hold.unwrap_or(self.clips.start.0), true);
                        self.phase = Phase::Hold;
                    }
                }
                true
            }
            Phase::Hold => true,
            Phase::End(left) => {
                *left -= delta;
                if *left <= 0.0 {
                    self.phase = Phase::Tail(self.clips.particle_tail);
                }
                true
            }
            Phase::Tail(left) => {
                *left -= delta;
                *left > 0.0
            }
        }
    }
}

/// Where a kit model's timeline stands `seconds` after it started: its phase and the
/// clip it plays (id, looping, seconds into the clip), or `None` once a one-shot is
/// over. One-shots play Start, then End, then the particle tail; held kits loop their
/// Hold (else Start) clip after Start until their end event.
pub(crate) fn phase_at(clips: &EffectClips, held: bool, seconds: f32) -> EffectPhase {
    let (start, start_secs) = clips.start;
    if seconds < start_secs {
        return Some((
            Phase::Start(start_secs - seconds),
            Some((start, false, seconds)),
        ));
    }
    let seconds = seconds - start_secs;
    if held {
        let clip = clips.hold.unwrap_or(start);
        return Some((Phase::Hold, Some((clip, true, seconds))));
    }
    let seconds = match clips.end {
        Some((end, end_secs)) if seconds < end_secs => {
            return Some((Phase::End(end_secs - seconds), Some((end, false, seconds))));
        }
        Some((_, end_secs)) => seconds - end_secs,
        None => seconds,
    };
    (seconds < clips.particle_tail).then_some((Phase::Tail(clips.particle_tail - seconds), None))
}

/// Attachment19 is GROUND (`wow.export/src/js/wow/EquipmentSlots.js:97`).
/// It anchors to the observed unit ground origin, including static scenery whose
/// M2 has no attachment table (Sealamp2358259, Spire1625030). No authored bone
/// or alternate position is synthesized; other attachment IDs require their rig.
const GROUND_ATTACHMENT: u8 = 19;

/// Detached anchor with the rig a kit model's attachments resolve against: the preview
/// kits build the same tree, so a trigger replay can place hand- and ground-attached models.
pub(crate) fn effect_anchor(name: &str, position: Vector3) -> Gd<Node3D> {
    let mut anchor = Node3D::new_alloc();
    anchor.set_name(name);
    anchor.set_position(position);
    let mut model = Node3D::new_alloc();
    model.set_name("NpcModel");
    let mut skeleton = Node3D::new_alloc();
    skeleton.set_name("Skeleton3D");
    model.add_child(&skeleton);
    for attachment in 0..=60u8 {
        let mut bone = Node3D::new_alloc();
        bone.set_name(&format!("AttachmentBone{attachment}"));
        let mut point = Node3D::new_alloc();
        point.set_name(&format!("Attachment{attachment}"));
        bone.add_child(&point);
        skeleton.add_child(&bone);
    }
    let mut ground = Node3D::new_alloc();
    ground.set_name("AttachmentGround");
    skeleton.add_child(&ground);
    anchor.add_child(&model);
    anchor
}

fn effect_attachment_node(
    world: &WorldUnits,
    owner: EffectOwner,
    attachment: Option<u8>,
) -> Option<Gd<Node3D>> {
    match owner {
        EffectOwner::Unit(unit) => attachment_node(world, unit, attachment),
        EffectOwner::Detached(visual) => {
            let root = Gd::<Node3D>::try_from_instance_id(visual).ok()?;
            match attachment {
                None | Some(GROUND_ATTACHMENT) => Some(root),
                Some(attachment) => visual_attachment_point(&root, u32::from(attachment)),
            }
        }
    }
}

/// Authored rig attachment, or the unit ground origin for GROUND/no attachment.
pub(super) fn attachment_node(
    world: &WorldUnits,
    id: u64,
    attachment: Option<u8>,
) -> Option<Gd<Node3D>> {
    match attachment {
        None | Some(GROUND_ATTACHMENT) => world.unit_node(id),
        Some(attachment) => attachment_point(&world.unit_model_node(id)?, u32::from(attachment)),
    }
}

/// M2 attachment 56 (VirtualSpellDirected) is not authored in character models; it is
/// taken as the midpoint of the SpellLeftHand (21) and SpellRightHand (22) points
/// (inferred: the retail rule for virtual attachments is not documented).
const VIRTUAL_SPELL_DIRECTED: u8 = 56;
const SPELL_HANDS: [u8; 2] = [21, 22];

/// World position of unit `id`'s `attachment` (`None`: the unit's origin). A missing
/// authored attachment is reported and resolves to the unit's origin.
pub(super) fn attachment_position(
    world: &WorldUnits,
    id: u64,
    attachment: Option<u8>,
) -> Option<Vector3> {
    if let Some(node) = attachment_node(world, id, attachment) {
        return Some(node.get_global_position());
    }
    if attachment == Some(VIRTUAL_SPELL_DIRECTED) {
        let hands: Vec<Vector3> = SPELL_HANDS
            .iter()
            .filter_map(|&hand| attachment_node(world, id, Some(hand)))
            .map(|node| node.get_global_position())
            .collect();
        if hands.len() == SPELL_HANDS.len() {
            return Some((hands[0] + hands[1]) * 0.5);
        }
    }
    let origin = world.unit_node(id)?.get_global_position();
    godot_error!("Unit {id} has no attachment {attachment:?}; the spell missile uses its origin");
    Some(origin)
}

/// A missile model's basis flying along `direction`: an M2 faces WoW +X (Godot +X), so
/// looking_at's -Z front turns a quarter turn about Y.
pub(super) fn missile_basis(direction: Vector3, scale: f32) -> Basis {
    let facing = Basis::looking_at(direction.normalized())
        * Basis::from_euler(EulerOrder::YXZ, Vector3::new(0.0, FRAC_PI_2, 0.0));
    facing.scaled(Vector3::ONE * scale)
}

/// A missile at `position` moving `step` yards straight at `goal`: its next position,
/// or `None` when it arrives within this step.
pub(crate) fn missile_step(position: Vector3, goal: Vector3, step: f32) -> Option<Vector3> {
    let to_goal = goal - position;
    (to_goal.length() > step).then(|| position + to_goal.normalized() * step)
}

pub(super) fn wow_vec3([x, y, z]: [f32; 3]) -> Vector3 {
    Vector3::new(x, z, -y)
}

/// Human male `CreatureModelData.GeoBox` height (FDID 1011653) from active and Forever
/// 1.60.1.70205 exports; the authored kit size remains 1x at this body height.
const REFERENCE_PLAYER_MODEL_HEIGHT: f32 = 2.117_911;

/// Scale unit-owned kits from their owner's visible body meshes. Detached anchors do not
/// receive the owner-body factor; their kit scale comes from `queue_owned_models`.
fn owner_model_scale(world: &WorldUnits, owner: EffectOwner) -> Result<Option<f32>, String> {
    let root = match owner {
        EffectOwner::Unit(unit) => world
            .unit_model_node(unit)
            .ok_or_else(|| format!("Unit {unit} has no model for an attached spell effect"))?,
        EffectOwner::Detached(visual) => Gd::<Node3D>::try_from_instance_id(visual)
            .map_err(|_| "Detached spell visual owner is unavailable".to_owned())?,
    };
    let height = model_mesh_height(&root)?;
    let height = match (owner, height) {
        (EffectOwner::Unit(_), Some(height)) => height,
        (EffectOwner::Unit(unit), None) => {
            return Err(format!(
                "Unit {unit} has no visible body mesh for an attached spell effect"
            ));
        }
        (EffectOwner::Detached(_), Some(height)) => height,
        (EffectOwner::Detached(_), None) => return Ok(None),
    };
    Ok(Some(height / REFERENCE_PLAYER_MODEL_HEIGHT))
}

fn model_mesh_height(root: &Gd<Node3D>) -> Result<Option<f32>, String> {
    let model = root
        .try_get_node_as::<Node3D>("NpcModel")
        .filter(|model| model.has_meta(crate::assets::M2_BOUNDS_META))
        .or_else(|| {
            root.try_get_node_as::<Node3D>("PlayerModel")
                .filter(|model| model.has_meta(crate::assets::M2_BOUNDS_META))
        })
        .or_else(|| {
            root.has_meta(crate::assets::M2_BOUNDS_META)
                .then(|| root.clone())
        });
    let Some(model) = model else {
        return Ok(None);
    };
    let height = crate::world_models::mesh_bounds(&model).size.y;
    if !height.is_finite() || height <= 0.0 {
        return Err(format!(
            "Model {} has invalid visible mesh height {height}",
            model.get_name()
        ));
    }
    Ok(Some(height))
}

/// Offset, yaw/pitch/roll and scale of a kit model in its attachment's frame.
pub(super) fn kit_model_transform(model: &KitModel, owner_scale: Option<f32>) -> Transform3D {
    let owner_scale = owner_scale.unwrap_or(1.0);
    let rotation = Basis::from_euler(
        EulerOrder::YXZ,
        Vector3::new(model.pitch, model.yaw, model.roll),
    );
    Transform3D::new(
        rotation.scaled(Vector3::ONE * (model.scale * owner_scale)),
        wow_vec3(model.offset) * owner_scale,
    )
}

/// The model's start, hold and end clips (the kit's, else Stand/Hold/Decay) that it
/// has, with the seconds they last, and the longest particle life.
pub(super) fn effect_clips(model: &m2::Model, kit: &KitModel) -> EffectClips {
    let clip = |id: u16| {
        model
            .sequences
            .iter()
            .find(|sequence| sequence.id == id && sequence.variation_id == 0)
            .map(|sequence| (id, sequence.duration as f32 / 1000.0))
    };
    let start = clip(kit.start_anim_id.unwrap_or(STAND))
        .or_else(|| clip(STAND))
        .unwrap_or((STAND, 0.0));
    let particle_tail = model
        .particle_emitters
        .iter()
        .map(|emitter| emitter.lifespan + emitter.lifespan_variation)
        .chain(
            model
                .ribbon_emitters
                .iter()
                .map(|emitter| emitter.edge_lifetime),
        )
        .fold(0.0, f32::max);
    EffectClips {
        start,
        hold: clip(kit.anim_id.unwrap_or(HOLD)).map(|(id, _)| id),
        end: clip(kit.end_anim_id.unwrap_or(DECAY)),
        particle_tail,
    }
}
