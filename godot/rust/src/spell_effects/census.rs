//! Playback of DB2 kits on a detached caster: the spell census, preview kits and placed
//! objects without a unit.
use super::*;

impl SpellEffects {
    /// Return None while the client catalog or one of the kit's models is loading.
    pub(crate) fn census_prepare(
        &mut self,
        visual: u32,
        kit_id: u32,
    ) -> Result<Option<VisualKit>, String> {
        let Some(catalog) = self.catalog()? else {
            return Ok(None);
        };
        let kit = catalog
            .diagnostic_kit(visual, kit_id)
            .ok_or_else(|| format!("visual {visual} has no kit {kit_id}"))?;
        for model in &kit.models {
            self.assets
                .request(SpellAsset::Model(model.model_fdid), Priority::Now);
        }
        for model in &kit.models {
            match self.assets.model(model.model_fdid) {
                None => return Ok(None),
                Some(Err(error)) => return Err(error),
                Some(Ok(_)) => {}
            }
        }
        Ok(Some(kit))
    }

    /// Queue a detached kit, with the EffectName scale range on the AreaTrigger path.
    pub(crate) fn census_start(
        &mut self,
        kit: &VisualKit,
        visual: InstanceId,
        spell: u32,
        apply_allowed_scale_range: bool,
    ) {
        let lifetime = if kit.end == VisualEvent::OneShot {
            Lifetime::OneShot
        } else {
            Lifetime::UntilDetachedEnds { visual }
        };
        self.queue_owned_models(
            kit,
            EffectOwner::Detached(visual),
            lifetime,
            spell,
            apply_allowed_scale_range,
        );
    }

    /// Play `kit` once at `anchor`, a placed object with no unit (a survival tree's cut or
    /// its landing): its models (when `models`) and its own sound kits on the anchor.
    /// `advance` seconds come off every model's start delay: the caller starts the kit at
    /// the moment its delay leads up to. Returns false while its models are loading.
    pub(crate) fn play_placed_kit(
        &mut self,
        (visual, kit_id, spell_id): (u32, u32, u32),
        anchor: &Gd<Node3D>,
        advance: f32,
        models: bool,
        omit_model: Option<u32>,
    ) -> Result<bool, String> {
        let Some(mut kit) = self.census_prepare(visual, kit_id)? else {
            return Ok(false);
        };
        if models {
            for model in &mut kit.models {
                model.start_delay = (model.start_delay - advance).max(0.0);
            }
            if let Some(omit) = omit_model {
                kit.models.retain(|model| model.model_fdid != omit);
            }
            kit.end = VisualEvent::OneShot;
            self.census_start(&kit, anchor.instance_id(), spell_id, false);
        }
        let cue = SoundCue {
            unit: 0,
            spell_id,
            kit_id,
            hold: None,
            source: SoundSource::Kit,
        };
        for sound in &kit.sounds {
            self.play_sound(sound, anchor.clone(), cue)?;
        }
        Ok(true)
    }

    pub(crate) fn census_clear(&mut self, visual: InstanceId) {
        let owner = EffectOwner::Detached(visual);
        self.pending.retain(|pending| pending.owner != owner);
        self.active.retain_mut(|effect| {
            if effect.owner != owner {
                return true;
            }
            if effect.node.is_instance_valid() {
                effect.node.clone().free();
            }
            false
        });
    }

    // Only the debug-built spell census fixture reads these.
    #[cfg(debug_assertions)]
    pub(crate) fn census_advance_animations(
        &mut self,
        visual: InstanceId,
        delta: f64,
    ) -> Result<(), String> {
        for effect in &mut self.active {
            if effect.owner != EffectOwner::Detached(visual) {
                continue;
            }
            if let Some(mut player) = effect
                .node
                .try_get_node_as::<WowAnimationPlayer>("M2Animation")
            {
                player.set_process(false);
                if !player.bind_mut().advance_time_ms(delta * 1000.0) {
                    return Err(format!(
                        "model {} animation advance failed",
                        effect.model_fdid
                    ));
                }
            }
        }
        Ok(())
    }

    // Only the debug-built spell census fixture reads these.
    #[cfg(debug_assertions)]
    pub(crate) fn census_active_models(&self, visual: InstanceId) -> Vec<u32> {
        self.active
            .iter()
            .filter(|effect| effect.owner == EffectOwner::Detached(visual))
            .map(|effect| effect.model_fdid)
            .collect()
    }

    // Only the debug-built spell census fixture reads these.
    #[cfg(debug_assertions)]
    pub(crate) fn census_particles_drawn(&self) -> usize {
        self.pools.drawn()
    }
}
