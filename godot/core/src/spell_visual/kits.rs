use super::*;

/// Some Retail food/drink aura kits attach the prop and sound but do not specify a unit
/// animation. Use the consumed-item loop for those held hit-unit kits: Emotes 418
/// STATE_EAT has AnimID 61, also the explicit Drink kit 438's SpellVisualAnim 233 loop.
/// This pairing is inferred from those rows; it does not override authored animations.
pub(super) fn consumption_animation(
    kit: &KitRow,
    target: KitTarget,
    end: VisualEvent,
) -> Option<KitAnimation> {
    const CONSUMPTION_SOUNDS: [u32; 2] = [3373, 3374];
    const EMOTE_EAT: u16 = 61;
    let held = target == KitTarget::HitUnits && end == VisualEvent::AuraEnd;
    let has_consumption_sound = kit
        .sound_kits
        .iter()
        .any(|id| CONSUMPTION_SOUNDS.contains(id));
    (held && has_consumption_sound).then_some(KitAnimation {
        anim_id: EMOTE_EAT,
        looping: true,
        intro: None,
    })
}

fn parse_allowed_scale_range(
    effect_name_id: i64,
    min: f32,
    max: f32,
) -> Result<Option<(f32, f32)>, String> {
    // A zero/zero pair means this row carries no configured range.
    if min == 0.0 && max == 0.0 {
        return Ok(None);
    }
    if !min.is_finite() || !max.is_finite() || min < 0.0 || max < min {
        return Err(format!(
            "SpellVisualEffectName row {effect_name_id}: invalid allowed-scale range {min}..{max}"
        ));
    }
    Ok(Some((min, max)))
}

impl SpellVisualCatalog {
    pub(super) fn read_kits(&mut self, dir: &Path) -> Result<(), String> {
        self.read_effect_names(dir)?;
        let models = self.read_kit_models(dir)?;
        let anims = read_kit_anims(dir)?;
        let alpha = read_procedural_alpha(dir)?;
        let shadowy = read_shadowy_effects(dir)?;
        self.read_kit_effects(dir, &models, &anims, &alpha, &shadowy)
    }

    pub(super) fn read_effect_names(&mut self, dir: &Path) -> Result<(), String> {
        let names = Table::read(dir, "SpellVisualEffectName")?;
        let name_ints = names.ints(["ID", "ModelFileDataID"])?;
        let name_floats = names.floats(["Scale", "Alpha", "MinAllowedScale", "MaxAllowedScale"])?;
        for ([id, model], [scale, alpha, min, max]) in name_ints.into_iter().zip(name_floats) {
            self.effect_names.insert(
                id as u32,
                EffectName {
                    model_fdid: model as u32,
                    scale,
                    alpha,
                    allowed_scale: parse_allowed_scale_range(id, min, max)?,
                },
            );
        }
        Ok(())
    }

    pub(super) fn read_kit_models(&self, dir: &Path) -> Result<HashMap<u32, KitModel>, String> {
        let attaches = Table::read(dir, "SpellVisualKitModelAttach")?;
        let attach_ints = read_attach_ints(&attaches)?;
        let attach_floats = read_attach_floats(&attaches)?;
        let positioners = read_attachment_positioners(dir)?;
        Ok(attach_ints
            .into_iter()
            .zip(attach_floats)
            .filter_map(|(ints, floats)| {
                parse_kit_model(ints, floats, &self.effect_names, &positioners)
            })
            .collect())
    }

    pub(super) fn read_kit_effects(
        &mut self,
        dir: &Path,
        models: &HashMap<u32, KitModel>,
        anims: &HashMap<u32, (i32, i32, u32)>,
        alpha: &HashMap<u32, f32>,
        shadowy: &HashMap<u32, ShadowyEffect>,
    ) -> Result<(), String> {
        let effects = Table::read(dir, "SpellVisualKitEffect")?;
        let mut rows = effects.ints(["ParentSpellVisualKitID", "EffectType", "Effect", "ID"])?;
        // Kit effects in ID order, as authored.
        rows.sort_by_key(|&[kit, _, _, id]| (kit, id));
        for [kit, kind, effect, _] in rows {
            let kit = self.kits.entry(kit as u32).or_default();
            match kind as u32 {
                EFFECT_PROCEDURAL => {
                    if let Some(&value) = alpha.get(&(effect as u32)) {
                        kit.alpha = Some(value);
                    }
                }
                EFFECT_SHADOWY => kit
                    .shadowy_effects
                    .extend(shadowy.get(&(effect as u32)).copied()),
                EFFECT_MODEL_ATTACH => kit.models.extend(models.get(&(effect as u32)).cloned()),
                EFFECT_SOUND_KIT => kit.sound_kits.push(effect as u32),
                EFFECT_UNIT_SOUND => kit.unit_sounds.extend(UnitSound::from_db2(effect as u32)),
                EFFECT_ANIM if kit.anim.is_none() => {
                    kit.anim = anims.get(&(effect as u32)).copied()
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(super) fn read_anims(&mut self, dir: &Path) -> Result<(), String> {
        let segments = Table::read(dir, "AnimKitSegment")?;
        for [kit, order, anim, loop_to, start_condition, start_reference] in segments.ints([
            "ParentAnimKitID",
            "OrderIndex",
            "AnimID",
            "LoopToSegmentIndex",
            "StartCondition",
            "StartConditionParam",
        ])? {
            self.anim_kits
                .entry(kit as u32)
                .or_default()
                .push(SegmentRow {
                    order: order as u32,
                    anim_id: anim as i32,
                    loop_to: loop_to as i32,
                    start_condition: start_condition as u32,
                    start_reference: start_reference as u32,
                });
        }
        for segments in self.anim_kits.values_mut() {
            segments.sort_by_key(|segment| segment.order);
        }
        Ok(())
    }

    /// Resolve an authored two-segment intro followed by a held self-loop.
    /// DB2 AnimKit2275/2276: segments3964–67. Condition2 refers to completion
    /// of the segment at StartConditionParam (mount_special_kit). Other kit
    /// forms keep their existing single-clip projection.
    pub(super) fn kit_animation(
        &self,
        (initial, looped, kit): (i32, i32, u32),
        end: VisualEvent,
    ) -> Option<KitAnimation> {
        let held = end != VisualEvent::OneShot;
        if kit != 0 {
            let segments = self.anim_kits.get(&kit)?;
            let first = segments.first()?;
            if held
                && let [intro, looped] = segments.as_slice()
                && intro.loop_to < 0
                && looped.start_condition == 2
                && looped.start_reference == intro.order
                && looped.loop_to == looped.order as i32
            {
                return Some(KitAnimation {
                    anim_id: anim_id(i64::from(looped.anim_id))?,
                    looping: true,
                    intro: Some(anim_id(i64::from(intro.anim_id))?),
                });
            }
            return Some(KitAnimation {
                anim_id: anim_id(i64::from(first.anim_id))?,
                looping: held && segments.iter().any(|segment| segment.loop_to >= 0),
                intro: None,
            });
        }
        if let Some(id) = anim_id(i64::from(looped)) {
            return Some(KitAnimation {
                anim_id: id,
                looping: held,
                intro: None,
            });
        }
        anim_id(i64::from(initial)).map(|anim_id| KitAnimation {
            anim_id,
            looping: false,
            intro: None,
        })
    }
}

fn parse_kit_model(
    [id, name, attach, positioner, start, anim, end]: [i64; 7],
    [x, y, z, yaw, pitch, roll, scale, delay]: [f32; 8],
    names: &HashMap<u32, EffectName>,
    positioners: &HashMap<i64, Option<u8>>,
) -> Option<(u32, KitModel)> {
    let effect = names.get(&(name as u32))?;
    if effect.model_fdid == 0 {
        return None;
    }
    let model = KitModel {
        model_fdid: effect.model_fdid,
        attachment: positioners
            .get(&positioner)
            .copied()
            .unwrap_or_else(|| attachment(attach)),
        offset: [x, y, z],
        yaw,
        pitch,
        roll,
        scale: scale * effect.scale,
        allowed_scale: effect.allowed_scale,
        alpha: effect.alpha,
        start_delay: delay,
        start_anim_id: anim_id(start),
        anim_id: anim_id(anim),
        end_anim_id: anim_id(end),
    };
    Some((id as u32, model))
}

fn read_attach_ints(attaches: &Table) -> Result<Vec<[i64; 7]>, String> {
    attaches.ints([
        "ID",
        "SpellVisualEffectNameID",
        "AttachmentID",
        "PositionerID",
        "StartAnimID",
        "AnimID",
        "EndAnimID",
    ])
}

/// Wowhead's viewer treats its pre-resolved Positioner as an attachment override.
/// Type 1 is inferred from that output and authored hand effects such as 638657.
fn read_attachment_positioners(dir: &Path) -> Result<HashMap<i64, Option<u8>>, String> {
    let entries: HashMap<_, _> = Table::read(dir, "PositionerStateEntry")?
        .ints(["ID", "SrcValType", "SrcVal"])?
        .into_iter()
        .map(|[id, kind, value]| (id, (kind, value)))
        .collect();
    let states: HashMap<_, _> = Table::read(dir, "PositionerState")?
        .ints(["ID", "PosEntryID"])?
        .into_iter()
        .map(|[id, entry]| (id, entry))
        .collect();
    let mut resolved = HashMap::new();
    let mut unsupported = 0;
    for [id, state] in Table::read(dir, "Positioner")?.ints(["ID", "FirstStateID"])? {
        let entry = states.get(&state).and_then(|entry| entries.get(entry));
        match entry {
            Some(&(1, value)) if (0..=255).contains(&value) => {
                resolved.insert(id, attachment(value));
            }
            Some(&(1, -1)) => {}
            _ => unsupported += 1,
        }
    }
    if unsupported > 0 {
        log::warn!(
            "{unsupported} positioners have unsupported or missing position entries; using their model attachment"
        );
    }
    Ok(resolved)
}

fn read_attach_floats(attaches: &Table) -> Result<Vec<[f32; 8]>, String> {
    attaches.floats([
        "Offset_0",
        "Offset_1",
        "Offset_2",
        "Yaw",
        "Pitch",
        "Roll",
        "Scale",
        "StartDelay",
    ])
}

fn read_shadowy_effects(dir: &Path) -> Result<HashMap<u32, ShadowyEffect>, String> {
    let table = Table::read(dir, "ShadowyEffect")?;
    let ints = table.ints([
        "ID",
        "PrimaryColor",
        "SecondaryColor",
        "AttachPos",
        "Flags",
        "CurveID",
        "Priority",
    ])?;
    let floats = table.floats([
        "Duration",
        "Value",
        "FadeInTime",
        "FadeOutTime",
        "InnerStrength",
        "OuterStrength",
        "InitialDelay",
    ])?;
    Ok(ints
        .into_iter()
        .zip(floats)
        .map(|(ints, floats)| parse_shadowy_effect(ints, floats))
        .collect())
}

fn parse_shadowy_effect(
    [id, primary, secondary, attach, flags, curve, priority]: [i64; 7],
    [duration, value, fade_in, fade_out, inner, outer, delay]: [f32; 7],
) -> (u32, ShadowyEffect) {
    let effect = ShadowyEffect {
        id: id as u32,
        primary_color: primary as u32,
        secondary_color: secondary as u32,
        duration,
        value,
        fade_in_time: fade_in,
        fade_out_time: fade_out,
        attach_pos: attach as u32,
        flags: flags as u32,
        inner_strength: inner,
        outer_strength: outer,
        initial_delay: delay,
        curve_id: curve as u32,
        priority: priority as i32,
    };
    (effect.id, effect)
}

fn read_procedural_alpha(dir: &Path) -> Result<HashMap<u32, f32>, String> {
    let effects = Table::read(dir, "SpellProceduralEffect")?;
    let ids = effects.ints(["ID", "Type"])?;
    let values = effects.floats(["Value_0"])?;
    Ok(ids
        .into_iter()
        .zip(values)
        .filter_map(|([id, kind], [value])| {
            (kind == 14).then_some((id as u32, value.clamp(0.0, 1.0)))
        })
        .collect())
}

fn read_kit_anims(dir: &Path) -> Result<HashMap<u32, (i32, i32, u32)>, String> {
    let anims = Table::read(dir, "SpellVisualAnim")?;
    let anims: HashMap<u32, (i32, i32, u32)> = anims
        .ints(["ID", "InitialAnimID", "LoopAnimID", "AnimKitID"])?
        .into_iter()
        .map(|[id, initial, looped, kit]| (id as u32, (initial as i32, looped as i32, kit as u32)))
        .collect();
    Ok(anims)
}
