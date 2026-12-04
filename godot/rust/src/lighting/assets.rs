//! Authored light catalogs loaded on the terrain asset worker.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use game_engine_core::{
    light_lookup_data::{
        LightEntry, LightParamsSlot, ZoneLight, light_params_blend, parse_zone_lights,
    },
    lighting_assets::{
        LightKeyframes, linear_to_authored_rgb, parse_light_csv, parse_light_data_csv,
    },
    retail_fog::{
        FogKeyframes, FogResult, mix_fog, parse_fog_keyframes, sample_fog_blend, sun_fog_direction,
    },
    retail_light_data::{RetailLightColors, RetailLightData, scene_light},
    sky_bodies::{
        LIGHT_PARAMS_HIDE_MOONS, LIGHT_PARAMS_HIDE_STARS, LIGHT_PARAMS_HIDE_SUN,
        LIGHT_PARAMS_SUN_POSITION, PLANET_FDIDS, PlanetDraw, STARS_FDID, SkyboxDraw, planet_draws,
        skybox_draws, stars_alpha,
    },
    sky_lightdata_data::{RetailFog, SkyColorSet, lerp_color_sets, retail_fog, sample_light_blend},
};

use crate::assets::creature::{
    authored_asset_resolver, cache_model_files, cache_required, local_resolver,
};
use game_engine_core::asset_product::AssetProduct;
use game_engine_core::player_model_data::FOREVER_DB2_DIR;
use osso_asset_resolver::CascListfileResolver;

pub(crate) struct LightingCatalog {
    lights: Vec<LightEntry>,
    zone_lights: Vec<ZoneLight>,
    keyframes: LightKeyframes,
    fog_keyframes: FogKeyframes,
    /// `LightParams` Water/Ocean Shallow/Deep alphas and flags by LightParams ID.
    liquid_alphas: HashMap<u32, LiquidAlphas>,
    light_params_flags: HashMap<u32, u32>,
    /// LightSkybox `(SkyboxFileDataID, Flags)` by LightParams ID, for those with one.
    skyboxes: HashMap<u32, (u32, u32)>,
    pub data_root: PathBuf,
    /// The stars model, extracted from local CASC with its skin and textures.
    pub stars_path: PathBuf,
    // Product-local LightParams IDs can collide; never merge their keyed rows.
    forever_maps: HashSet<u32>,
    forever_catalog: Option<Result<Box<Self>, String>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct LiquidAlphas {
    river: [f32; 2],
    ocean: [f32; 2],
}

pub(crate) struct LightingSample {
    pub retail: RetailLightData,
    pub fog: FogResult,
    /// World direction toward the sun disc, for the fog's sun scattering.
    pub fog_sun_direction: [f32; 3],
    pub sky: SkyColorSet<[f32; 3]>,
    pub water: WaterLight,
    /// The stars model's alpha, `None` when no stars are drawn.
    pub stars_alpha: Option<f32>,
    pub skyboxes: Vec<SkyboxDraw>,
    /// The sun and moon discs shown at this time and Light.
    pub planets: Vec<PlanetDraw>,
}

/// Scene inputs of the retail water material in authored RGB (WebWowViewerCpp
/// DayNightLightHolder.cpp:928-937 liquid colours and alphas; MapSceneRenderer.cpp:194-203
/// close/far colour with shallow/deep alpha, specular = SunColor; :297-315 underwater fog
/// from the Light's underwater LightParams slot).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WaterLight {
    pub river_close: [f32; 4],
    pub river_far: [f32; 4],
    pub ocean_close: [f32; 4],
    pub ocean_far: [f32; 4],
    pub specular: [f32; 3],
    pub underwater_fog: RetailFog,
    pub underwater_fog_color: [f32; 3],
}

impl WaterLight {
    /// Scales the liquid colours (not their alphas) with the scene light: a survival
    /// night darkens water as it darkens the land.
    pub fn scale(&mut self, factor: f32) {
        for color in [
            &mut self.river_close,
            &mut self.river_far,
            &mut self.ocean_close,
            &mut self.ocean_far,
        ] {
            for channel in &mut color[..3] {
                *channel *= factor;
            }
        }
        for color in [&mut self.specular, &mut self.underwater_fog_color] {
            *color = color.map(|channel| channel * factor);
        }
    }
}

impl LightingCatalog {
    pub fn read(data_root: &Path) -> Result<Self, String> {
        let db2 = data_root.join("db2/active");
        let mut catalog = Self::read_tables(data_root, data_root, &db2)?;
        catalog.forever_maps = read_forever_map_ids(data_root)?;
        if !catalog.forever_maps.is_empty() {
            let tables = data_root.join(FOREVER_DB2_DIR);
            let forever = Self::read_tables(data_root, &tables, &tables).map(Box::new);
            if let Err(error) = &forever {
                eprintln!("Failed to read Forever lighting: {error}");
            }
            catalog.forever_catalog = Some(forever);
        }
        Ok(catalog)
    }

    fn read_tables(data_root: &Path, tables: &Path, params: &Path) -> Result<Self, String> {
        let read = |path: &Path| {
            use game_engine_core::csv_util::{read_csv_text, read_retail_alias_text};
            let text = if tables == data_root {
                read_retail_alias_text(path)
            } else {
                read_csv_text(path)
            };
            text.map_err(|error| format!("Cannot read {}: {error}", path.display()))
        };
        let lights_path = tables.join("Light.csv");
        let lights = parse_light_csv(&read(&lights_path)?)
            .map_err(|error| format!("{}: {error}", lights_path.display()))?;
        let keyframe_path = tables.join("LightData.csv");
        let (keyframes, fog_keyframes) = parse_keyframes(&keyframe_path, &read(&keyframe_path)?)?;
        let zone_lights = parse_zone_lights(
            &read(&tables.join("ZoneLight.csv"))?,
            &read(&tables.join("ZoneLightPoint.csv"))?,
        )
        .map_err(|error| format!("{}: {error}", tables.display()))?;
        let (liquid_alphas, light_params_flags, params_skybox) =
            parse_light_params(&params.join("LightParams.csv"))?;
        let skyboxes = read_light_skyboxes(&params.join("LightSkybox.csv"), &params_skybox)?;
        let stars_path =
            cache_stars(data_root).map_err(|error| format!("Stars model {STARS_FDID}: {error}"))?;
        cache_planet_textures(data_root)?;
        Ok(Self {
            lights,
            zone_lights,
            keyframes,
            fog_keyframes,
            liquid_alphas,
            light_params_flags,
            skyboxes,
            data_root: data_root.to_path_buf(),
            stars_path,
            forever_maps: HashSet::new(),
            forever_catalog: None,
        })
    }

    pub(crate) fn sky_product(&self, map_id: u32) -> AssetProduct {
        if self.forever_maps.contains(&map_id) {
            AssetProduct::Forever
        } else {
            AssetProduct::Retail
        }
    }

    pub fn sample(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
    ) -> Result<LightingSample, String> {
        self.sample_weather(map_id, wow_position, minutes, 0.0)
    }

    /// The light at `wow_position` with the Light's Storm LightParams (Light.db2
    /// `LightParamsID[2]`, wowdev Light: "storm weather") mixed over the Clear ones by
    /// `storm` (survival weather). At 0 it is [`Self::sample`].
    pub fn sample_weather(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
        storm: f32,
    ) -> Result<LightingSample, String> {
        if self.forever_maps.contains(&map_id) {
            let catalog = self
                .forever_catalog
                .as_ref()
                .ok_or_else(|| format!("Forever map {map_id} has no lighting catalog"))?;
            return catalog
                .as_ref()
                .map_err(|error| format!("Forever map {map_id}: {error}"))?
                .sample_weather(map_id, wow_position, minutes, storm);
        }
        let weights = self.blend_weights(map_id, wow_position, LightParamsSlot::Clear)?;
        let mut sky = self.sample_sky(&weights, minutes, map_id, wow_position)?;
        let alphas = self.blend_liquid_alphas(&weights)?;
        let mut fog = sample_fog_blend(
            &self.fog_keyframes,
            &self.light_params_flags,
            &weights,
            minutes,
        )
        .ok_or_else(|| format!("No authored fog for map {map_id} at {wow_position:?}"))?;
        if storm > 0.0
            && let Some((storm_sky, storm_fog)) = self.sample_storm(map_id, wow_position, minutes)
        {
            sky = lerp_color_sets(&sky, &storm_sky, storm, lerp_rgb);
            fog = mix_fog(&fog, &storm_fog, storm);
        }
        let retail = scene_light(&retail_colors(&sky), minutes);
        // getLightResultsFromDB :850-851: the sky's fog band leans toward the end fog colour
        // by farClip / EndFogColorDistance.
        let toward_end = (FOG_FAR_CLIP / fog.end_fog_color_distance).clamp(0.0, 1.0);
        sky.fog_color = lerp_rgb(sky.fog_color, fog.end_fog_color, toward_end);
        let (colors, color_source) = self.water_colors(&sky, map_id, wow_position, minutes);
        let mut water = WaterLight {
            river_close: with_alpha(colors[0], alphas.river[0]),
            river_far: with_alpha(colors[1], alphas.river[1]),
            ocean_close: with_alpha(colors[2], alphas.ocean[0]),
            ocean_far: with_alpha(colors[3], alphas.ocean[1]),
            specular: linear_to_authored_rgb(sky.sun_color),
            underwater_fog: INERT_UNDERWATER_FOG,
            underwater_fog_color: [0.0; 3],
        };
        if std::env::var_os("GAME_ENGINE_WATER_DEBUG").is_some() {
            eprintln!(
                "WATER COLOURS map {map_id} at {wow_position:?} minutes {minutes}: river {:?}/{:?} ocean {:?}/{:?} from {}",
                water.river_close,
                water.river_far,
                water.ocean_close,
                water.ocean_far,
                match color_source {
                    Some(id) => format!("the fixed LightParams row {id}"),
                    None => "the zone sample".to_owned(),
                }
            );
        }
        if let Some(underwater) = self.sample_underwater(map_id, wow_position, minutes) {
            water.underwater_fog = retail_fog(&underwater);
            water.underwater_fog_color = linear_to_authored_rgb(underwater.fog_color);
        }
        Ok(LightingSample {
            retail,
            fog,
            fog_sun_direction: sun_fog_direction(minutes),
            sky,
            water,
            stars_alpha: stars_alpha(minutes, self.blend_flag(&weights, LIGHT_PARAMS_HIDE_STARS)),
            skyboxes: skybox_draws(&weights, |params| self.skyboxes.get(&params).copied()),
            planets: planet_draws(
                minutes,
                self.blend_flag(&weights, LIGHT_PARAMS_HIDE_SUN),
                self.blend_flag(&weights, LIGHT_PARAMS_HIDE_MOONS),
                self.blend_flag(&weights, LIGHT_PARAMS_SUN_POSITION),
            ),
        })
    }

    /// The Storm LightParams blend's sky and fog. Like the underwater blend it skips
    /// LightParams without keyframes; with none left there is no storm light.
    fn sample_storm(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
    ) -> Option<(SkyColorSet<[f32; 3]>, FogResult)> {
        let weights: Vec<_> = light_params_blend(
            &self.lights,
            &self.zone_lights,
            map_id,
            wow_position,
            LightParamsSlot::Storm,
        )
        .iter()
        .filter(|light| {
            self.keyframes
                .get(&light.light_params_id)
                .is_some_and(|rows| !rows.is_empty())
        })
        .map(|light| (light.light_params_id, light.weight))
        .collect();
        let sky = sample_light_blend(&self.keyframes, &weights, minutes, lerp_rgb)?;
        let fog = sample_fog_blend(
            &self.fog_keyframes,
            &self.light_params_flags,
            &weights,
            minutes,
        )?;
        Some((sky, fog))
    }

    /// LightParams flag `flag` as a blendable 0/1 overlaid by weight, as
    /// `calcLightParamResult` turns flags into `SkyBodyData` blends.
    fn blend_flag(&self, weights: &[(u32, f32)], flag: u32) -> f32 {
        weights.iter().fold(0.0, |blended, &(id, weight)| {
            let set = self
                .light_params_flags
                .get(&id)
                .is_some_and(|f| f & flag != 0);
            lerp(blended, f32::from(u8::from(set)), weight)
        })
    }

    /// The underwater LightParams blend. Like the reference's day/night blend it skips
    /// LightParams without keyframes (21 authored Lights name such underwater slots); with none
    /// left the fog is inert (MapSceneRenderer.cpp:310-313 "no data -> inert fog").
    fn sample_underwater(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
    ) -> Option<SkyColorSet<[f32; 3]>> {
        let weights: Vec<_> = light_params_blend(
            &self.lights,
            &self.zone_lights,
            map_id,
            wow_position,
            LightParamsSlot::ClearUnderwater,
        )
        .iter()
        .map(|light| (light.light_params_id, light.weight))
        .collect();
        sample_light_blend(&self.keyframes, &weights, minutes, lerp_rgb)
    }

    fn blend_weights(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        slot: LightParamsSlot,
    ) -> Result<Vec<(u32, f32)>, String> {
        let blend = light_params_blend(&self.lights, &self.zone_lights, map_id, wow_position, slot);
        for light in &blend {
            if self
                .keyframes
                .get(&light.light_params_id)
                .is_none_or(Vec::is_empty)
            {
                return Err(format!(
                    "LightParams {} has no authored keyframes",
                    light.light_params_id
                ));
            }
        }
        Ok(blend
            .iter()
            .map(|light| (light.light_params_id, light.weight))
            .collect())
    }

    fn sample_sky(
        &self,
        weights: &[(u32, f32)],
        minutes: f32,
        map_id: u32,
        wow_position: [f32; 3],
    ) -> Result<SkyColorSet<[f32; 3]>, String> {
        sample_light_blend(&self.keyframes, weights, minutes, lerp_rgb)
            .ok_or_else(|| format!("No authored lighting for map {map_id} at {wow_position:?}"))
    }

    /// The four liquid colours, in `[river close, river far, ocean close, ocean far]` order.
    ///
    /// A zone sample authors them on retail, but the Forever `LightData` rows leave all four
    /// water columns at zero on every zone slot; in that DB2 the only row that authors water
    /// colour is the Light's fixed record slot (`Death`, record 4 of the eight the environment
    /// block copies — `ENV-RECORD-WRITER.md` §2.1). Only the channels the zone leaves zero are
    /// filled from it, so retail water keeps its per-zone colour, and a colour that is zero in
    /// both stays zero instead of being replaced by an invented default. The returned id is
    /// the LightParams row that supplied the fallback, for the debug log.
    fn water_colors(
        &self,
        sky: &SkyColorSet<[f32; 3]>,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
    ) -> ([[f32; 3]; 4], Option<u32>) {
        let zone = [
            sky.river_close_color,
            sky.river_far_color,
            sky.ocean_close_color,
            sky.ocean_far_color,
        ];
        if zone.iter().all(|color| *color != [0.0; 3]) {
            return (zone, None);
        }
        let Some((id, fixed)) = self.fixed_water_colors(map_id, wow_position, minutes) else {
            return (zone, None);
        };
        let pick = |zone: [f32; 3], fixed: [f32; 3]| if zone == [0.0; 3] { fixed } else { zone };
        (
            std::array::from_fn(|index| pick(zone[index], fixed[index])),
            Some(id),
        )
    }

    /// The authored water colours of the Light's fixed record slot, or `None` when that slot
    /// has no Light or authors no water colour either.
    fn fixed_water_colors(
        &self,
        map_id: u32,
        wow_position: [f32; 3],
        minutes: f32,
    ) -> Option<(u32, [[f32; 3]; 4])> {
        let weights = self
            .blend_weights(map_id, wow_position, LightParamsSlot::Death)
            .ok()?;
        let id = *weights.first().map(|(id, _)| id)?;
        let sky = self
            .sample_sky(&weights, minutes, map_id, wow_position)
            .ok()?;
        let colors = [
            sky.river_close_color,
            sky.river_far_color,
            sky.ocean_close_color,
            sky.ocean_far_color,
        ];
        colors
            .iter()
            .any(|color| *color != [0.0; 3])
            .then_some((id, colors))
    }

    /// Overlays each LightParams' alphas by its weight, as `sample_light_blend` does colours.
    fn blend_liquid_alphas(&self, weights: &[(u32, f32)]) -> Result<LiquidAlphas, String> {
        let mut blended: Option<LiquidAlphas> = None;
        for &(id, weight) in weights {
            let alphas = *self
                .liquid_alphas
                .get(&id)
                .ok_or_else(|| format!("LightParams {id} has no DB2 row"))?;
            blended = Some(match blended {
                None => alphas,
                Some(base) => LiquidAlphas {
                    river: std::array::from_fn(|i| lerp(base.river[i], alphas.river[i], weight)),
                    ocean: std::array::from_fn(|i| lerp(base.ocean[i], alphas.ocean[i], weight)),
                },
            });
        }
        blended.ok_or_else(|| "No LightParams for liquid alphas".into())
    }
}

fn parse_keyframes(path: &Path, text: &str) -> Result<(LightKeyframes, FogKeyframes), String> {
    let keyframes =
        parse_light_data_csv(text).map_err(|error| format!("{}: {error}", path.display()))?;
    let fog = parse_fog_keyframes(text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok((keyframes, fog))
}

fn read_forever_map_ids(data_root: &Path) -> Result<HashSet<u32>, String> {
    let retail = read_text(&data_root.join("db2/active/Map.csv"))?;
    let forever = read_text(&data_root.join(FOREVER_DB2_DIR).join("Map.csv"))?;
    forever_only_map_ids(&retail, &forever)
}

fn forever_only_map_ids(retail: &str, forever: &str) -> Result<HashSet<u32>, String> {
    use game_engine_core::{
        csv_util::{header_index, parse_csv_records},
        map_catalog::MapCatalog,
    };

    let retail_maps = MapCatalog::parse(retail, retail)?;
    let merged_maps = MapCatalog::parse(retail, forever)?;
    let records = parse_csv_records(forever);
    let header = records.first().ok_or("Forever Map.csv is empty")?;
    let id_column = header_index(header, "ID", Path::new("Forever Map.csv"))?;
    let ids = records
        .iter()
        .skip(1)
        .filter(|row| row.len() > 1)
        .map(|row| {
            row[id_column]
                .parse::<u32>()
                .map_err(|error| format!("Forever Map.csv: {error}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ids
        .into_iter()
        .filter(|id| retail_maps.by_id(*id).is_none() && merged_maps.by_id(*id).is_some())
        .collect())
}

/// Extracts the stars model, its skin and its TXID textures from local CASC (no listfile
/// lookups: the sky loader reads textures by FDID).
fn cache_stars(data_root: &Path) -> Result<PathBuf, String> {
    cache_sky_model_with_resolver(&local_resolver(data_root), data_root, STARS_FDID)
}

/// Extracts the sun and moon disc textures from local CASC.
fn cache_planet_textures(data_root: &Path) -> Result<(), String> {
    let resolver = local_resolver(data_root);
    for fdid in PLANET_FDIDS {
        let destination = data_root.join("textures").join(format!("{fdid}.blp"));
        resolver
            .ensure_cached(fdid, &destination)?
            .ok_or_else(|| format!("planet texture {fdid} not in local CASC"))?;
    }
    Ok(())
}

/// Extracts sky model `fdid` (stars, a LightSkybox) with its skin and batch textures from
/// local CASC; returns the cached model path.
pub(crate) fn cache_sky_model(
    data_root: &Path,
    product: AssetProduct,
    fdid: u32,
) -> Result<PathBuf, String> {
    let resolver = authored_asset_resolver(data_root, product, fdid, "m2")?;
    cache_sky_model_with_resolver(&resolver, data_root, fdid)
}

fn cache_sky_model_with_resolver(
    resolver: &CascListfileResolver,
    data_root: &Path,
    fdid: u32,
) -> Result<PathBuf, String> {
    let path = cache_model_files(resolver, data_root, fdid)?;
    let model = crate::assets::read_model_file(&path)?;
    for batch in game_engine_core::m2::resolve_render_batches(&model, &[0; 3], true, |_| None)? {
        for texture in [batch.texture_fdid, batch.texture_2_fdid]
            .into_iter()
            .flatten()
            .chain(batch.extra_texture_fdids)
        {
            let destination = data_root.join("textures").join(format!("{texture}.blp"));
            cache_required(resolver, texture, &destination)?;
        }
    }
    Ok(path)
}

/// LightSkybox `(SkyboxFileDataID, Flags)` of each LightParams in `params_skybox`.
fn read_light_skybox_rows(path: &Path) -> Result<HashMap<u32, (u32, u32)>, String> {
    let mut rows: HashMap<u32, (u32, u32)> = HashMap::new();
    game_engine_core::csv_util::read_db2_rows(path, |row| {
        rows.insert(
            row.parse("ID")?,
            (row.parse("SkyboxFileDataID")?, row.parse("Flags")?),
        );
        Ok(())
    })?;
    Ok(rows)
}

pub(super) fn read_light_skyboxes(
    path: &Path,
    params_skybox: &HashMap<u32, u32>,
) -> Result<HashMap<u32, (u32, u32)>, String> {
    let rows = read_light_skybox_rows(path)?;
    params_skybox
        .iter()
        .map(|(&params, skybox)| {
            rows.get(skybox)
                .map(|&row| (params, row))
                .ok_or_else(|| format!("LightParams {params}: LightSkybox {skybox} has no row"))
        })
        .collect()
}

/// WebWowViewerCpp's default far clip (`config.h:119`), as `retail_fog` uses.
const FOG_FAR_CLIP: f32 = 1000.0;

type LightParamsRows = (
    HashMap<u32, LiquidAlphas>,
    HashMap<u32, u32>,
    HashMap<u32, u32>,
);

/// LightParams liquid alphas, flags and LightSkyboxID by ID.
fn parse_light_params(path: &Path) -> Result<LightParamsRows, String> {
    let text = read_text(path)?;
    let mut lines = text.lines();
    let header: Vec<_> = lines.next().unwrap_or("").split(',').collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|column| *column == name)
            .ok_or_else(|| format!("{} has no {name} column", path.display()))
    };
    let columns = [
        column("ID")?,
        column("WaterShallowAlpha")?,
        column("WaterDeepAlpha")?,
        column("OceanShallowAlpha")?,
        column("OceanDeepAlpha")?,
        column("Flags")?,
        column("LightSkyboxID")?,
    ];
    let mut alphas = HashMap::new();
    let mut flags = HashMap::new();
    let mut skyboxes = HashMap::new();
    lines
        .filter(|line| !line.is_empty())
        .map(|line| {
            let values: Vec<_> = line.split(',').collect();
            let number = |index: usize| {
                values
                    .get(index)
                    .and_then(|value| value.parse::<f32>().ok())
                    .ok_or_else(|| format!("{}: invalid row {line:?}", path.display()))
            };
            let id = number(columns[0])? as u32;
            let liquid = LiquidAlphas {
                river: [number(columns[1])?, number(columns[2])?],
                ocean: [number(columns[3])?, number(columns[4])?],
            };
            alphas.insert(id, liquid);
            flags.insert(id, number(columns[5])? as u32);
            let skybox = number(columns[6])? as u32;
            if skybox != 0 {
                skyboxes.insert(id, skybox);
            }
            Ok(())
        })
        .collect::<Result<(), String>>()?;
    Ok((alphas, flags, skyboxes))
}

/// MapSceneRenderer.cpp:312 underwater fog without data: start 0, end 1e8, density 0.
const INERT_UNDERWATER_FOG: RetailFog = RetailFog {
    start: 0.0,
    end: 100_000_000.0,
    density: 0.0,
};

fn with_alpha(linear: [f32; 3], alpha: f32) -> [f32; 4] {
    let [r, g, b] = linear_to_authored_rgb(linear);
    [r, g, b, alpha]
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn read_text(path: &Path) -> Result<String, String> {
    game_engine_core::csv_util::read_csv_text(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))
}

fn retail_colors(sky: &SkyColorSet<[f32; 3]>) -> RetailLightColors {
    RetailLightColors {
        ambient: linear_to_authored_rgb(sky.ambient_color),
        horizon_ambient: linear_to_authored_rgb(sky.horizon_ambient_color),
        ground_ambient: linear_to_authored_rgb(sky.ground_ambient_color),
        direct: linear_to_authored_rgb(sky.direct_color),
        fog_color: linear_to_authored_rgb(sky.fog_color),
        fog_start: sky.fog_start,
        fog_end: sky.fog_end,
    }
}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|index| lerp(a[index], b[index], t))
}

#[cfg(test)]
mod db2_header_tests {
    use super::*;

    #[test]
    fn real_dornogal_skybox_loads_primary_skin_from_its_owner_receipt() {
        use game_engine_core::model_asset_index::ModelAssetIndex;

        let data = std::env::var_os("SKY_OWNER_TEST_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
        let index = ModelAssetIndex::load(&data).unwrap();
        let model = index.receipt(AssetProduct::Retail, 5412968, "m2").unwrap();
        let skin = index
            .receipt(AssetProduct::Retail, 5412970, "skin")
            .unwrap();
        let path = cache_sky_model(&data, AssetProduct::Retail, 5412968).unwrap();
        assert_eq!(path, data.join(&model.path));
        let model_bytes = std::fs::read(&path).unwrap();
        let references = game_engine_core::m2::parse_asset_references(&model_bytes).unwrap();
        assert_eq!(references.skin_fdids.first(), Some(&5412970));
        let skin_path = crate::assets::read_primary_skin_path(path.to_str().unwrap()).unwrap();
        assert_eq!(PathBuf::from(skin_path), data.join(&skin.path));
        assert!(!data.join("models/5412970.skin").exists());
    }

    #[test]
    fn db2_header_skyboxes_read_installed_export_with_name_column() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db2/active/LightSkybox.csv");
        let rows =
            read_light_skyboxes(&path, &std::collections::HashMap::from([(1, 1), (2, 2)])).unwrap();
        assert_eq!(rows[&1], (130636, 0));
        assert_eq!(rows[&2], (130609, 0));
    }
}
