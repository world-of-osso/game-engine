//! Schematic output/reagent slots and bottom-right creation controls.
use super::{HEIGHT, ProfessionView, QUANTITY, art, text};
use game_engine_ui_model::bank_art::{HIGHLIGHT_FONT_COLOR, cropped, edit_box, label, texture};
use game_engine_ui_model::icon_mask::{IconMask, masked};
use game_engine_ui_model::merchant_data::quality_color;
use game_engine_ui_model::quest_art::{DynName, panel_button, panel_button_fit_to_text_width};
use ui_toolkit::{rsx, widget_def::Element};

// Retail ReagentSlot.lua:99-110, GlobalColor DISABLED_REAGENT_COLOR #a0a0a0.
const DISABLED_REAGENT_COLOR: &str = "0.627451,0.627451,0.627451,1";

pub(super) fn schematic(view: &ProfessionView) -> Element {
    let mut out = art::background(&view.profession_name);
    let Some(recipe) = view.book.selected_recipe() else {
        out.extend(text(
            "ProfessionsSelection",
            "Select a recipe",
            (309.0, 105.0, 440.0, 24.0),
        ));
        out.extend(craft_controls(view));
        return out;
    };
    if let Some((item_id, count)) = recipe.output
        && let Some(item) = view.items.get(&item_id)
    {
        out.extend(output_slot(item, count));
        out.extend(label(
            "ProfessionsOutputName".into(),
            &item.name,
            (377.0, 102.0, 510.0, 24.0),
            (16.0, quality_color(item.quality), "LEFT"),
        ));
    }
    out.extend(recipe_source_button(view));
    out.extend(recipe_cooldown(view));
    out.extend(required_tools(view));
    out.extend(text(
        "ProfessionsReagentsHeading",
        "Reagents:",
        (309.0, 224.0, 180.0, 20.0),
    ));
    for (index, &(item, owned, needed)) in view.reagents.iter().enumerate() {
        out.extend(reagent_cell(
            view,
            ReagentCell {
                index,
                item_id: item,
                owned,
                needed,
                action: "",
                quality_atlas: view
                    .crafting_quality
                    .get(&item)
                    .map(|quality| quality.inventory_atlas.as_str()),
            },
        ));
    }
    out.extend(quality_reagent_cells(view));
    if recipe.output.is_none() {
        out.extend(text(
            "ProfessionsOutputName",
            &recipe.name,
            (309.0, 102.0, 510.0, 24.0),
        ));
    }
    out.extend(craft_controls(view));
    out
}

/// RecipeSchematicForm.lua627–649: unlearned source header owns an ANCHOR_RIGHT tooltip.
pub fn recipe_source_tooltip(
    book: &game_engine_ui_model::professions::ProfessionBook,
    skills: &std::collections::BTreeMap<u32, String>,
) -> Option<game_engine_ui_model::game_tooltip::GameTooltip> {
    let recipe = book.selected_recipe()?;
    if book.selected_is_learned() {
        return None;
    }
    let lines: Vec<_> = book
        .snapshot
        .recipe_sources
        .iter()
        .filter(|source| source.spell_id == recipe.spell_id)
        .flat_map(|source| trainer_source_lines(source, skills))
        .collect();
    if lines.is_empty() {
        return None;
    }
    Some(game_engine_ui_model::game_tooltip::GameTooltip::new(
        game_engine_ui_model::tooltip_presentation::TooltipPresentation {
            title: "Unlearned Recipe".into(),
            title_color: [1.0; 4],
            lines,
            ..Default::default()
        },
        None,
    ))
}

fn trainer_source_lines(
    source: &shared::protocol::ProfessionTrainerSource,
    skills: &std::collections::BTreeMap<u32, String>,
) -> Vec<game_engine_ui_model::tooltip_presentation::TooltipLineState> {
    let skill = skills
        .get(&source.req_skill_line)
        .cloned()
        .unwrap_or_else(|| format!("SkillLine {}", source.req_skill_line));
    let mut lines = vec![
        format!("Trainer {}: {} Copper", source.trainer_id, source.cost),
        format!("Requires {skill} ({})", source.req_skill_rank),
    ];
    if source.req_level > 0 {
        lines.push(format!("Requires Level {}", source.req_level));
    }
    lines.extend(
        source
            .req_abilities
            .iter()
            .map(|spell| format!("Requires Spell {spell}")),
    );
    lines
        .into_iter()
        .map(|text| {
            game_engine_ui_model::tooltip_presentation::TooltipLineState::colored(text, [1.0; 4])
        })
        .collect()
}

fn recipe_source_button(view: &ProfessionView) -> Element {
    if recipe_source_tooltip(&view.book, &view.skill_names).is_none() {
        return vec![];
    }
    // OutputIcon BOTTOMLEFT(-1,-12), then RecipeSourceButton XML150x16.
    let mut children = texture(
        "ProfessionsRecipeSourceIcon".into(),
        616343,
        (-6.0, -7.0, 30.0, 30.0),
        "1,1,1,1",
    );
    children.extend(label(
        "ProfessionsRecipeSourceLabel".into(),
        "Unlearned Recipe",
        (23.0, 0.0, 127.0, 16.0),
        (
            12.0,
            game_engine_ui_model::quest_art::NORMAL_FONT_COLOR,
            "LEFT",
        ),
    ));
    rsx! { button { name: "ProfessionsRecipeSourceButton", width: 150.0, height: 16.0,
    tooltip_provider: "profession_recipe_source",
    left: 308.0, top: 171.0, pos_type: "absolute", button_default_skin: false, {children} } }
}

/// RecipeSchematicForm.xml226 `Cooldown` (GameFontRedSmall, 400 wide) is the first
/// organizer entry at OutputIcon BOTTOMLEFT(-1,-12); Lua564–581 sets its red text.
fn recipe_cooldown(view: &ProfessionView) -> Element {
    let Some(secs) = view.recipe_cooldown_secs else {
        return vec![];
    };
    // GlobalColor RED_FONT_COLOR (-57312 = 0xFFFF2020) overrides the font's own red.
    let red = game_engine_ui_model::tooltip_presentation::rgba_string(
        game_engine_ui_model::item_tooltip::RED_FONT_COLOR,
    );
    label(
        "ProfessionsRecipeCooldown".into(),
        &crate::professions_cooldown::remaining_text(secs),
        (308.0, 171.0, 400.0, 12.0),
        (10.0, &red, "LEFT"),
    )
}

/// RecipeSchematicForm.xml215 `RequiredTools` (GameFontHighlightSmall2, 392x60) at
/// OutputText BOTTOMLEFT y-3; Lua730-748 writes `PROFESSIONS_REQUIRED_TOOLS`.
fn required_tools(view: &ProfessionView) -> Element {
    if view.required_tools.is_empty() {
        return vec![];
    }
    let text = view.required_tools.as_str();
    rsx! {
        fontstring {
            name: "ProfessionsRequiredTools",
            width: 392.0,
            height: 60.0,
            text,
            font_object: "GameFontNormal",
            font_size: 11.0,
            font_color: HIGHLIGHT_FONT_COLOR,
            justify_h: "LEFT",
            justify_v: "TOP",
            word_wrap: true,
            pos_type: "absolute",
            left: 377.0,
            top: 129.0,
        }
    }
}

fn quality_reagent_cells(view: &ProfessionView) -> Element {
    let mut out = vec![];
    for (index, slot) in view
        .reagent_slots
        .iter()
        .filter(|slot| slot.reagent_type == 1)
        .enumerate()
    {
        let Some(choice) = slot.choices.first() else {
            continue;
        };
        let owned = slot
            .choices
            .iter()
            .map(|choice| {
                u64::from(
                    view.owned_reagents
                        .get(&choice.item_id)
                        .copied()
                        .unwrap_or(0),
                )
            })
            .sum::<u64>()
            .min(u64::from(u32::MAX)) as u32;
        let action = if crate::professions_reagent_selection::selectable(slot) {
            format!("profession:quality:open:{}", slot.slot_index)
        } else {
            String::new()
        };
        out.extend(reagent_cell(
            view,
            ReagentCell {
                index: view.reagents.len() + index,
                item_id: choice.item_id,
                owned,
                needed: slot.quantity,
                action: &action,
                quality_atlas: crate::professions_reagent_selection::reagent_quality_atlas(
                    slot,
                    &view.reagent_selection.allocations,
                    &view.owned_reagents,
                    &view.crafting_quality,
                ),
            },
        ));
    }
    out
}

/// `ProfessionsOutputButtonTemplate` inherits `CircularGiantItemButtonTemplate`
/// (Blizzard_ProfessionsTemplates.xml:285, ItemButtonTemplate.xml:23-41).
fn output_slot(item: &super::ItemDisplay, count: u32) -> Element {
    let mut children = masked(
        cropped(
            "ProfessionsOutputIcon".into(),
            item.icon_fdid,
            "0.078125,0.921875,0.078125,0.921875",
            (4.0, 4.0, 46.0, 46.0),
        ),
        IconMask::CircularGiantItem,
    );
    children.extend(art::tinted(
        "ProfessionsOutputBorder",
        "auctionhouse-itemicon-border-white",
        (-7.0, -7.0, 68.0, 68.0),
        quality_color(item.quality),
    ));
    if count > 1 {
        children.extend(label(
            "ProfessionsOutputCount".into(),
            &count.to_string(),
            (0.0, 38.0, 49.0, 14.0),
            (12.0, HIGHLIGHT_FONT_COLOR, "RIGHT"),
        ));
    }
    rsx! { button { name: "ProfessionsOutputSlot", width: 54.0, height: 54.0, left: 309.0, top: 105.0,
    pos_type: "absolute", button_default_skin: false, {children} } }
}

struct ReagentCell<'a> {
    index: usize,
    item_id: u32,
    owned: u32,
    needed: u32,
    action: &'a str,
    quality_atlas: Option<&'a str>,
}

fn reagent_cell(view: &ProfessionView, cell: ReagentCell<'_>) -> Element {
    let ReagentCell {
        index,
        item_id,
        owned,
        needed,
        action,
        quality_atlas,
    } = cell;
    let Some(item) = view.items.get(&item_id) else {
        return vec![];
    };
    let prefix = format!("ProfessionReagent{index}");
    let color = if owned >= needed {
        HIGHLIGHT_FONT_COLOR
    } else {
        DISABLED_REAGENT_COLOR
    };
    let mut children = reagent_slot(item, index);
    if let Some(atlas) = quality_atlas {
        children.extend(art::atlas_at_size(
            &format!("{prefix}QualityOverlay"),
            atlas,
            (-3.0, -2.0),
        ));
    }
    let mut out = rsx! { button { name: {DynName(format!("{prefix}Slot"))}, width: 39.0, height: 39.0,
    left: 0.0, top: 5.5, pos_type: "absolute", button_default_skin: false, onclick: action, {children} } };
    out.extend(label(
        prefix.clone(),
        &format!("{owned}/{needed} {}", item.name),
        (46.0, 7.0, 108.0, 36.0),
        (12.0, color, "LEFT"),
    ));
    // Vertical grid, four 180x50 cells per column, 5px spacing (SchematicForm.lua:1286-1290).
    rsx! { r#frame { name: {DynName(format!("{prefix}Cell"))}, width: 180.0, height: 50.0,
    left: {309.0 + (index / 4) as f32 * 185.0}, top: {249.0 + (index % 4) as f32 * 55.0},
    pos_type: "absolute", {out} } }
}

fn reagent_slot(item: &super::ItemDisplay, index: usize) -> Element {
    let prefix = format!("ProfessionReagent{index}");
    let mut out = art::atlas(
        &format!("{prefix}Background"),
        "Professions-Slot-bg",
        (-2.0, -2.0, 43.0, 43.0),
    );
    out.extend(texture(
        format!("ProfessionReagentIcon{index}"),
        item.icon_fdid,
        (3.0, 3.0, 33.0, 33.0),
        "1,1,1,1",
    ));
    out.extend(art::tinted(
        &format!("{prefix}Border"),
        "Professions-Slot-Frame",
        (2.0, 2.0, 35.0, 35.0),
        quality_color(item.quality),
    ));
    out.extend(art::atlas(
        &format!("{prefix}CropFrame"),
        "Professions-ChoiceReagent-Frame",
        (-3.0, -3.0, 45.0, 45.0),
    ));
    out
}

fn craft_controls(view: &ProfessionView) -> Element {
    let y = HEIGHT - 29.0;
    let mut out = text(
        "ProfessionsCraftStatus",
        &view.status,
        (309.0, 592.0, 600.0, 24.0),
    );
    // Retail ProfessionsCrafting.lua:698 calls SetTextToFit; .xml:219-224
    // anchors its RIGHT 30px left of the quantity input, so growth is leftward.
    // ProfessionsCrafting.lua574/715–722: a recipe cooldown disables Create, Create All
    // and the quantity input.
    let ready = view.book.selected_is_learned() && view.recipe_cooldown_secs.is_none();
    let create_all_text = format!("Create All [{}]", view.craftable);
    let create_all_width = panel_button_fit_to_text_width(&create_all_text);
    out.extend(panel_button(
        "ProfessionsCreateAll".into(),
        &create_all_text,
        "profession:all",
        view.can_all && ready,
        (762.0 - create_all_width, y, create_all_width, 22.0),
    ));
    out.extend(edit_box(QUANTITY, (792.0, y + 1.0, 31.0, 20.0)));
    out.extend(spinner_arrow(
        "ProfessionsQuantityDecrease",
        "profession:decrease",
        763.0,
        ready && view.book.quantity > 1,
        (130_869, 130_867),
    ));
    out.extend(spinner_arrow(
        "ProfessionsQuantityIncrease",
        "profession:increase",
        823.0,
        ready && view.book.quantity < view.craftable,
        (130_866, 130_864),
    ));
    out.extend(panel_button(
        "ProfessionsCreate".into(),
        "Create",
        "profession:create",
        view.can_create && ready,
        (853.0, y, 80.0, 22.0),
    ));
    out
}

fn spinner_arrow(name: &str, action: &str, left: f32, enabled: bool, icons: (u32, u32)) -> Element {
    spinner_arrow_at(name, action, (left, HEIGHT - 29.0), enabled, icons)
}

pub(super) fn spinner_arrow_at(
    name: &str,
    action: &str,
    (left, top): (f32, f32),
    enabled: bool,
    icons: (u32, u32),
) -> Element {
    let icon = if enabled { icons.0 } else { icons.1 };
    let disabled = !enabled;
    let action = if enabled { action } else { "" };
    let children = texture(
        format!("{name}Icon"),
        icon,
        (0.0, 0.0, 23.0, 22.0),
        "1,1,1,1",
    );
    rsx! { button { name: {DynName(name.into())}, width: 23.0, height: 22.0, left, top,
    pos_type: "absolute", onclick: action, disabled, button_default_skin: false, {children} } }
}
