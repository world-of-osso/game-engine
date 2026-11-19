use game_engine_ui_professions::recipe_alert::{
    RecipeAlertView, RecipeAlerts, RecipeTarget, RecipeToast, frame_name, recipe_alert_screen,
};
use shared::protocol::RecipeLearned;
use ui_toolkit::{
    atlas::{ActiveSkin, set_thread_skin},
    frame::{Dimension, Frame, WidgetData},
    layout_values::Val,
    registry::FrameRegistry,
    screen::{Screen, SharedContext},
    widgets::texture::TextureSource,
};

fn stew(id: u32) -> RecipeToast {
    RecipeLearned::Survival {
        recipe_id: id,
        name: "Westfall Stew".into(),
        output_item: 733,
    }
    .into()
}

fn render(view: RecipeAlertView) -> FrameRegistry {
    game_engine_ui_model::paths::set_data_root(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
    set_thread_skin(ActiveSkin::Forever);
    let mut context = SharedContext::new();
    context.insert(view);
    let mut registry = FrameRegistry::new(1920.0, 1080.0);
    Screen::new(recipe_alert_screen).sync(&context, &mut registry);
    registry
}

fn frame<'a>(registry: &'a FrameRegistry, name: &str) -> &'a Frame {
    registry
        .get(registry.get_by_name(name).expect(name))
        .unwrap()
}

fn label<'a>(registry: &'a FrameRegistry, name: &str) -> &'a str {
    let Some(WidgetData::FontString(label)) = &frame(registry, name).widget_data else {
        panic!("{name} must be a FontString");
    };
    assert_eq!(label.font_size, 12.0);
    &label.text
}

#[test]
fn recipe_learned_uses_retail_strings_and_forever_alert_geometry() {
    let stew = stew(23);
    let leather: RecipeToast = RecipeLearned::Profession {
        spell_id: 2153,
        name: "Handstitched Leather Pants".into(),
        skill_icon_fdid: 4_620_678,
        rank: None,
    }
    .into();
    assert_eq!(
        stew.chat_line(),
        "You have learned how to create a new item: Westfall Stew."
    );
    assert_eq!(
        leather.chat_line(),
        "You have learned how to create a new item: Handstitched Leather Pants."
    );
    assert_eq!(leather.target, RecipeTarget::Profession(2153));
    assert_eq!(stew.target, RecipeTarget::Survival(23));
    let registry = render(RecipeAlertView(vec![stew, leather]));
    let first = frame_name(0);
    let second = frame_name(1);
    let root = frame(&registry, &first);
    assert_eq!(
        (root.width, root.height),
        (Dimension::Fixed(312.0), Dimension::Fixed(89.0))
    );
    assert_eq!(root.position.bottom, Val::Px(128.0));
    assert_eq!(frame(&registry, &second).position.bottom, Val::Px(217.0));
    assert_eq!(
        label(&registry, &format!("{first}Title")),
        "New Recipe Learned!"
    );
    assert_eq!(label(&registry, &format!("{first}Name")), "Westfall Stew");
    assert_eq!(
        label(&registry, &format!("{second}Name")),
        "Handstitched Leather Pants"
    );
    let icon = frame(&registry, &format!("{second}Icon"));
    assert_eq!(
        (icon.width, icon.height),
        (Dimension::Fixed(64.0), Dimension::Fixed(64.0))
    );
    assert_eq!(icon.position.left, Val::Px(18.0));
    let background = frame(&registry, &format!("{first}Background"));
    let Some(WidgetData::Texture(texture)) = &background.widget_data else {
        panic!("recipe atlas")
    };
    assert_eq!(texture.source, TextureSource::FileDataId(1_337_565));
}

#[test]
fn recipe_learned_upgrade_uses_rank_stars_and_upgrade_title() {
    let upgraded: RecipeToast = RecipeLearned::Profession {
        spell_id: 182981,
        name: "Demonsteel Breastplate".into(),
        skill_icon_fdid: 4_620_670,
        rank: Some(2),
    }
    .into();
    let registry = render(RecipeAlertView(vec![upgraded]));
    let first = frame_name(0);
    assert_eq!(
        label(&registry, &format!("{first}Title")),
        "Recipe Upgraded!"
    );
    let stars = frame(&registry, &format!("{first}Rank"));
    assert_eq!(
        (stars.width, stars.height),
        (Dimension::Fixed(24.0), Dimension::Fixed(12.0))
    );
}

#[test]
fn recipe_learned_alerts_queue_fifo_pause_on_hover_and_expire() {
    let mut alerts = RecipeAlerts::default();
    for index in 1..=9 {
        alerts.enqueue(stew(index));
    }
    assert_eq!(alerts.advance(0.0, None), 2);
    assert_eq!(alerts.playing()[0].animation().alpha, 0.0);
    assert_eq!(alerts.advance(0.25, None), 0);
    assert_eq!(alerts.playing()[0].animation().alpha, 1.0);
    assert_eq!(alerts.advance(5.5, Some(0)), 1);
    assert_eq!(alerts.playing()[0].toast.target, RecipeTarget::Survival(1));
    assert_eq!(alerts.playing()[1].toast.target, RecipeTarget::Survival(3));
    alerts.dismiss(1);
    assert_eq!(alerts.advance(0.1, None), 1);
    assert_eq!(alerts.advance(1.75, None), 0);
    assert_eq!(alerts.playing()[0].animation().alpha, 0.5);
    assert_eq!(alerts.advance(5.5, None), 2);
    assert_eq!(alerts.playing()[0].toast.target, RecipeTarget::Survival(5));
    assert_eq!(alerts.advance(5.5, None), 2);
    assert_eq!(alerts.playing()[1].toast.target, RecipeTarget::Survival(8));
    assert_eq!(alerts.advance(5.5, None), 0);
    assert!(alerts.playing().is_empty());
}
