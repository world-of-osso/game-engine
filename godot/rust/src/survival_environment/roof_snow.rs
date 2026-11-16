//! No rain or snow under a base's roofs (game-server `docs/specs/survival-mode.md` section
//! 12 "Roofs and heights"): the server keeps survivors dry and footprints off the ground
//! under its covers, and the client draws no falling drops and no lying snow there. The
//! covers around the survivor (the shared `SurvivalCover` rules over the structures the
//! client knows) are drawn into a height map: each texel holds the underside of the
//! highest roof over it, Godot y. The snow and precipitation shaders
//! (`shaders/survival_snow.gdshaderinc` `survival_snow_open`) skip whatever lies below it;
//! a roof's own top stays snowed and wet. The map and its area are global shader
//! parameters written only when the covers change or the survivor walks away from the
//! area's middle.

use godot::classes::image::Format;
use godot::classes::{Image, ImageTexture, RenderingServer};
use godot::prelude::*;
use shared::protocol::SurvivalCover;

pub(crate) const MASK_PARAMETER: &str = "survival_snow_roofs";
pub(crate) const AREA_PARAMETER: &str = "survival_snow_roof_area";
/// Texels on a side and yards per texel: a 128 yd square around the survivor (chosen
/// here; a claim is 60 yd across).
const TEXELS: usize = 256;
const TEXEL_YD: f32 = 0.5;
/// The area moves with the survivor once it walks this far from the area's middle.
const RECENTER_YD: f32 = 32.0;
/// A texel under no roof: below any ground.
pub(crate) const OPEN: f32 = -1.0e6;

/// The roofs' undersides over a `texels` square of `texel_yd` yards from Godot corner
/// `(x, z)`, row by row along z: the highest underside over each texel's middle, or
/// [`OPEN`].
pub(crate) fn rasterize(
    covers: &[SurvivalCover],
    corner: [f32; 2],
    texels: usize,
    texel_yd: f32,
) -> Vec<f32> {
    let mut heights = vec![OPEN; texels * texels];
    for cover in covers {
        let underside = cover.underside();
        for row in 0..texels {
            let z = corner[1] + (row as f32 + 0.5) * texel_yd;
            for column in 0..texels {
                let x = corner[0] + (column as f32 + 0.5) * texel_yd;
                // Godot (x, z) is WoW (x, -z).
                if cover.contains(x, -z) {
                    let height = &mut heights[row * texels + column];
                    *height = height.max(underside);
                }
            }
        }
    }
    heights
}

/// What was last written to the shaders.
#[derive(Default)]
pub(crate) struct RoofSnow {
    written: Option<(Vec<SurvivalCover>, [f32; 2])>,
    texture: Option<Gd<ImageTexture>>,
}

impl RoofSnow {
    /// The area's corner when the map must be redrawn for `covers` around the survivor at
    /// Godot `(x, z)`: the covers changed, or it walked away from the area's middle.
    pub(crate) fn corner_to_draw(
        &self,
        covers: &[SurvivalCover],
        survivor: [f32; 2],
    ) -> Option<[f32; 2]> {
        let half = TEXELS as f32 * TEXEL_YD / 2.0;
        let corner = [survivor[0] - half, survivor[1] - half];
        match &self.written {
            None if covers.is_empty() => None,
            None => Some(corner),
            Some((drawn, drawn_corner)) => {
                let middle = [drawn_corner[0] + half, drawn_corner[1] + half];
                let away = (survivor[0] - middle[0])
                    .abs()
                    .max((survivor[1] - middle[1]).abs());
                (drawn.as_slice() != covers || away > RECENTER_YD).then_some(
                    if away > RECENTER_YD {
                        corner
                    } else {
                        *drawn_corner
                    },
                )
            }
        }
    }

    /// Draw `covers` over the area from `corner` and hand it to the snow shaders.
    pub(crate) fn draw(&mut self, covers: &[SurvivalCover], corner: [f32; 2]) {
        let heights = rasterize(covers, corner, TEXELS, TEXEL_YD);
        let bytes: Vec<u8> = heights
            .iter()
            .flat_map(|height| height.to_le_bytes())
            .collect();
        let image = Image::create_from_data(
            TEXELS as i32,
            TEXELS as i32,
            false,
            Format::RF,
            &PackedByteArray::from(bytes.as_slice()),
        )
        .expect("Godot could not make the roof snow map");
        let texture = match &mut self.texture {
            Some(texture) => {
                texture.update(&image);
                texture.clone()
            }
            None => {
                let texture =
                    ImageTexture::create_from_image(&image).expect("roof snow map texture");
                self.texture = Some(texture.clone());
                texture
            }
        };
        let mut server = RenderingServer::singleton();
        crate::rebuild_guard::set_global_shader_parameter(
            &mut server,
            MASK_PARAMETER,
            &texture.to_variant(),
        );
        let size = TEXELS as f32 * TEXEL_YD;
        crate::rebuild_guard::set_global_shader_parameter(
            &mut server,
            AREA_PARAMETER,
            &Vector4::new(corner[0], corner[1], size, 0.0).to_variant(),
        );
        self.written = Some((covers.to_vec(), corner));
    }

    /// No survival world: the snow shaders forget the roofs.
    pub(crate) fn reset(&mut self) {
        if self.written.take().is_some() {
            let mut server = RenderingServer::singleton();
            crate::rebuild_guard::set_global_shader_parameter(
                &mut server,
                AREA_PARAMETER,
                &Vector4::ZERO.to_variant(),
            );
        }
    }
}

impl crate::GameClient {
    /// Keep the base's roofs' map current for the snow and precipitation shaders.
    pub(crate) fn update_roof_snow(&mut self) {
        let Some(survivor) = self.world.local_player_server_position() else {
            return;
        };
        let covers: Vec<SurvivalCover> = self
            .account
            .survival_bases
            .covers()
            .into_iter()
            .map(|(_, cover)| cover)
            .collect();
        if let Some(corner) = self
            .survival
            .roof_snow
            .corner_to_draw(&covers, [survivor.x, survivor.z])
        {
            self.survival.roof_snow.draw(&covers, corner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::protocol::{SurvivalCoverBox, SurvivalPose};

    /// The Plank Roof's wooden-awning cover (game-server `structure_shapes.tsv` at scale
    /// 0.8) over the texel center at WoW (10.5, -4.5), its underside 47.09 yd up.
    fn roof() -> SurvivalCover {
        SurvivalCover {
            pose: SurvivalPose {
                x: 10.5,
                y: -4.5,
                z: 43.57,
                facing: std::f32::consts::FRAC_PI_2,
            },
            area: SurvivalCoverBox {
                min: [-0.4431, -2.9772],
                max: [3.4996, 2.4748],
                height: 3.52,
            },
        }
    }

    #[test]
    fn the_roof_map_holds_each_roofs_underside_over_its_ground_and_open_elsewhere() {
        // 16 texels of 1 yd from Godot (2, -4): WoW x 2..18, y 4..-12.
        let heights = rasterize(&[roof()], [2.0, -4.0], 16, 1.0);
        let at = |x: f32, wow_y: f32| {
            let (column, row) = ((x - 2.0) as usize, (-wow_y + 4.0) as usize);
            heights[row * 16 + column]
        };
        // Its underside: 43.57 + 3.52.
        assert!((at(10.0, -4.0) - 47.09).abs() < 1e-3, "under its middle");
        assert!((at(8.0, -4.0) - 47.09).abs() < 1e-3);
        assert_eq!(at(17.0, -4.0), OPEN, "past its far edge");
        assert_eq!(at(10.0, -10.0), OPEN, "beside it");
        // A higher cover over the same ground wins: a watchtower's canopy over its deck.
        let canopy = SurvivalCover {
            area: SurvivalCoverBox {
                height: 7.0,
                ..roof().area
            },
            ..roof()
        };
        let both = rasterize(&[roof(), canopy], [2.0, -4.0], 16, 1.0);
        assert!((both[8 * 16 + 8] - 50.57).abs() < 1e-3);
    }

    #[test]
    fn the_roof_map_is_redrawn_only_when_the_roofs_change_or_the_survivor_walks_off() {
        let mut snow = RoofSnow::default();
        assert_eq!(
            snow.corner_to_draw(&[], [0.0, 0.0]),
            None,
            "no roofs, nothing drawn"
        );
        assert_eq!(
            snow.corner_to_draw(&[roof()], [10.0, 4.0]),
            Some([-54.0, -60.0]),
            "the 128 yd square around the survivor"
        );
        snow.written = Some((vec![roof()], [-54.0, -60.0]));
        assert_eq!(snow.corner_to_draw(&[roof()], [30.0, 20.0]), None);
        assert_eq!(
            snow.corner_to_draw(&[], [30.0, 20.0]),
            Some([-54.0, -60.0]),
            "a roof gone: the same area again"
        );
        assert_eq!(
            snow.corner_to_draw(&[roof()], [50.0, 4.0]),
            Some([-14.0, -60.0]),
            "40 yd from the middle: the area follows"
        );
    }
}
