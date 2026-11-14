use ui_toolkit::{frame::Frame, strata::FrameStrata};

/// CanvasLayer strata bands keep popup hosts above every ordinary host layer.
/// Existing host layers range from -100 through 100; each upper-strata band is 256 apart.
const STRATA_BAND: i64 = 256;

pub(super) fn canvas_layer<'a>(
    base_layer: i32,
    frames: impl Iterator<Item = &'a Frame>,
) -> Result<i32, String> {
    let highest_strata = frames
        .filter(|frame| frame.visible)
        .map(|frame| frame.strata)
        .max();
    let offset = match highest_strata {
        Some(FrameStrata::Fullscreen) => STRATA_BAND,
        Some(FrameStrata::FullscreenDialog) => STRATA_BAND * 2,
        Some(FrameStrata::Tooltip) => STRATA_BAND * 3,
        _ => 0,
    };
    i32::try_from(i64::from(base_layer) + offset).map_err(|_| {
        format!("RegistryUi canvas layer overflows i32: base {base_layer}, offset {offset}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(strata: FrameStrata, visible: bool) -> Frame {
        Frame {
            strata,
            visible,
            ..Frame::default()
        }
    }

    #[test]
    fn fullscreen_dialog_menu_draws_above_action_bar_and_compact_party_frames() {
        let action_bar = frame(FrameStrata::Medium, true);
        let compact_party_frames = frame(FrameStrata::Medium, true);
        let unit_menu = frame(FrameStrata::FullscreenDialog, true);

        let action_bar_layer = canvas_layer(2, [&action_bar].into_iter()).unwrap();
        let party_layer = canvas_layer(1, [&compact_party_frames].into_iter()).unwrap();
        let menu_layer = canvas_layer(1, [&unit_menu].into_iter()).unwrap();

        assert!(menu_layer > action_bar_layer);
        assert!(menu_layer > party_layer);
    }

    #[test]
    fn hidden_menu_does_not_promote_its_host_and_tooltip_strata_stays_above() {
        let panel = frame(FrameStrata::Dialog, true);
        let hidden_menu = frame(FrameStrata::FullscreenDialog, false);
        let menu = frame(FrameStrata::FullscreenDialog, true);
        let tooltip = frame(FrameStrata::Tooltip, true);

        let panel_layer = canvas_layer(5, [&panel, &hidden_menu].into_iter()).unwrap();
        assert_eq!(panel_layer, 5);
        assert!(
            canvas_layer(1, [&tooltip].into_iter()).unwrap()
                > canvas_layer(1, [&menu].into_iter()).unwrap()
        );
    }

    #[test]
    fn adjacent_popup_strata_bands_dominate_every_current_host_layer() {
        let lowest_fullscreen_dialog = canvas_layer(
            -100,
            [&frame(FrameStrata::FullscreenDialog, true)].into_iter(),
        )
        .unwrap();
        let highest_fullscreen =
            canvas_layer(100, [&frame(FrameStrata::Fullscreen, true)].into_iter()).unwrap();
        let lowest_tooltip =
            canvas_layer(-100, [&frame(FrameStrata::Tooltip, true)].into_iter()).unwrap();
        let highest_fullscreen_dialog = canvas_layer(
            100,
            [&frame(FrameStrata::FullscreenDialog, true)].into_iter(),
        )
        .unwrap();

        assert!(lowest_fullscreen_dialog > highest_fullscreen);
        assert!(lowest_tooltip > highest_fullscreen_dialog);
    }
}
