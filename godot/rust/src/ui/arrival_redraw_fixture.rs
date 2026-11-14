//! Texture arrival contract: a frame whose file is still loading at its first projection
//! draws the art once the file arrives, in a host that nothing else drives.
use super::super::RegistryUi;
use godot::prelude::*;
use ui_toolkit::{rsx, screen::SharedContext, widget_def::Element};

struct ArrivalState;

/// `StaticPopup1Border`'s art. No other host in the fixture process requests this file.
fn arrival_screen(_shared: &SharedContext) -> Element {
    rsx! {
        r#frame { name: "ArrivalPanel", left: 100.0, top: 100.0, width: 300.0, height: 200.0,
            pos_type: "absolute", background_color: "0.1,0.1,0.1,1",
            texture { name: "ArrivalTexture", texture_fdid: 6795680, left: 0.0, top: 0.0,
                width: 300.0, height: 200.0, pos_type: "absolute" }
        }
    }
}

#[godot_api(secondary)]
impl RegistryUi {
    /// Show the arrival screen. Fails unless its art is still loading at the first
    /// projection, so the test's wait covers an arrival after that projection.
    #[func]
    fn show_arrival_redraw_fixture(&mut self) -> GString {
        let shown = super::super::party_preview::load_data_root().and_then(|()| {
            self.show_standalone_screen(ArrivalState, arrival_screen)?;
            self.arrival_still_loading()
        });
        shown.err().unwrap_or_default().as_str().into()
    }
}

impl RegistryUi {
    fn arrival_still_loading(&self) -> Result<(), String> {
        let model = self.model.as_ref().ok_or("arrival screen not shown")?;
        let projection = self
            .projection
            .as_ref()
            .ok_or("arrival projection missing")?;
        let id = model
            .registry
            .get_by_name("ArrivalTexture")
            .ok_or("ArrivalTexture missing")?;
        if projection.waiting.contains(&id) {
            Ok(())
        } else {
            Err("ArrivalTexture had its art at the first projection".into())
        }
    }
}
