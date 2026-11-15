//! ProfessionsRecipeListTemplate geometry and tree rows (Retail XML:40-217).
use super::{LIST, ProfessionView, ROW_HEIGHT, SEARCH, art, text};
use game_engine_ui_model::bank_art::label;
use game_engine_ui_model::minimal_scroll_bar::{
    MinimalScrollBar, Unscrollable, pixel_geometry, scroll_list_attr,
};
use game_engine_ui_model::professions::Recipe;
use game_engine_ui_model::quest_art::{DynName, HIGHLIGHT_FONT_COLOR};
use shared::profession::{RecipeDifficulty, recipe_difficulty};
use ui_toolkit::{rsx, screen::SharedContext, widget_def::Element, widgets::font_string::GameFont};

const CATEGORY_HEIGHT: f32 = 25.0;
const LIST_HEIGHT: f32 = 546.0;
const ROW_WIDTH: f32 = 241.0;
const LIST_BACKGROUND: (f32, f32, f32, f32) = (5.0, 72.0, 274.0, 581.0);
// Retail GetLabelColor (RecipeList.lua:232-234), GlobalColor PROFESSION_RECIPE_COLOR #e2dcd6.
const PROFESSION_RECIPE_COLOR: &str = "0.8862745,0.8627451,0.8392157,1";

pub(super) fn recipe_list(ctx: &SharedContext, view: &ProfessionView) -> Element {
    let (content, height) = tree_rows(view);
    let geometry = pixel_geometry(LIST_HEIGHT, height, LIST_HEIGHT);
    let offset = geometry.clamp(ctx.scroll_first_row(LIST));
    let config = scroll_list_attr(&geometry);
    let bar = MinimalScrollBar {
        list: LIST,
        left: 246.0,
        top: 0.0,
        height: LIST_HEIGHT,
        geometry,
        offset,
        unscrollable: Unscrollable::HideThumb,
    };
    let mut out = art::atlas(
        "ProfessionsRecipeListBackground",
        "Professions-background-summarylist",
        LIST_BACKGROUND,
    );
    out.extend(search_box(view));
    out.extend(
        rsx! { r#frame { name: {DynName(LIST.into())}, width: 254.0, height: LIST_HEIGHT,
            left: 13.0, top: 107.0, pos_type: "absolute", mouse_enabled: true, scroll_list: config,
            r#frame { name: "ProfessionsRecipeScrollChildFrame", width: ROW_WIDTH, height,
                left: 5.0, top: {5.0 - offset as f32}, pos_type: "absolute", {content} }
            {bar.element()}
        } },
    );
    out
}

fn tree_rows(view: &ProfessionView) -> (Element, f32) {
    let mut content = Vec::new();
    let mut y = 0.0;
    // A book without recrafting (Recipes tab only) lists no Recrafting entry.
    if !view.book.recipes.is_empty() && !view.recipes_only {
        let children = text(
            "ProfessionsRecraftRecipeText",
            "Recrafting",
            (10.0, 0.0, ROW_WIDTH - 10.0, ROW_HEIGHT),
        );
        content.extend(rsx! { button { name: "ProfessionsRecraftRecipe", left: 0.0, top: 0.0,
            width: ROW_WIDTH, height: ROW_HEIGHT, pos_type: "absolute", onclick: "profession:recraft",
            button_default_skin: false, {children}
        } });
        y += ROW_HEIGHT + 1.0;
    }
    let mut unlearned_divider = false;
    for (index, (category, recipes)) in view.book.groups().iter().enumerate() {
        let favorite = category == game_engine_ui_model::professions::FAVORITES_GROUP;
        let learned = view.book.snapshot.spells.contains(&recipes[0].spell_id);
        if !learned && !unlearned_divider {
            let height = if index == 0 { 30.0 } else { 70.0 };
            content.extend(unlearned_heading(y, height));
            y += height;
            unlearned_divider = true;
        }
        let key = if favorite {
            "favorites".into()
        } else {
            format!(
                "{}:{category}",
                if learned { "learned" } else { "unlearned" }
            )
        };
        let collapsed = view.collapsed.contains(&key);
        content.extend(category_row(index, category, &key, y, collapsed, learned));
        y += CATEGORY_HEIGHT + 1.0;
        if collapsed {
            continue;
        }
        for recipe in recipes {
            content.extend(recipe_row(view, recipe, y, favorite));
            y += ROW_HEIGHT + 1.0;
        }
    }
    if content.is_empty() {
        content.extend(text(
            "ProfessionsEmpty",
            "No matching recipes",
            (2.0, 0.0, ROW_WIDTH, 36.0),
        ));
    }
    (content, (y + 10.0).max(36.0))
}

// RecipeListDividerTemplate: bottom-left label10,10; divider250x2 at5,5.
fn unlearned_heading(y: f32, height: f32) -> Element {
    let mut out = label(
        "ProfessionsUnlearnedLabel".into(),
        "Unlearned",
        (10.0, y + height - 23.0, ROW_WIDTH - 10.0, 13.0),
        (
            12.0,
            game_engine_ui_model::quest_art::NORMAL_FONT_COLOR,
            "LEFT",
        ),
    );
    out.extend(art::tinted(
        "ProfessionsUnlearnedDivider",
        "Options_HorizontalDivider",
        (5.0, y + height - 7.0, 250.0, 2.0),
        game_engine_ui_model::quest_art::NORMAL_FONT_COLOR,
    ));
    out
}

fn search_box(view: &ProfessionView) -> Element {
    let filter_width = game_engine_ui_model::menu_primitives::filter_dropdown_width("Filter");
    let filter_left = LIST_BACKGROUND.0 + LIST_BACKGROUND.2 - 8.0 - filter_width;
    let search_width = filter_left - 4.0 - 18.0;
    let mut out =
        super::filters::dropdown(view, (filter_left, LIST_BACKGROUND.1 + 9.0, filter_width));
    for (suffix, atlas, rect) in [
        ("Left", "common-search-border-left", (13.0, 80.0, 8.0, 20.0)),
        (
            "Middle",
            "common-search-border-middle",
            (21.0, 80.0, search_width - 8.0, 20.0),
        ),
        (
            "Right",
            "common-search-border-right",
            (18.0 + search_width - 5.0, 80.0, 8.0, 20.0),
        ),
    ] {
        out.extend(art::atlas(&format!("{SEARCH}{suffix}"), atlas, rect));
    }
    out.extend(
        rsx! { editbox { name: {DynName(SEARCH.into())}, width: search_width, height: 20.0, left: 18.0, top: 80.0,
        pos_type: "absolute", font: GameFont::ArialNarrow, font_size: 14.0,
        font_color: HIGHLIGHT_FONT_COLOR, text_insets: "16,20,0,0" } },
    );
    let hide_clear = !view.search_focused && view.book.search.is_empty();
    // SearchBoxTemplate: 10px LEFT(+1,-1); empty unfocused searches use RGB0.6.
    let icon_color = if hide_clear {
        "0.6,0.6,0.6,1"
    } else {
        "1,1,1,1"
    };
    out.extend(art::tinted(
        "ProfessionsSearchBoxIcon",
        "common-search-magnifyingglass",
        (19.0, 86.0, 10.0, 10.0),
        icon_color,
    ));
    out.extend(rsx! { button {
        name: "ProfessionsSearchBoxClearButton", width: 17.0, height: 17.0,
        left: {18.0 + search_width - 3.0 - 17.0}, top: 81.5, pos_type: "absolute",
        hidden: hide_clear, button_default_skin: false, onclick: "profession:search-clear",
        texture { name: "ProfessionsSearchBoxClearIcon", texture_atlas: "common-search-clearbutton",
            width: 10.0, height: 10.0, left: 3.0, top: 3.0, pos_type: "absolute", alpha: 0.5 }
    } });
    if view.book.search.is_empty() {
        out.extend(label(
            "ProfessionsSearchPlaceholder".into(),
            "Search",
            (34.0, 80.0, search_width - 16.0, 20.0),
            (12.0, "0.5,0.5,0.5,1", "LEFT"),
        ));
    }
    out
}

fn category_row(
    index: usize,
    category: &str,
    key: &str,
    y: f32,
    collapsed: bool,
    learned: bool,
) -> Element {
    let prefix = if key == "favorites" {
        "ProfessionsFavorites".into()
    } else {
        format!("ProfessionCategory{index}")
    };
    let mut children = Vec::new();
    for (suffix, atlas, rect) in [
        (
            "Left",
            "Professions-recipe-header-left",
            (0.0, 4.0, 14.0, 26.0),
        ),
        (
            "Middle",
            "Professions-recipe-header-middle",
            (14.0, 4.0, ROW_WIDTH - 28.0, 26.0),
        ),
        (
            "Right",
            "Professions-recipe-header-right",
            (ROW_WIDTH - 14.0, 4.0, 14.0, 26.0),
        ),
    ] {
        children.extend(art::atlas(&format!("{prefix}{suffix}"), atlas, rect));
    }
    let icon = if collapsed {
        "Professions-recipe-header-expand"
    } else {
        "Professions-recipe-header-collapse"
    };
    children.extend(art::atlas(
        &format!("{prefix}Collapse"),
        icon,
        (ROW_WIDTH - 21.0, 6.0, 11.0, 8.0),
    ));
    let color = if learned {
        game_engine_ui_model::quest_art::NORMAL_FONT_COLOR
    } else {
        "0.5,0.5,0.5,1"
    };
    children.extend(label(
        format!("{prefix}Label"),
        category,
        (10.0, 0.0, ROW_WIDTH - 35.0, CATEGORY_HEIGHT),
        (12.0, color, "LEFT"),
    ));
    let action = format!("profession:category:{key}");
    game_engine_ui_model::selection_list::row(
        prefix,
        &action,
        true,
        (0.0, y, ROW_WIDTH, CATEGORY_HEIGHT),
        (&game_engine_ui_model::selection_list::AUTHORED, false),
        children,
    )
}

fn difficulty(view: &ProfessionView, recipe: &Recipe) -> RecipeDifficulty {
    let Some(line) = view
        .book
        .snapshot
        .lines
        .iter()
        .find(|line| line.skill_line == recipe.skill_line)
    else {
        return RecipeDifficulty::Trivial;
    };
    if line.rank >= line.max_rank {
        return RecipeDifficulty::Trivial;
    }
    recipe_difficulty(line.rank, recipe.trivial_low, recipe.trivial_high)
}

fn recipe_row(view: &ProfessionView, recipe: &Recipe, y: f32, favorite: bool) -> Element {
    let prefix = if favorite {
        format!("ProfessionFavoriteRecipe{}", recipe.spell_id)
    } else {
        format!("ProfessionRecipe{}", recipe.spell_id)
    };
    let learned = view.book.snapshot.spells.contains(&recipe.spell_id);
    let icon = match difficulty(view, recipe) {
        RecipeDifficulty::Optimal => Some("Professions-Icon-Skill-High"),
        RecipeDifficulty::Medium => Some("Professions-Icon-Skill-Medium"),
        RecipeDifficulty::Easy => Some("Professions-Icon-Skill-Low"),
        RecipeDifficulty::Trivial => None,
    };
    let mut children = recipe_row_art(view, recipe, &prefix, icon.filter(|_| learned), favorite);
    let color = if learned {
        PROFESSION_RECIPE_COLOR
    } else {
        "0.5,0.5,0.5,1"
    };
    children.extend(label(
        format!("{prefix}Label"),
        &recipe.name,
        (17.0, 0.0, ROW_WIDTH - 48.0, ROW_HEIGHT),
        (12.0, color, "LEFT"),
    ));
    let count = view
        .recipe_craftable
        .get(&recipe.spell_id)
        .copied()
        .unwrap_or(0);
    if learned && count > 0 {
        children.extend(label(
            format!("{prefix}Count"),
            &format!("[{count}]"),
            (ROW_WIDTH - 40.0, 0.0, 30.0, ROW_HEIGHT),
            (12.0, PROFESSION_RECIPE_COLOR, "RIGHT"),
        ));
    }
    let action = format!(
        "profession:{}:{}",
        if favorite {
            "favorite-select"
        } else {
            "select"
        },
        recipe.spell_id
    );
    game_engine_ui_model::selection_list::row(
        prefix,
        &action,
        true,
        (10.0, y, ROW_WIDTH - 10.0, ROW_HEIGHT),
        (recipe_template(view, recipe, favorite), false),
        children,
    )
}

fn recipe_is_selected(view: &ProfessionView, recipe: &Recipe, favorite: bool) -> bool {
    let favorite_instance = view.selected_favorite && view.book.search.trim().is_empty();
    view.book.selected == Some(recipe.spell_id) && favorite_instance == favorite
}

/// Blizzard_ProfessionsRecipeList.lua:375-376: the hover overlay shows only while the
/// recipe is not selected; its selected overlay is part of the row art.
fn recipe_template(
    view: &ProfessionView,
    recipe: &Recipe,
    favorite: bool,
) -> &'static game_engine_ui_model::selection_list::RowTemplate {
    if recipe_is_selected(view, recipe, favorite) {
        &game_engine_ui_model::selection_list::AUTHORED
    } else {
        &game_engine_ui_model::selection_list::PROFESSION_RECIPE
    }
}

fn recipe_row_art(
    view: &ProfessionView,
    recipe: &Recipe,
    prefix: &str,
    icon: Option<&str>,
    favorite: bool,
) -> Element {
    let mut out = Vec::new();
    if recipe_is_selected(view, recipe, favorite) {
        out.extend(art::atlas(
            &format!("{prefix}Selected"),
            "Professions_Recipe_Active",
            (-10.0, 1.0, ROW_WIDTH, 19.0),
        ));
    }
    if let Some(icon) = icon {
        out.extend(art::atlas(
            &format!("{prefix}SkillUp"),
            icon,
            (0.0, 3.0, 13.0, 15.0),
        ));
    }
    out
}
