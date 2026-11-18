//! Playback of DB2 kits on a detached caster: the spell census, preview kits and placed
//! objects without a unit.
use super::*;
use crate::spell_assets::sound_assets;

/// How a kit's authored models are placed without its original caster.
#[derive(Clone, Copy)]
pub(crate) enum PlacedModels {
    Authored,
    AtAnchor,
    Without(u32),
    SoundOnly,
}

#[derive(Clone, Copy)]
pub(crate) struct PlacedKit {
    pub visual: u32,
    pub kit: u32,
    pub spell: u32,
    /// The authored delay already elapsed when the caller observed the event.
    pub advance_seconds: f32,
    pub models: PlacedModels,
}

impl PlacedKit {
    pub(crate) fn project(self, mut kit: VisualKit) -> VisualKit {
        match self.models {
            PlacedModels::SoundOnly => kit.models.clear(),
            PlacedModels::Without(fdid) => kit.models.retain(|model| model.model_fdid != fdid),
            PlacedModels::AtAnchor => {
                for model in &mut kit.models {
                    model.attachment = None;
                    model.offset = [0.0; 3];
                }
            }
            PlacedModels::Authored => {}
        }
        for model in &mut kit.models {
            model.start_delay = (model.start_delay - self.advance_seconds).max(0.0);
        }
        kit.end = VisualEvent::OneShot;
        kit
    }
}

impl SpellEffects {
    /// Return None while the client catalog or one of the kit's models is loading.
    pub(crate) fn census_prepare(
        &mut self,
        visual: u32,
        kit_id: u32,
    ) -> Result<Option<VisualKit>, String> {
        let Some(kit) = self.lookup_placed_kit(visual, kit_id)? else {
            return Ok(None);
        };
        self.request_kit_assets(&kit);
        Ok(self.kit_models_ready(&kit)?.then_some(kit))
    }

    fn lookup_placed_kit(&mut self, visual: u32, kit_id: u32) -> Result<Option<VisualKit>, String> {
        let Some(catalog) = self.catalog()? else {
            return Ok(None);
        };
        catalog
            .diagnostic_kit(visual, kit_id)
            .map(Some)
            .ok_or_else(|| format!("visual {visual} has no kit {kit_id}"))
    }

    fn request_kit_assets(&mut self, kit: &VisualKit) {
        let models = kit
            .models
            .iter()
            .map(|model| SpellAsset::Model(model.model_fdid));
        let sounds = kit.sounds.iter().flat_map(sound_assets);
        for asset in models.chain(sounds) {
            self.assets.request(asset, Priority::Now);
        }
    }

    fn kit_models_ready(&self, kit: &VisualKit) -> Result<bool, String> {
        for model in &kit.models {
            match self.assets.model(model.model_fdid) {
                None => return Ok(false),
                Some(Err(error)) => return Err(error),
                Some(Ok(_)) => {}
            }
        }
        Ok(true)
    }

    /// Queue all models and sounds this placed event will use, not the models it omits.
    /// Returns false only while the DB2 catalog is not available to queue them.
    pub(crate) fn prefetch_placed_kit(&mut self, spec: PlacedKit) -> Result<bool, String> {
        let Some(kit) = self.lookup_placed_kit(spec.visual, spec.kit)? else {
            return Ok(false);
        };
        self.request_kit_assets(&spec.project(kit));
        Ok(true)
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

    /// Play a one-shot DB2 kit at a placed anchor with no unit. Returns false while
    /// its catalog or a required model is loading.
    pub(crate) fn play_placed_kit(
        &mut self,
        spec: PlacedKit,
        anchor: &Gd<Node3D>,
    ) -> Result<bool, String> {
        let Some(kit) = self.lookup_placed_kit(spec.visual, spec.kit)? else {
            return Ok(false);
        };
        let kit = spec.project(kit);
        self.request_kit_assets(&kit);
        if !self.kit_models_ready(&kit)? {
            return Ok(false);
        }
        self.census_start(&kit, anchor.instance_id(), spec.spell, false);
        let cue = SoundCue {
            unit: 0,
            spell_id: spec.spell,
            kit_id: spec.kit,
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
