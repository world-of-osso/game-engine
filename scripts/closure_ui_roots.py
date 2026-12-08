"""Exact native character-select and selected-map loading UI input roots."""

from collections import defaultdict

from closure_seeds import Catalogs, number

LOADING_ART = (
    "ui/loading-bar-steel-shell-left.png",
    "ui/loading-bar-steel-shell-center.png",
    "ui/loading-bar-steel-shell-right.png",
    "ui/loading-bar-fill-v3-alchemical.png",
)


WORLD_UI_TEXTURES = (
    # ActiveWowCursor::Default before hover, and eager CastArt/LevelArt loaders.
    # Sheet choices are covered by godot/rust/src/nameplate_skin_tests.rs.
    ("wow", 131028, "native default world cursor"),
    ("wow", 137057, "Forever HUD flare_panel tooltip border"),
    ("wow", 312922, "Forever HUD flare_panel dark backdrop"),
    # FOREVER_CHAT_HEADER_FDIDS and the eager Bags UI mount.
    ("wow", 130949, "Forever chat menu glyph"),
    ("wow", 131129, "Forever chat channel glyph"),
    ("wow", 1537274, "Forever chat social glyph sheet"),
    ("wow", 5390329, "Forever chat volume glyph sheet"),
    # Bags projects the closed backpack too: HeldBag metal, search, money and slots.
    ("wow", 4691255, "shared Retail bag bar sheet"),
    ("wow", 133633, "backpack portrait"),
    ("wow", 130924, "shared circular portrait alpha mask"),
    ("wow", 2406979, "Modern bag window metal corners"),
    ("wow", 2406984, "Modern bag window vertical metal edges"),
    ("wow", 2406987, "Modern bag window horizontal metal edges"),
    ("wow", 4700695, "shared flat panel background corners"),
    ("wow", 4701874, "Modern bag window empty slot"),
    ("wow", 4701877, "shared backpack money strip"),
    ("wow", 6725697, "shared backpack search glyphs and Modern border"),
    ("wowf", 8069114, "Forever bag window vertical metal edges"),
    ("wowf", 8069116, "Forever bag window metal corners"),
    ("wowf", 8069118, "Forever bag window horizontal metal edges"),
    ("wowf", 8086476, "Forever backpack search border"),
    ("wowf", 8187737, "Forever bag window empty slot"),
    # ACTION_BAR_ART_FDIDS and the character micro-button's explicit preloads.
    ("wow", 237699, "vehicle exit pressed texture"),
    ("wow", 237700, "vehicle exit normal texture"),
    ("wow", 4613342, "Modern action bar sheet preload"),
    ("wowf", 7948328, "Forever action bar slot and icon frames"),
    ("wow", 7518377, "damage meter settings glyph"),
    ("wow", 4708813, "character micro-button sheet preload"),
    ("wow", 5228950, "character micro-button portrait mask"),
    # minimap_texture_fdids for the startup cluster, before any blips.
    ("wow", 136431, "minimap player arrow"),
    ("wow", 136477, "minimap launcher highlight"),
    ("wow", 136484, "Forever minimap day and night dial"),
    ("wow", 4618651, "minimap HUD frame sheet"),
    ("wow", 4618654, "minimap vertical trim sheet"),
    ("wow", 4618663, "minimap calendar day sheet"),
    # QuestAreaArt::load reads both map variants on the first in-world update.
    ("wow", 342529, "shared quest area fill"),
    ("wow", 342531, "world map quest area rim"),
    ("wow", 533895, "minimap quest area rim"),
    ("wow", 1083696, "minimap selected quest area rim"),
    # cache_objective_tracker_textures preloads these before showing the tracker.
    ("wow", 137012, "objective tracker status bar"),
    ("wow", 1113812, "objective tracker bonus objective sheet"),
    ("wow", 1339312, "objective tracker world quest sheet"),
    ("wow", 3509168, "objective tracker quest turn-in sheet"),
    ("wow", 5320671, "objective tracker chrome sheet"),
    ("wow", 5320914, "objective tracker quest POI sheet"),
    ("wow", 5423566, "objective tracker in-progress quest sheet"),
    ("wow", 5735970, "shared objective tracker scenario header"),
    ("wow", 2829779, "battleground double-state objective icon atlas"),
    # game_menu_main projects the dialog background, border and title on Escape.
    ("wow", 131071, "game menu tiled background"),
    ("wow", 3056750, "Modern game menu corners and horizontal edges"),
    ("wow", 3056755, "Modern game menu vertical edges"),
    ("wow", 3058483, "Modern game menu title sheet"),
    ("wowf", 8069120, "Forever game menu corners and horizontal edges"),
    ("wowf", 8069122, "Forever game menu vertical edges"),
    ("wowf", 8069124, "Forever game menu title sheet"),
    ("wow", 7367529, "Modern game menu buttons and shared highlight"),
    ("wowf", 8063723, "Forever game menu button states"),
    # The Sound page builds the Options list scrollbar even when it is hidden.
    ("wow", 1318750, "Options selected category highlight"),
    ("wow", 4614134, "shared Options checkbox and checkmark"),
    ("wowf", 8086434, "Sound Options volume slider"),
    ("wowf", 8086468, "Options frame, hover and tab caps"),
    ("wowf", 8086474, "Forever Sound Options checkbox"),
    ("wowf", 8069100, "Options small scrollbar sheet"),
    ("wowf", 8069102, "Options scrollbar arrows and caps"),
    ("wowf", 8069104, "Options long scrollbar middle"),
    ("wowf", 8086478, "Options scrollbar track and thumb middle"),
    ("wow", 4505182, "Modern nameplate cast sheet"),
    ("wow", 1300837, "nameplate interrupt shield sheet"),
    ("wow", 959719, "nameplate cast glow"),
    ("wowf", 8311977, "Forever nameplate cast sheet"),
    ("wowf", 8165538, "Forever nameplate level sheet"),
)


def seed_world_ui_assets(graph):
    previous = graph.product
    try:
        for product, fdid, reason in WORLD_UI_TEXTURES:
            graph.product = product
            graph.add_flat(fdid, "blp", reason, exact_path=f"textures/{fdid}.blp")
        graph.product = "wow"
        graph.add_flat(567407, "ogg", "native UI click SoundKits 856 and 857",
                       exact_path="sounds/ui/567407.ogg")
    finally:
        graph.product = previous


WORLD_UI_TABLES = (
    # Minimap, QuestPoiCatalog, and EntranceCatalog read these before interacting.
    "Vignette", "ChrRaces", "QuestPOIPoint", "QuestPOIBlob", "JournalInstance",
    "Map", "JournalInstanceEntrance", "MapDifficulty", "DungeonEncounter", "Difficulty",
    "GlobalStrings",
    # Assisted Combat eagerly loads both catalogs, including referenced modifier trees.
    # SpellCategories and PlayerCondition are already rooted with the spell metadata.
    "CooldownSet", "CooldownSetSpell", "CooldownSetLinkedSpell", "AssistedCombat",
    "AssistedCombatStep", "AssistedCombatRule", "ModifierTree",
    # RecipeCatalog::load also initializes crafting quality and reagent choices.
    "SkillLineXTraitTree", "TradeSkillCategory", "SpellReagents", "CraftingQualityAtlasSet",
    "CraftingQuality", "CraftingReagentQuality", "MCRSlotXMCRCategory",
    "ModifiedCraftingReagentSlot", "ModifiedCraftingSpellSlot",
    # Double-state icon rows join authenticated map, visualization, state and tooltip data.
    "UiWidget", "UiWidgetMap", "UiWidgetVisualization", "UiWidgetDataSource",
    "UiWidgetStringSource", "UiTextureKit", "WorldStateExpression",
)


def record_world_ui_metadata(graph):
    directory = graph.data / "db2/active"
    for name in WORLD_UI_TABLES:
        path = directory / f"{name}.csv"
        if not path.is_file():
            graph.issue("missing_metadata_file", str(path.relative_to(graph.data)))
        elif graph.receipt_audit:
            graph.verify_metadata(path, name, product="wow")
        else:
            graph.input_file(path)


# ChrClasses ID order in main_action_bar_component::class_shield_name.
CLASS_SHIELDS = dict(enumerate((
    "warrior", "paladin", "hunter", "rogue", "priest", "deathknight", "shaman",
    "mage", "warlock", "monk", "druid", "demonhunter", "evoker",
), 1))


def record_world_class_shields(graph, characters):
    classes = CLASS_SHIELDS.keys() if characters == "all" else {
        character.get("class") for character in characters
    }
    for class_id in sorted(classes & CLASS_SHIELDS.keys()):
        for side in ("left", "right"):
            relative = f"ui/endcaps/{side}/{CLASS_SHIELDS[class_id]}.ktx2"
            path = graph.data / relative
            if not path.is_file():
                graph.issue("missing_generated_ui_art", relative)
                continue
            graph.input_file(path)
            graph.inputs[relative]["identity_status"] = "unverified_generated_artifact"


def record_character_select_metadata(graph):
    sources = (
        ("db2/active", "wow", ("ChrRaces", "ChrClasses", "UiTextureKit")),
        ("db2/forever", "wow_classic_beta", ("ChrRaces",)),
        ("", "wow", ("WarbandScene", "WarbandScenePlacement", "WarbandScenePlacementOption")),
    )
    for directory, product, names in sources:
        for name in names:
            path = graph.data / directory / (name + ".csv")
            if not path.is_file():
                graph.issue("missing_metadata_file", str(path.relative_to(graph.data)))
            elif graph.receipt_audit:
                graph.verify_metadata(path, name, product=product)
            else:
                graph.input_file(path)


def record_loading_chrome(graph):
    for relative in LOADING_ART:
        path = graph.data / relative
        if not path.is_file():
            graph.issue("missing_generated_ui_art", relative)
            continue
        graph.input_file(path)
        graph.inputs[relative]["identity_status"] = "unverified_generated_artifact"


def loading_ids(row):
    main = number(row, "MainImageFileDataID")
    if main:
        return {main}
    return {number(row, column) for column in (
        "NarrowScreenFileDataID", "WideScreenFileDataID", "WideScreen169FileDataID",
    )} - {0}


def selected_loading_screens(graph, maps, regions):
    catalogs = {}
    by_map = defaultdict(set)
    for region in regions:
        by_map[number(region, "MapID")].add(number(region, "LoadingScreenID"))
    for spec in maps:
        product = spec.get("product", graph.product)
        if product not in catalogs:
            directory = "db2/active" if product == "wow" else "db2/forever"
            catalogs[product] = Catalogs(graph, source=(directory, product))
        row = catalogs[product].index("Map").get(spec["id"])
        screens = set(by_map[spec["id"]])
        if row is not None:
            screens.add(number(row, "LoadingScreenID"))
        for screen in sorted(screens - {0}):
            yield spec["id"], screen


def seed_loading_art(graph, maps):
    if not maps:
        return
    record_loading_chrome(graph)
    catalog = Catalogs(graph, source=("db2/active", "wow"))
    artwork = catalog.index("LoadingScreens")
    regions = catalog.rows("MapLoadingScreen")
    for map_id, screen in selected_loading_screens(graph, maps, regions):
        row = artwork.get(screen)
        if row is None:
            graph.issue("missing_metadata_row", f"LoadingScreens ID={screen} for map {map_id}")
            continue
        previous = graph.product
        graph.product = "wow"
        try:
            for fdid in sorted(loading_ids(row)):
                reason = f"native map {map_id} LoadingScreens {screen} artwork"
                graph.add_flat(fdid, "blp", reason)
        finally:
            graph.product = previous
