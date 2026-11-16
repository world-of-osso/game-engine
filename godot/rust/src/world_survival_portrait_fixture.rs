//! Inject Transient's observed post-recruit creature appearance at the model boundary.
//! The server regression records display 32816 with no CharacterVisual/Player, and the
//! world unit test checks that this state selects UnitAppearance::Creature.
use super::WorldUnits;
use crate::ui::RegistryUi;
use crate::unit_portraits::Portrait;
use crate::world_models::UnitAppearance;
use game_engine_network::replica::Replica;
use game_engine_ui_model::quest_frame_component::{
    GossipOptionView, PORTRAIT, QuestFramePage, QuestFrameState, quest_frame_screen,
};
use godot::{classes::ProjectSettings, prelude::*};
use shared::components::{EquipmentAppearance, SheathState};

const DISPLAY: u32 = 32816;

#[derive(GodotClass)]
#[class(base=Node3D)]
struct SurvivalNpcPortraitFixture {
    base: Base<Node3D>,
    world: WorldUnits,
    portrait: Portrait,
    ui: Option<Gd<RegistryUi>>,
    world_visual: Option<Gd<Node3D>>,
}

#[godot_api]
impl INode3D for SurvivalNpcPortraitFixture {
    fn init(base: Base<Node3D>) -> Self {
        let data = ProjectSettings::singleton().globalize_path("res://../data");
        Self {
            base,
            world: WorldUnits::new(data.to_string().into()),
            portrait: Portrait::new(PORTRAIT),
            ui: None,
            world_visual: None,
        }
    }

    fn exit_tree(&mut self) {
        self.portrait.clear(&mut self.world);
        self.world.reset();
    }
}

#[godot_api]
impl SurvivalNpcPortraitFixture {
    #[func]
    fn initialize(&mut self) -> GString {
        fixture_error(self.mount_dialog())
    }

    #[func]
    fn tick(&mut self) -> GString {
        self.world.attach_loaded_visuals(&Replica::default());
        fixture_error(self.sync_portrait())
    }

    /// Create a real world template after measuring the portrait's uncached rendering.
    #[func]
    fn spawn_world_unit(&mut self) -> GString {
        let result = self.world.models.load_world_display(
            DISPLAY,
            &EquipmentAppearance::default(),
            SheathState::Unarmed,
        );
        match result {
            Ok(visual) => {
                self.base_mut().add_child(&visual);
                self.world_visual = Some(visual);
                GString::new()
            }
            Err(error) => error.as_str().into(),
        }
    }

    #[func]
    fn world_model_ready(&self) -> bool {
        self.world_visual.is_some()
    }

    /// Recruitment changes its location/options, not its creature-model identity.
    #[func]
    fn reopen_recruited(&mut self) -> GString {
        self.portrait.clear(&mut self.world);
        let result = self
            .ui
            .as_mut()
            .expect("mounted dialog")
            .bind_mut()
            .set_state(dialog_state(true));
        fixture_error(result.and_then(|()| self.sync_portrait()))
    }

    #[func]
    fn portrait_ready(&self) -> bool {
        self.portrait.model_ready()
    }

    #[func]
    fn portrait_state(&self) -> VarDictionary {
        self.portrait.snapshot()
    }
}

impl SurvivalNpcPortraitFixture {
    fn mount_dialog(&mut self) -> Result<(), String> {
        let data = ProjectSettings::singleton().globalize_path("res://../data");
        game_engine_ui_model::paths::set_data_root(data.to_string().into())?;
        ui_toolkit::atlas::set_thread_skin(ui_toolkit::atlas::ActiveSkin::Forever);
        let mut ui = RegistryUi::new_alloc();
        self.base_mut().add_child(&ui);
        ui.bind_mut().set_ui_scale(1.0)?;
        ui.bind_mut()
            .show_quest_window(dialog_state(false), quest_frame_screen)?;
        self.ui = Some(ui);
        self.sync_portrait()
    }

    fn sync_portrait(&mut self) -> Result<(), String> {
        let appearance = UnitAppearance::Creature {
            display_id: DISPLAY,
            items: EquipmentAppearance::default(),
        };
        let host = self
            .ui
            .as_ref()
            .and_then(|ui| ui.bind().frame_control(PORTRAIT.frame));
        self.portrait.sync(&mut self.world, host, Some(appearance))
    }
}

fn dialog_state(recruited: bool) -> QuestFrameState {
    let (option_id, text) = if recruited {
        (0x7F00_0002, "Here, take some food and water.")
    } else {
        (0x7F00_0001, "Come with me. My base has room for you.")
    };
    QuestFrameState {
        visible: true,
        npc_name: "Transient".into(),
        page: QuestFramePage::Greeting {
            text: "Name's not important. I keep moving, that's how I stay alive.".into(),
            options: vec![GossipOptionView {
                option_id,
                text: text.into(),
            }],
            quests: Vec::new(),
        },
    }
}

fn fixture_error(result: Result<(), String>) -> GString {
    result.err().unwrap_or_default().as_str().into()
}
