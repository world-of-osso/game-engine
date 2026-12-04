//! Local M2 footfalls, played through the user's SFX and Master controls.
use std::{collections::HashMap, path::Path};

use game_engine_core::{
    asset_loader::{AssetLoader, Priority},
    client_options_data::SoundOptionsFile,
    spell_visual::{
        VoiceSource,
        footstep_kits::{FootstepKit, FootstepKits},
    },
};
use godot::{
    classes::{AudioStream, AudioStreamOggVorbis, AudioStreamPlayer, AudioStreamPlayer3D, Node3D},
    prelude::*,
};

use crate::{animation::FootfallClock, assets::creature::local_resolver, spell_sounds::pick_file};

pub(super) struct Footsteps {
    pub root: Gd<Node3D>,
    assets: Option<FootstepAssets>,
    streams: HashMap<u32, Gd<AudioStream>>,
    active: Vec<StepPlayer>,
    clock: Option<FootfallClock>,
    warmed_kit: Option<u32>,
}

pub(crate) struct FootstepAssets {
    catalog: FootstepKits,
    loader: AssetLoader<u32, Vec<u8>>,
}

impl FootstepAssets {
    pub fn read(data: &Path) -> Result<Self, String> {
        let catalog = FootstepKits::read(&data.join("db2/active"))?;
        let resolver = local_resolver(data);
        let directory = data.join("sounds");
        let loader = AssetLoader::new("footsteps", 1, move |fdid| {
            let path = directory.join(format!("{fdid}.ogg"));
            let path = resolver.ensure_cached_checked(*fdid, &path)?;
            read_ogg(&path)
        });
        Ok(Self { catalog, loader })
    }
}

/// An instance from an authored event, fixed at the event's contact position when spatial.
enum StepPlayer {
    Local(Gd<AudioStreamPlayer>),
    Spatial(Gd<AudioStreamPlayer3D>),
}

impl StepPlayer {
    fn is_playing(&self) -> bool {
        match self {
            Self::Local(player) => player.is_playing(),
            Self::Spatial(player) => player.is_playing(),
        }
    }

    fn free(self) {
        match self {
            Self::Local(player) => player.free(),
            Self::Spatial(player) => player.free(),
        }
    }
}

pub(crate) struct FootstepSample {
    pub clock: FootfallClock,
    pub position: Vector3,
    pub source: VoiceSource,
}

impl Footsteps {
    pub fn new() -> Self {
        let mut root = Node3D::new_alloc();
        root.set_name("Footsteps");
        Self {
            root,
            assets: None,
            streams: HashMap::new(),
            active: Vec::new(),
            clock: None,
            warmed_kit: None,
        }
    }

    pub fn install(&mut self, assets: FootstepAssets) {
        self.stop();
        self.streams.clear();
        self.assets = Some(assets);
    }

    pub fn observe(
        &mut self,
        sample: FootstepSample,
        surface: u8,
        splash: bool,
        settings: &SoundOptionsFile,
    ) {
        self.collect_finished();
        let Some(assets) = &mut self.assets else {
            return;
        };
        let count = sample.clock.steps_since(self.clock.as_ref());
        self.clock = Some(sample.clock);
        let Some(kit) = assets.catalog.select(sample.source, surface, splash) else {
            return;
        };
        if self.warmed_kit != Some(kit.id) {
            self.warmed_kit = Some(kit.id);
            for file in &kit.files {
                if file.frequency != 0 && assets.loader.state(&file.fdid).is_none() {
                    assets.loader.request(file.fdid, Priority::Now);
                }
            }
        }
        if settings.muted || settings.master_volume == 0.0 || settings.effects_volume == 0.0 {
            return;
        }
        for _ in 0..count {
            if let Some(player) = play_step(
                &mut self.root,
                &self.streams,
                kit,
                sample.position,
                settings,
            ) {
                self.active.push(player);
            }
        }
    }

    pub fn collect_finished(&mut self) {
        let mut index = 0;
        while index < self.active.len() {
            if self.active[index].is_playing() {
                index += 1;
            } else {
                self.active.swap_remove(index).free();
            }
        }
        if let Some(assets) = &mut self.assets {
            for (fdid, bytes) in assets.loader.poll() {
                match bytes.and_then(|bytes| ogg_stream(&bytes, fdid)) {
                    Ok(stream) => {
                        self.streams.insert(fdid, stream);
                    }
                    Err(error) => {
                        godot_error!("Footstep {fdid}: {error}");
                    }
                }
            }
        }
    }

    pub fn stop(&mut self) {
        self.active.drain(..).for_each(StepPlayer::free);
        self.clock = None;
        self.warmed_kit = None;
    }
}

fn play_step(
    root: &mut Gd<Node3D>,
    streams: &HashMap<u32, Gd<AudioStream>>,
    kit: &FootstepKit,
    position: Vector3,
    settings: &SoundOptionsFile,
) -> Option<StepPlayer> {
    let file = pick_file(&kit.files, godot::global::randi() as u32)?;
    // A late asset does not replay the footfall once the foot has left the ground.
    let stream = streams.get(&file.fdid)?;
    let gain = kit.gain(file, settings);
    let pitch = kit.pitch(godot::global::randf() as f32);
    let name = format!("FootstepKit{}", kit.id);
    // Overlapping emitters can have duplicate names. Preserve the authored kit identity.
    let kit_id = i64::from(kit.id).to_variant();
    if settings.listener_at_character {
        let mut player = AudioStreamPlayer::new_alloc();
        player.set_name(&name);
        player.set_meta("sound_kit_id", &kit_id);
        player.set_stream(stream);
        player.set_volume_linear(gain);
        player.set_pitch_scale(pitch);
        root.add_child(&player);
        player.play();
        Some(StepPlayer::Local(player))
    } else {
        let mut player = AudioStreamPlayer3D::new_alloc();
        player.set_name(&name);
        player.set_meta("sound_kit_id", &kit_id);
        player.set_stream(stream);
        player.set_volume_linear(gain);
        player.set_pitch_scale(pitch);
        player.set_unit_size(kit.min_distance.max(f32::EPSILON));
        player.set_max_distance(kit.cutoff);
        let full_volume_db = player.get_volume_db();
        player.set_max_db(full_volume_db);
        root.add_child(&player);
        player.set_global_position(position);
        player.play();
        Some(StepPlayer::Spatial(player))
    }
}

pub(super) fn load_ogg(path: &Path, fdid: u32) -> Result<Gd<AudioStream>, String> {
    ogg_stream(&read_ogg(path)?, fdid)
}

fn read_ogg(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if !bytes.starts_with(b"OggS") {
        return Err(format!("{}: not Ogg data", path.display()));
    }
    Ok(bytes)
}

fn ogg_stream(bytes: &[u8], fdid: u32) -> Result<Gd<AudioStream>, String> {
    let mut stream: Gd<AudioStream> =
        AudioStreamOggVorbis::load_from_buffer(&PackedByteArray::from(bytes))
            .ok_or_else(|| format!("Godot rejected Ogg stream {fdid}"))?
            .upcast();
    stream.set_name(&fdid.to_string());
    Ok(stream)
}
