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
    ("wow", 4691255, "shared Retail bag bar sheet"),
    ("wowf", 8069118, "Forever bag window horizontal metal sheet"),
    ("wow", 4505182, "Modern nameplate cast sheet"),
    ("wow", 1300837, "nameplate interrupt shield sheet"),
    ("wow", 959719, "nameplate cast glow"),
    ("wowf", 8311977, "Forever nameplate cast sheet"),
    ("wowf", 8165538, "Forever nameplate level sheet"),
)


def seed_world_ui_textures(graph):
    previous = graph.product
    try:
        for product, fdid, reason in WORLD_UI_TEXTURES:
            graph.product = product
            graph.add_flat(fdid, "blp", reason, exact_path=f"textures/{fdid}.blp")
    finally:
        graph.product = previous


WORLD_UI_TABLES = (
    # Minimap, QuestPoiCatalog, and EntranceCatalog read these before interacting.
    "Vignette", "ChrRaces", "QuestPOIPoint", "QuestPOIBlob", "JournalInstance",
    "Map", "JournalInstanceEntrance", "MapDifficulty", "DungeonEncounter", "Difficulty",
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


def record_character_select_metadata(graph):
    sources = (
        ("db2/active", "wow", ("ChrRaces", "ChrClasses", "UiTextureKit")),
        ("db2/1.60.1.70205", "wow_classic_beta", ("ChrRaces",)),
        ("", "wow", ("WarbandScene", "WarbandScenePlacement", "WarbandScenePlacementOption")),
    )
    for directory, product, names in sources:
        for name in names:
            path = graph.data / directory / (name + ".csv")
            if not path.is_file():
                graph.issue("missing_metadata_file", str(path.relative_to(graph.data)))
            elif graph.receipt_audit:
                receipt = None if directory else graph.data / "db2/active/receipt.json"
                graph.verify_metadata(path, name, product=product, receipt_path=receipt)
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
            directory = "db2/active" if product == "wow" else "db2/1.60.1.70205"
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
