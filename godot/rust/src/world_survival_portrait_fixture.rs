//! Direct Transient replica injection across the world-template/portrait boundary.
//! The server regression records display 32816, no CharacterVisual/Player, and unchanged
//! appearance flags across recruitment. No account, terrain or mission flow is involved.
use super::{WorldUnits, unit_appearance};
use crate::ui::RegistryUi;
use crate::unit_portraits::Portrait;
use game_engine_network::replica::Replica;
use game_engine_ui_model::quest_frame_component::{
    GossipOptionView, PORTRAIT, QuestFramePage, QuestFrameState, quest_frame_screen,
};
use godot::{classes::ProjectSettings, prelude::*};
use shared::components::{ModelDisplay, Npc, Position, UnitFlags, UnitFlags2};

const TRANSIENT: u64 = 42;
const DISPLAY: u32 = 32816;

#[derive(GodotClass)]
#[class(base=Node3D)]
struct SurvivalNpcPortraitFixture {
    base: Base<Node3D>,
    world: WorldUnits,
    replica: Replica,
    portrait: Portrait,
    ui: Option<Gd<RegistryUi>>,
}

#[godot_api]
impl INode3D for SurvivalNpcPortraitFixture {
    fn init(base: Base<Node3D>) -> Self {
        let data = ProjectSettings::singleton().globalize_path("res://../data");
        Self {
            base,
            world: WorldUnits::new(data.to_string().into()),
            replica: transient_replica(),
            portrait: Portrait::new(PORTRAIT),
            ui: None,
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
        self.world.attach_loaded_visuals(&self.replica);
        fixture_error(self.sync_portrait())
    }

    /// Build the same unit in the world after its uncached portrait has been measured.
    #[func]
    fn spawn_world_unit(&mut self) {
        let mut parent = self.base().clone();
        let unit = self.replica.unit(TRANSIENT).expect("injected Transient");
        self.world.upsert(&mut parent, unit);
    }

    #[func]
    fn world_model_ready(&self) -> bool {
        self.world
            .units
            .get(&TRANSIENT)
            .is_some_and(|unit| unit.visual.is_some())
    }

    /// Recruitment changes its location/options, not its creature-model identity.
    #[func]
    fn reopen_recruited(&mut self) -> GString {
        self.portrait.clear(&mut self.world);
        self.replica.insert(
            TRANSIENT,
            Position {
                x: -9952.0,
                y: 33.574837,
                z: -70.005844,
            },
        );
        let result = self
            .ui
            .as_mut()
            .expect("mounted dialog")
            .bind_mut()
            .set_state(dialog_state(true));
        fixture_error(result.and_then(|()| self.sync_portrait()))
    }

    #[func]
    fn portrait_state(&self) -> VarDictionary {
        let mut state = self.portrait.snapshot();
        let unit = self.replica.unit(TRANSIENT).expect("injected Transient");
        state.set(
            "character_visual",
            unit.has::<shared::components::CharacterVisual>(),
        );
        state.set("player", unit.has::<shared::components::Player>());
        state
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
        let unit = self.replica.unit(TRANSIENT).expect("injected Transient");
        let appearance = unit_appearance(unit, None);
        let host = self
            .ui
            .as_ref()
            .and_then(|ui| ui.bind().frame_control(PORTRAIT.frame));
        self.portrait.sync(&mut self.world, host, appearance)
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

fn transient_replica() -> Replica {
    let mut replica = Replica::default();
    replica.insert(
        TRANSIENT,
        Npc {
            template_id: 42383,
            name: "Transient".into(),
        },
    );
    replica.insert(
        TRANSIENT,
        ModelDisplay {
            display_id: DISPLAY,
        },
    );
    replica.insert(TRANSIENT, UnitFlags(33024));
    replica.insert(TRANSIENT, UnitFlags2(2048));
    replica.insert(
        TRANSIENT,
        Position {
            x: -10504.7,
            y: 60.6,
            z: -1042.87,
        },
    );
    replica
}

fn fixture_error(result: Result<(), String>) -> GString {
    result.err().unwrap_or_default().as_str().into()
}
