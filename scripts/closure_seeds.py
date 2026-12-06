"""Configurable content roots, separate from the fixed-point byte traversal.

Unresolved joins remain audit errors. Tables and legacy cache files are read only;
metadata source/build and authenticated byte provenance are distinct concepts.
"""

import csv
import hashlib
import json
import re
import sqlite3
from collections import defaultdict
from contextlib import closing, contextmanager

from db2_source import open_csv


def number(row, key):
    value = row.get(key)
    return int(value) if value not in (None, "") else 0


@contextmanager
def readonly(path):
    with closing(
        sqlite3.connect(path.resolve().as_uri() + "?mode=ro", uri=True)
    ) as conn:
        conn.row_factory = sqlite3.Row
        conn.execute("BEGIN")
        yield conn


class Catalogs:
    def __init__(self, graph, *, source=None):
        self.graph = graph
        self.source = source
        self.tables = {}
        self.indices = {}

    def rows(self, name):
        if name not in self.tables:
            overrides = self.graph.seeds.get("table_paths", {})
            if self.source is not None:
                directory, _ = self.source
                path = self.graph.data / directory / (name + ".csv")
            elif name in overrides:
                path = self.graph.data / overrides[name]
                if not self.graph.receipt_audit:
                    self.graph.issue(
                        "unverified_metadata_build",
                        f"{name}: explicit legacy source {overrides[name]}",
                    )
            else:
                path = (
                    self.graph.data
                    / "db2"
                    / self.graph.metadata_build
                    / (name + ".csv")
                )
            from closure_nonmodel_receipts import ROW_SOURCE_ONLY

            if self.graph.receipt_audit and str(path.relative_to(self.graph.data)) in ROW_SOURCE_ONLY:
                self.tables[name] = self.receipted_rows(path, name)
            elif not path.is_file():
                self.graph.issue(
                    "missing_metadata_file", str(path.relative_to(self.graph.data))
                )
                self.tables[name] = []
            elif self.graph.receipt_audit:
                self.tables[name] = self.receipted_rows(path, name)
            else:
                self.tables[name] = self.read_rows(path)
        return self.tables[name]

    def receipted_rows(self, path, name):
        from closure_nonmodel_receipts import ROW_RECEIPTS, qualified_selected_rows

        product = self.source[1] if self.source else self.graph.product
        if str(path.relative_to(self.graph.data)) in ROW_RECEIPTS:
            return qualified_selected_rows(self.graph, path, product)
        if not self.graph.verify_metadata(path, name, product=product):
            return []
        return self.read_rows(path)

    def read_rows(self, path):
        self.graph.input_file(path)
        try:
            with open_csv(path) as stream:
                return list(csv.DictReader(stream))
        except (OSError, ValueError, KeyError, AttributeError, TypeError) as error:
            self.graph.issue('metadata_receipt_mismatch', f'{path}: {error}')
            return []

    def index(self, name, key="ID"):
        identity = name, key
        if identity not in self.indices:
            self.indices[identity] = {number(row, key): row for row in self.rows(name)}
        return self.indices[identity]

    def required(self, name, key):
        row = self.index(name).get(key)
        if row is None:
            self.graph.issue("missing_metadata_row", f"{name} ID={key}")
        return row


def seed_displays(graph, catalogs, displays):
    if graph.receipt_audit:
        from closure_root_products import seed_displays as seed_sourced_displays

        return seed_sourced_displays(graph, displays)
    if not hasattr(graph, "appearance"):
        graph.appearance = None
    models = catalogs.index("CreatureModelData")
    info = catalogs.index("CreatureDisplayInfo")
    for display in sorted(set(displays)):
        row = info.get(display)
        if row is None:
            graph.issue("missing_metadata_row", f"CreatureDisplayInfo ID={display}")
            continue
        model_id = number(row, "ModelID")
        model = models.get(model_id)
        if not model or not number(model, "FileDataID"):
            graph.issue(
                "missing_metadata_row",
                f"CreatureModelData ID={model_id} display={display}",
            )
        else:
            graph.add(
                number(model, "FileDataID"),
                "m2",
                f"display {display} -> CreatureModelData {model_id}",
            )
        for key, value in row.items():
            if key.startswith("TextureVariationFileDataID_") and int(value):
                graph.add(int(value), "blp", f"display {display} {key}")
        if number(row, "ExtendedDisplayInfoID"):
            if graph.appearance is None:
                from closure_appearance import DisplayAppearanceReferences

                graph.appearance = DisplayAppearanceReferences(graph, catalogs)
            graph.appearance.expand(
                display,
                number(row, "ExtendedDisplayInfoID"),
                number(model or {}, "FileDataID"),
            )
    if graph.appearance is not None:
        graph.appearance.flush_items()


def seed_items(graph, catalogs, db, item_ids):
    if graph.receipt_audit or (item_ids and isinstance(item_ids[0], dict)):
        from closure_root_products import seed_items as seed_sourced_items

        return seed_sourced_items(graph, item_ids)
    displays = set()
    for item in sorted(set(item_ids)):
        row = db.execute(
            "SELECT DisplayInfoID FROM content_item WHERE ID=?", (item,)
        ).fetchone()
        if row is None:
            graph.issue("missing_metadata_row", f"content_item ID={item}")
        elif row[0]:
            displays.add(int(row[0]))
    seed_item_displays(graph, catalogs, displays)


def seed_item_displays(graph, catalogs, displays):
    if graph.receipt_audit:
        from closure_root_products import (
            seed_item_displays as seed_sourced_item_displays,
        )

        return seed_sourced_item_displays(graph, displays)
    return seed_item_display_rows_from_tables(graph, catalogs, displays)


def seed_item_display_rows_from_tables(graph, catalogs, displays):
    info = catalogs.index("ItemDisplayInfo")
    model_rows = defaultdict(list)
    texture_rows = defaultdict(list)
    material_rows = defaultdict(set)
    for row in catalogs.rows("ModelFileData"):
        model_rows[number(row, "ModelResourcesID")].append(row)
    for row in catalogs.rows("TextureFileData"):
        texture_rows[number(row, "MaterialResourcesID")].append(row)
    for table in ["ItemDisplayInfoMaterialRes", "ItemDisplayInfoModelMatRes"]:
        for row in catalogs.rows(table):
            material_rows[number(row, "ItemDisplayInfoID")].add(
                number(row, "MaterialResourcesID")
            )
    for display in sorted(displays):
        row = info.get(display)
        if row is None:
            graph.issue("missing_metadata_row", f"ItemDisplayInfo ID={display}")
            continue
        models = {
            number(row, key) for key in row if key.startswith("ModelResourcesID_")
        } - {0}
        materials = {
            number(row, key)
            for key in row
            if key.startswith("ModelMaterialResourcesID_")
        } - {0}
        materials.update(material_rows[display])
        for resource in sorted(models):
            matches = model_rows[resource]
            if not matches:
                graph.issue(
                    "missing_metadata_row",
                    f"item display {display} ModelResourcesID={resource}",
                )
            for match in matches:
                graph.add(
                    number(match, "FileDataID"),
                    "m2",
                    f"item display {display} ModelResourcesID {resource} (all component variants)",
                )
        for resource in sorted(materials - {0}):
            matches = texture_rows[resource]
            if not matches:
                graph.issue(
                    "missing_metadata_row",
                    f"item display {display} MaterialResourcesID={resource}",
                )
            for match in matches:
                graph.add(
                    number(match, "FileDataID"),
                    "blp",
                    f"item display {display} MaterialResourcesID {resource}",
                )


def add_spell_icon(graph, fdid, reason):
    if fdid > 0:
        graph.add_flat(fdid, "blp", reason)


def seed_icons(graph, catalogs, spells):
    wanted = set(spells)
    found = set()
    for row in catalogs.rows("SpellMisc"):
        spell = number(row, "SpellID")
        if spell not in wanted or number(row, "DifficultyID") != 0:
            continue
        found.add(spell)
        for key in ["SpellIconFileDataID", "ActiveIconFileDataID"]:
            add_spell_icon(
                graph, number(row, key), f"spell {spell} SpellMisc {row['ID']} {key}"
            )
    for spell in sorted(wanted - found):
        # Native apply_misc only updates named spells with a readable base row.
        # Preserve source residuals separately from required metadata joins.
        graph.issue(
            "source_spell_misc_absent",
            f"SpellMisc SpellID={spell} DifficultyID=0: no readable base row; native requests no icon from SpellMisc",
        )


def seed_terrain(graph, config):
    selected = set()
    tiles_by_directory = defaultdict(set)
    pattern = re.compile(r"world/maps/([^/]+)/([^/]+)_(\d+)_(\d+)\.adt$")
    for path in graph.paths.values():
        match = pattern.fullmatch(path)
        if match and match[1] == match[2]:
            tiles_by_directory[match[1]].add((int(match[3]), int(match[4])))
    for map_spec in config["maps"]:
        directory = map_spec["directory"].lower()
        tiles = map_spec["tiles"]
        named_tiles = sorted(tiles_by_directory[directory]) if tiles == "all" else tiles
        fdid = seed_map_wdt(graph, map_spec, directory)
        if fdid:
            graph.wdt_selections[graph.asset_key(fdid, "wdt")] = (
                map_spec, named_tiles
            )
        elif "wdt_fdid" not in map_spec:
            # Raw discovery of a map with no declared WDT identity.
            seed_named_tiles(graph, map_spec, named_tiles)
        logical = f"world/maps/{directory}/{directory}.wdl"
        horizon = graph.runtime_paths.get(logical)
        if horizon is not None:
            graph.add_flat(horizon, 'wdl', f"map {map_spec['id']} horizon ({logical})")
        selected.update((map_spec["id"], x, y) for x, y in named_tiles)
    return selected


def seed_map_wdt(graph, map_spec, directory):
    if "wdt_fdid" in map_spec:
        fdid = map_spec["wdt_fdid"]
        if fdid:
            graph.add(fdid, "wdt", f"Map {map_spec['id']} WdtFileDataID")
        else:
            graph.resolve(
                "map_declared_wdt", None, "not_needed",
                f"Map {map_spec['id']} WdtFileDataID=0; native read_fdid_file rejects zero before file IO, not a supported-map certification",
            )
        return fdid
    logical = f"world/maps/{directory}/{directory}.wdt"
    if logical in graph.by_path:
        return graph.named(logical, "wdt", f"map {map_spec['id']} wdt", None)
    return None


def seed_named_tiles(graph, map_spec, tiles, parent=None):
    directory = map_spec["directory"].lower()
    for x, y in tiles:
        for suffix in ["", "_tex0", "_obj0", "_obj1"]:
            logical = f"world/maps/{directory}/{directory}_{x}_{y}{suffix}.adt"
            if suffix == "_obj1" and logical not in graph.by_path:
                continue
            graph.named(
                logical, "adt", f"map {map_spec['id']} tile {x},{y}{suffix}", parent
            )


def seed_skyboxes(graph, catalogs, map_ids):
    if not map_ids:
        return
    params = {
        number(row, key)
        for row in catalogs.rows("Light")
        if number(row, "ContinentID") in map_ids
        for key in row
        if key.startswith("LightParamsID_") and number(row, key)
    }
    param_rows = catalogs.index("LightParams") if params else {}
    skies = set()
    for param in sorted(params):
        row = param_rows.get(param)
        if row is None:
            graph.issue("missing_metadata_row", f"LightParams ID={param}")
        elif number(row, "LightSkyboxID"):
            skies.add(number(row, "LightSkyboxID"))
    sky_rows = catalogs.index("LightSkybox") if skies else {}
    for sky in sorted(skies):
        row = sky_rows.get(sky)
        if row is None:
            graph.issue("missing_metadata_row", f"LightSkybox ID={sky}")
            continue
        for column in ("SkyboxFileDataID", "CelestialSkyboxFileDataID"):
            if number(row, column):
                graph.add(number(row, column), "m2", f"LightSkybox {sky} {column}")


def npc_displays(db, tiles):
    spawns = []
    for map_id, x, y in sorted(tiles):
        spawns.extend(
            dict(row)
            for row in db.execute(
                "SELECT guid,id1,id2,id3,modelid,position_x,position_y FROM content_creature "
                "WHERE map=? AND position_x>? AND position_x<=? AND position_y>? AND position_y<=? ORDER BY guid",
                (
                    map_id,
                    (31 - y) * (1600 / 3),
                    (32 - y) * (1600 / 3),
                    (31 - x) * (1600 / 3),
                    (32 - x) * (1600 / 3),
                ),
            )
        )
    displays = set()
    for spawn in spawns:
        if spawn["modelid"]:
            displays.add(spawn["modelid"])
        for key in ["id1", "id2", "id3"]:
            if spawn[key]:
                displays.update(
                    row[0]
                    for row in db.execute(
                        "SELECT CreatureDisplayID FROM content_creature_template_model WHERE CreatureID=? ORDER BY Idx",
                        (spawn[key],),
                    )
                )
    return spawns, sorted(displays - {0})


def select_game_object_templates(db, selector, tiles):
    if selector == "all":
        rows = list(
            db.execute(
                "SELECT entry,type,displayId FROM content_gameobject_template ORDER BY entry"
            )
        )
    elif selector == "tiles":
        rows = []
        for map_id, x, y in sorted(tiles):
            rows.extend(
                db.execute(
                    "SELECT t.entry,t.type,t.displayId FROM content_gameobject g "
                    "JOIN content_gameobject_template t ON t.entry=g.id "
                    "WHERE g.map=? AND g.position_x>? AND g.position_x<=? "
                    "AND g.position_y>? AND g.position_y<=? ORDER BY t.entry",
                    (
                        map_id,
                        (31 - y) * (1600 / 3),
                        (32 - y) * (1600 / 3),
                        (31 - x) * (1600 / 3),
                        (32 - x) * (1600 / 3),
                    ),
                )
            )
    else:
        raise ValueError(f"Unknown game_objects selector: {selector!r}")
    templates = {
        int(row[0]): {
            "entry": int(row[0]),
            "type": int(row[1]),
            "display_id": int(row[2]),
        }
        for row in rows
    }
    return [templates[entry] for entry in sorted(templates)]


# Matches game_objects.rs::game_object_is_renderable and game_object_cursor.
RENDERABLE_GAME_OBJECT_TYPES = frozenset({
    0, 1, 3, 5, 6, 7, 8, 10, 15, 17, 18, 19, 22, 23, 24, 34, 35,
    36, 37, 42, 48, 49, 50,
})


def authored_model_kind(graph, fdid, reason):
    path = graph.paths.get(fdid, "")
    listed = path.rsplit(".", 1)[-1].lower()
    receipts = getattr(graph, "receipts", {})
    kinds = {kind for kind in ("m2", "wmo") if (graph.product, fdid, kind) in receipts}
    if listed in {"m2", "wmo"}:
        kinds.add(listed)
    if len(kinds) == 1:
        return next(iter(kinds))
    graph.issue("unresolved_model_kind", f"{reason}: FDID {fdid} path {path!r} kinds {sorted(kinds)}", fdid)
    return None


def seed_game_objects(graph, catalogs, db, selector, tiles):
    templates = select_game_object_templates(db, selector, tiles)
    if not templates:
        return []
    if selector == "all":
        graph.issue(
            "game_object_reachability_superset",
            "all native-renderable game-object templates, including unspawned/script-summoned objects; not a pruned server-reachable set",
        )
    displays = catalogs.index("GameObjectDisplayInfo")
    for template in templates:
        if template["type"] not in RENDERABLE_GAME_OBJECT_TYPES:
            continue
        display = template["display_id"]
        if not display:
            continue
        row = displays.get(display)
        if row is None or not number(row, "FileDataID"):
            graph.issue(
                "missing_metadata_row",
                f"GameObjectDisplayInfo ID={display} FileDataID for template {template['entry']}",
            )
            continue
        fdid = number(row, "FileDataID")
        reason = f"game object template {template['entry']} display {display}"
        kind = authored_model_kind(graph, fdid, reason)
        if kind is not None:
            graph.add(fdid, kind, reason)
    return templates


LOADOUT_COLUMNS = ("ID", "ChrClassID", "Purpose", "ModID", "RaceMasks_0", "RaceMasks_1")
LOADOUT_MEMBER_COLUMNS = ("ID", "CharacterLoadoutID", "ItemID")
FOREVER_LOADOUT_BUILD = "1.60.1.70205"


def read_world_loadout(db, character, masks, product):
    forever = product == "wow_classic_beta"
    forever_build = FOREVER_LOADOUT_BUILD
    where = (
        "WHERE l.Purpose=9 AND l.ChrClassID=? "
        "AND ((l.RaceMasks_0 & ?)!=0 OR (l.RaceMasks_1 & ?)!=0) "
        "AND EXISTS (SELECT 1 FROM db2_row_source p "
        "WHERE p.table_name='character_loadout' AND p.row_id=l.ID AND p.build=?)=?"
    )
    params = (character["class"], *masks, forever_build, forever)
    loads = db.execute(
        "SELECT " + ",".join(f"l.{name}" for name in LOADOUT_COLUMNS)
        + " FROM character_loadout l " + where + " ORDER BY l.ID", params,
    )
    members = db.execute(
        "SELECT li.ID,li.CharacterLoadoutID,li.ItemID FROM character_loadout l "
        "JOIN character_loadout_item li ON li.CharacterLoadoutID=l.ID "
        + where + " ORDER BY li.ID", params,
    )
    overrides = [] if forever else [tuple(row) for row in db.execute(
        "SELECT race,class,itemid,amount FROM tdb_playercreateinfo_item "
        "WHERE race IN (0,?) AND class IN (0,?) "
        "AND itemid IN (SELECT ID FROM content_item) ORDER BY race,class,itemid",
        (character["race"], character["class"]),
    )]
    return {
        "race": character["race"], "class": character["class"], "product": product,
        "loadouts": [tuple(row) for row in loads],
        "memberships": [tuple(row) for row in members],
        "tdb_overrides": overrides,
    }


def verify_world_loadout(graph, cohort, masks):
    from closure_root_products import SOURCES, source_catalog

    product = cohort["product"]
    directory = SOURCES[product]
    with source_catalog(graph, product) as catalogs:
        loads = catalogs.rows("CharacterLoadout")
        members = catalogs.rows("CharacterLoadoutItem")
    sources = [f"{directory}/{name}.csv" for name in ("CharacterLoadout", "CharacterLoadoutItem")]
    reason = f"{product} race {cohort['race']} class {cohort['class']} starting loadout"
    if any(graph.inputs.get(path, {}).get("identity_status") != "verified_export" for path in sources):
        graph.issue("world_loadout_source_identity", f"{reason}: complete authenticated export unavailable")
        return
    try:
        source_loads = (tuple(int(row[name]) for name in LOADOUT_COLUMNS) for row in loads)
        expected_loads = sorted(
            row for row in source_loads if row[2] == 9 and row[1] == cohort["class"]
            and any(bits & mask for bits, mask in zip(row[4:], masks))
        )
        load_ids = {row[0] for row in expected_loads}
        expected_members = sorted(
            tuple(int(row[name]) for name in LOADOUT_MEMBER_COLUMNS)
            for row in members if int(row["CharacterLoadoutID"]) in load_ids
        )
    except (KeyError, TypeError, ValueError) as error:
        graph.issue("world_loadout_source_identity", f"{reason}: invalid source rows: {error}")
        return
    if cohort["loadouts"] != expected_loads or cohort["memberships"] != expected_members:
        graph.issue("world_loadout_source_identity", f"{reason}: selected world rows differ from authenticated export")
    elif any(row[3] for row in cohort["tdb_overrides"]):
        graph.issue("world_loadout_source_identity", f"{reason}: contributing TDB override source is unauthenticated")
    else:
        graph.resolve("world_loadout_source_identity", None, "verified_source_rows",
                      f"{reason}: {len(expected_loads)} loadouts and {len(expected_members)} memberships match {directory}")


def starting_items(graph, catalogs, db, character):
    from closure_player_roots import player_item_definition_source, player_race_mask_bit
    from closure_root_products import ITEM_SOURCES

    source = player_item_definition_source(character["race"])
    product = ITEM_SOURCES[source]
    race_bit = player_race_mask_bit(graph, catalogs, character["race"])
    if race_bit is None:
        return []
    masks = (1 << race_bit, 0) if race_bit < 32 else (0, 1 << (race_bit - 32))
    cohort = read_world_loadout(db, character, masks, product)
    graph.seeds.setdefault("starting_loadout_rows", []).append(cohort)
    if graph.receipt_audit:
        verify_world_loadout(graph, cohort, masks)

    item_table = "skyborne_content_item" if product == "wow_classic_beta" else "content_item"
    member_ids = sorted({row[2] for row in cohort["memberships"]})
    items = set()
    if member_ids:
        placeholders = ",".join("?" for _ in member_ids)
        items.update(row[0] for row in db.execute(
            f"SELECT ID FROM {item_table} WHERE ID IN ({placeholders})", member_ids,
        ))
    for _, _, item, amount in cohort["tdb_overrides"]:
        if amount > 0:
            items.add(item)
        elif amount < 0:
            items.discard(item)
    return [(item, source) for item in sorted(items)]


def human_warrior_spellbook(db, level):
    # Exact bounded class/race: server class_data/class_progression and client's
    # future-spell listing. Include future Warrior spells because the book shows them.
    defaults = list(
        db.execute(
            "SELECT r.SkillID,r.Flags,s.CategoryID,t.Value1 FROM skill_race_class_info r "
            "JOIN skill_line s ON s.ID=r.SkillID LEFT JOIN tdb_skill_tiers t ON t.ID=r.SkillTierID "
            "WHERE r.Availability=1 AND r.SkillID!=840 AND (r.ClassMask=0 OR (r.ClassMask & 1)!=0) "
            "AND r.MinLevel<=? AND ((r.RaceMasks_0=0 AND r.RaceMasks_1=0) OR (r.RaceMasks_0 & 1)!=0) "
            "ORDER BY r.SkillID,r.ID",
            (level,),
        )
    )
    skill_values = {}
    for line, flags, category, maximum in defaults:
        if line in skill_values:
            continue
        if category == 10:
            value = 300
        elif line == 960 or category == 8:
            value = 1
        elif flags & 0x10:
            value = maximum if maximum is not None else 5 * level
        else:
            value = 1
        skill_values[line] = value
    wanted = set()
    for row in db.execute(
        "SELECT a.Spell,a.SkillLine,a.AcquireMethod,a.MinSkillLineRank,COALESCE(l.SpellLevel,0), "
        "COALESCE(m.Attributes_0,0),COALESCE(m.Attributes_4,0),COALESCE(m.Attributes_7,0),COALESCE(m.Attributes_8,0) "
        "FROM skill_line_ability a JOIN spell_name n ON n.ID=a.Spell "
        "LEFT JOIN spell_levels l ON l.SpellID=a.Spell AND l.DifficultyID=0 "
        "LEFT JOIN spell_misc m ON m.SpellID=a.Spell AND m.DifficultyID=0 "
        "WHERE a.AcquireMethod IN (1,2,4) AND (a.ClassMask=0 OR (a.ClassMask & 1)!=0) "
        "AND ((a.RaceMasks_0=0 AND a.RaceMasks_1=0) OR (a.RaceMasks_0 & 1)!=0) "
        "AND (COALESCE(m.Attributes_13,0) & 65536)=0 ORDER BY a.Spell"
    ):
        spell, line, method, rank, required, a0, a4, a7, a8 = row
        known = required <= level and (
            line == 840
            or (line in skill_values and (method != 1 or skill_values[line] >= rank))
        )
        future = line == 840 and required > level
        listed = not (
            a0 & 0x80
            or a4 & 0x8000
            or (known and a7 & 0x10000)
            or (future and a8 & 0x2000)
        )
        if (known or future) and listed:
            wanted.add(spell)
    for row in db.execute(
        "SELECT s.SpellID FROM specialization_spells s JOIN chr_specialization c ON c.ID=s.SpecID "
        "LEFT JOIN spell_levels l ON l.SpellID=s.SpellID AND l.DifficultyID=0 "
        "WHERE c.ClassID=1 AND c.OrderIndex=4 AND COALESCE(l.SpellLevel,0)<=? ORDER BY s.ID",
        (level,),
    ):
        wanted.add(row[0])
    return sorted(wanted)


def requirement_allows(graph, requirements, requirement_id, race, class_id):
    if requirement_id == 0:
        return True
    row = requirements.get(requirement_id)
    if row is None:
        graph.issue(
            "missing_customization_requirement", f"requirement {requirement_id}"
        )
        return False
    class_mask = number(row, "ClassMask")
    race_masks = [number(row, "RaceMasks_0"), number(row, "RaceMasks_1")]
    # Bounded Human race bit follows customization_catalog.rs/support. Full
    # catalog mode enumerates all choices, so it does not prune by this mask.
    race_bit = race - 1
    if graph.receipt_audit and race in {95, 96}:
        # Native customization_catalog_support.rs: Forever ChrRaces.PlayableRaceBit.
        race_bit = race - 63
    race_allowed = race_masks == [0, 0] or (
        race_bit < 64 and race_masks[race_bit // 32] & (1 << (race_bit % 32))
    )
    unlocked = not any(
        number(row, key)
        for key in [
            "ReqAchievementID",
            "ReqQuestID",
            "ReqItemModifiedAppearanceID",
            "RegionGroupMask",
        ]
    )
    class_allowed = class_mask == 0 or class_mask & (1 << (class_id - 1))
    return bool(
        number(row, "ReqType") & 1 and unlocked and class_allowed and race_allowed
    )


def seed_customizations(graph, chr_model, selector, race=1, class_id=1):
    cache = graph.seeds["customization_cache"]
    path = graph.data / cache
    if not path.is_file():
        graph.issue("missing_metadata_file", cache)
        return []
    from closure_cache_receipts import record_player_cache

    record_player_cache(graph, path)
    requirements = (
        Catalogs(graph).index("ChrCustomizationReq") if selector != "all" else {}
    )
    with readonly(path) as db:
        options = list(
            db.execute(
                "SELECT id,requirement_id FROM options WHERE chr_model_id=? ORDER BY order_index,id",
                (chr_model,),
            )
        )
        choices = []
        for option, requirement in options:
            if selector != "all" and not requirement_allows(
                graph, requirements, requirement, race, class_id
            ):
                continue
            rows = list(
                db.execute(
                    "SELECT id,requirement_id,visibility_requirement_id FROM choices WHERE option_id=? ORDER BY order_index,id",
                    (option,),
                )
            )
            if selector == "all":
                choices.extend(row[0] for row in rows)
            elif selector == "default":
                eligible = [
                    row[0]
                    for row in rows
                    if requirement_allows(graph, requirements, row[1], race, class_id)
                    and row[2] == 0
                ]
                if eligible:
                    choices.append(eligible[0])
                elif rows:
                    graph.issue(
                        "customization_requirement",
                        f"model {chr_model} option {option}: no eligible player choice",
                    )
            else:
                choices.extend(row[0] for row in rows if row[0] in selector)
        apply_choices(graph, db, choices, "all" if selector == "all" else "selected")
    return choices


def apply_choices(graph, db, choices, mode):
    selected = set(choices)
    unsupported_choices = set()
    for choice in sorted(selected):
        for row in db.execute(
            "SELECT related_choice_id,material_id,skinned_model_id,has_unsupported_effects FROM elements WHERE choice_id=?",
            (choice,),
        ):
            related, material, model, unsupported = row
            if related and related not in selected and mode != "all":
                continue
            for (fdid,) in db.execute(
                "SELECT t.file_data_id FROM materials m JOIN texture_fdids t ON t.material_resources_id=m.material_resources_id WHERE m.id=?",
                (material,),
            ):
                graph.add(
                    fdid, "blp", f"customization choice {choice} material {material}"
                )
            for (fdid,) in db.execute(
                "SELECT collection_fdid FROM skinned_models WHERE id=?", (model,)
            ):
                graph.add(
                    fdid, "m2", f"customization choice {choice} skinned model {model}"
                )
            if unsupported:
                unsupported_choices.add(choice)
    if unsupported_choices:
        if getattr(graph, "appearance", None) is None:
            from closure_appearance import DisplayAppearanceReferences

            graph.appearance = DisplayAppearanceReferences(graph, Catalogs(graph))
        # The legacy cache retains only a boolean, not the effect fields. Audit
        # every authored raw alternative for those choices rather than guessing
        # which extra field set that boolean; missing raw rows remain errors.
        graph.appearance.seed_choices(
            unsupported_choices, mode="all", require_rows=True
        )


def seed_npc_appearance(graph, displays):
    path = graph.data / "cache/npc_appearance.sqlite"
    if not path.is_file():
        graph.issue("missing_metadata_file", "cache/npc_appearance.sqlite")
        return
    graph.input_file(path)
    graph.issue(
        "unverified_cache_build",
        "npc_appearance.sqlite: no authenticated source receipt",
    )
    customization = graph.data / graph.seeds["customization_cache"]
    with readonly(path) as db:
        choice_ids = []
        for display in displays:
            for (texture,) in db.execute(
                "SELECT baked_texture_fdid FROM appearances WHERE display_id=?",
                (display,),
            ):
                graph.add(texture, "blp", f"NPC display {display} baked appearance")
            choice_ids.extend(
                row[0]
                for row in db.execute(
                    "SELECT choice_id FROM choices WHERE display_id=?", (display,)
                )
            )
        if choice_ids and customization.is_file():
            graph.input_file(customization)
            with readonly(customization) as choices:
                apply_choices(graph, choices, choice_ids, "selected")
        elif choice_ids:
            graph.issue(
                "missing_metadata_file",
                f"NPC choices need {graph.seeds['customization_cache']}",
            )


def seed_characters(graph, catalogs, selector):
    if graph.receipt_audit:
        from closure_player_roots import seed_characters as seed_sourced_characters

        return seed_sourced_characters(graph, selector)
    race_models = catalogs.rows("ChrRaceXChrModel")
    characters = selector
    if characters == "all":
        graph.issue(
            "playable_character_reachability",
            "all modeled race/sex pairs include nonplayable placeholders; supported-pair policy required",
        )
        characters = [
            {
                "race": number(row, "ChrRacesID"),
                "sex": number(row, "Sex"),
                "choices": "all",
            }
            for row in race_models
        ]
    player_displays = set()
    chr_models = catalogs.index("ChrModel")
    for character in characters:
        rows = [
            r
            for r in race_models
            if number(r, "ChrRacesID") == character["race"]
            and number(r, "Sex") == character["sex"]
        ]
        if not rows:
            graph.issue(
                "missing_metadata_row",
                f"ChrRaceXChrModel race={character['race']} sex={character['sex']}",
            )
        for row in rows:
            model_id = number(row, "ChrModelID")
            model = chr_models.get(model_id)
            if not model:
                graph.issue("missing_metadata_row", f"ChrModel ID={model_id}")
                continue
            player_displays.add(number(model, "DisplayID"))
            character["selected_choices"] = seed_customizations(
                graph,
                model_id,
                character["choices"],
                character["race"],
                character.get("class", 1),
            )
    return characters, player_displays


def record_runtime_metadata(graph):
    # Both native UI skins initialize at startup, regardless of the map product.
    atlas_tables = ("UiTextureAtlas", "UiTextureAtlasElement", "UiTextureAtlasMember")
    item_tables = ("Item", "ItemSparse", "ItemSubClass")
    icon_tables = ("ItemAppearance", "ItemModifiedAppearance")
    sources = (
        (
            "db2/active",
            "wow",
            (*atlas_tables, "Emotes", "NPCModelItemSlotDisplayInfo", *item_tables),
        ),
        ("db2/1.60.1.70938", "wowf", atlas_tables),
        (
            "db2/forever",
            "wow_classic_beta",
            ("CreatureDisplayInfo", "NPCModelItemSlotDisplayInfo"),
        ),
        ("db2/forever/items", "wow_classic_beta", (*item_tables, *icon_tables)),
        ("", "wow", icon_tables),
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


def record_runtime_terrain_and_spell_metadata(graph):
    # MapLiquidCatalog::read reads both products' entire liquid catalogs.
    liquid_tables = ("LiquidType", "LiquidObject", "LiquidMaterial", "LiquidTypeXTexture")
    # SpellVisualCatalog::SOURCE_TABLES is the native cache fingerprint contract.
    spell_tables = (
        "SpellEffect", "ChrSpecialization", "SpellXSpellVisual", "SpellVisual",
        "SpellVisualEvent", "SpellVisualKitEffect", "ShadowyEffect",
        "SpellProceduralEffect", "SpellVisualKitModelAttach", "Positioner",
        "PositionerState", "PositionerStateEntry", "SpellVisualEffectName",
        "SpellVisualAnim", "SpellVisualMissile", "AnimKitSegment", "PlayerCondition",
        "SpellMisc", "SoundKit", "SoundKitEntry", "CreatureSoundData",
        "CreatureDisplayInfo", "CreatureModelData", "ChrModel", "ChrRaceXChrModel",
        "WeaponSwingSounds2", "WeaponImpactSounds", "ItemSubClass", "Item",
        "ItemDisplayInfo", "Material",
    )
    # SpellCatalogPaths/SpellCatalog::load rebuild the index and derived cache
    # from their complete source CSV cohort even for a single level-one player.
    spellbook_tables = (
        "ChrClasses", "ChrRaces", "ChrSpecialization", "SkillLine", "SkillLineAbility",
        "SpecializationSpells", "SpellLevels", "SpellName", "Spell", "SpellMisc",
        "SpellEffect", "SpellTargetRestrictions", "SpellPower", "SpellCastTimes",
        "SpellRange", "SpellDuration", "SpellRadius", "SpellCooldowns", "SpellCategories",
        "SpellCategory", "SpellAuraOptions", "SpellShapeshiftForm",
        "SpellDescriptionVariables", "SpellXDescriptionVariables",
    )
    sources = (
        (
            "db2/active", "wow",
            (*liquid_tables, *spell_tables, *spellbook_tables, "FootstepTerrainLookup", "TerrainType",
             "GroundEffectTexture", "GroundEffectDoodad", "AnimationData", "ChrRaces", "FactionTemplate",
             "ComponentModelFileData", "ComponentTextureFileData", "HelmetGeosetData"),
        ),
        # NPC borrowed equipment reads the historical mixed component/helmet
        # catalogs as currently shipped, separate from owned player gear.
        ("db2/forever", "wow_classic_beta", (*liquid_tables,
            "ItemDisplayInfo", "ChrRaces", "ComponentModelFileData",
            "ComponentTextureFileData", "HelmetGeosetData")),
        ("", "wow", ("ItemDisplayInfoModelMatRes",)),
    )
    for directory, product, names in sources:
        for name in dict.fromkeys(names):
            path = graph.data / directory / (name + ".csv")
            if not path.is_file():
                graph.issue("missing_metadata_file", str(path.relative_to(graph.data)))
            elif graph.receipt_audit:
                graph.verify_metadata(path, name, product=product)
            else:
                graph.input_file(path)


def record_runtime_music_catalogs(graph):
    # Native sound reads these generated CSVs, not the generator's source tables.
    for name in ("music_zone_links.csv", "music_manifest.csv"):
        path = graph.data / name
        if not path.is_file():
            graph.issue("missing_generated_catalog", name)
            continue
        graph.input_file(path)
        graph.inputs[name]["generator"] = "scripts/generate_music_manifest.py"
        graph.inputs[name]["identity_status"] = "unverified_generated_artifact"
    # Native sound_client also reads the root-level area parent catalog.
    areas = graph.data / "AreaTable.csv"
    if not areas.is_file():
        graph.issue("missing_metadata_file", "AreaTable.csv")
    elif graph.receipt_audit:
        graph.verify_metadata(areas, 'AreaTable', product='wow')
    else:
        graph.input_file(areas)


def record_runtime_lighting(graph):
    # LightingCatalog reads four Retail exports at the data root, parameters
    # from db2/active, and the separate Forever table set.
    light_tables = ("Light", "LightData", "ZoneLight", "ZoneLightPoint")
    param_tables = ("LightParams", "LightSkybox")
    sources = (
        ('', 'wow', light_tables),
        ('db2/active', 'wow', param_tables),
        ('db2/forever', 'wow_classic_beta', (*light_tables, *param_tables)),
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


def seed_runtime_sky(graph):
    from asset_closure import RUNTIME_PLANET_FDIDS, RUNTIME_STARS_FDID

    # LightingCatalog uses an unscoped Retail resolver for these shared assets.
    previous = graph.product
    graph.product = "wow"
    try:
        graph.add_flat(RUNTIME_STARS_FDID, "m2", "native stars model")
        for fdid in RUNTIME_PLANET_FDIDS:
            graph.add_flat(fdid, "blp", "native planet texture")
    finally:
        graph.product = previous


# LoginRoot reads these filenames directly, not the numeric texture cache.
LOGIN_BLP_PATHS = {
    131907: "glues/mainmenu/Glues-BlizzardLogo.blp",
    374201: "ui/Common-Input-Border-B.blp",
    374202: "ui/Common-Input-Border-BL.blp",
    374203: "ui/Common-Input-Border-BR.blp",
    374204: "ui/Common-Input-Border-L.blp",
    374205: "ui/Common-Input-Border-M.blp",
    374206: "ui/Common-Input-Border-R.blp",
    374207: "ui/Common-Input-Border-T.blp",
    374208: "ui/Common-Input-Border-TL.blp",
    374209: "ui/Common-Input-Border-TR.blp",
}
LOGIN_CUSTOM_ART = (
    "glues/common/world-of-osso-background.ktx2",
    "glues/common/world-of-osso-logo.ktx2",
    # ui-toolkit's defaultbutton-nineslice-* overrides are shared file art.
    *(f"ui/login-button-generated-regular-{state}.ktx2"
      for state in ("normal", "pressed", "highlight", "disabled")),
)


def seed_runtime_login_art(graph):
    previous = graph.product
    graph.product = "wow"
    try:
        for fdid, path in LOGIN_BLP_PATHS.items():
            graph.add_flat(fdid, "blp", f"native login UI {path}", exact_path=path)
    finally:
        graph.product = previous
    for relative in LOGIN_CUSTOM_ART:
        path = graph.data / relative
        if not path.is_file():
            graph.issue("missing_generated_ui_art", relative)
            continue
        graph.input_file(path)
        graph.inputs[relative]["identity_status"] = "unverified_generated_artifact"


def seed_runtime_fonts(graph):
    from asset_closure import RUNTIME_FONT_PATHS

    for fdid, path in RUNTIME_FONT_PATHS.items():
        reason = f"native FontString {path}"
        if graph.receipt_audit:
            graph.add(fdid, "ttf", reason, product="wow")
        else:
            graph.add(fdid, "ttf", reason)


def seed_catalogs(graph, world_path, config):
    from closure_ui_roots import (
        record_character_select_metadata, record_world_class_shields, record_world_ui_metadata,
        seed_loading_art, seed_world_ui_assets,
    )

    catalogs = Catalogs(graph)
    graph.seeds = dict(config)
    record_runtime_metadata(graph)
    seed_runtime_login_art(graph)
    seed_runtime_fonts(graph)
    if config["characters"]:
        from closure_player_roots import record_runtime_player_catalogs

        record_character_select_metadata(graph)
        record_runtime_player_catalogs(graph)
    maps = config["maps"]
    if maps:
        seed_world_ui_assets(graph)
        record_world_class_shields(graph, config["characters"])
        record_world_ui_metadata(graph)
        record_runtime_terrain_and_spell_metadata(graph)
        record_runtime_music_catalogs(graph)
        record_runtime_lighting(graph)
        seed_runtime_sky(graph)
    if maps == "all" and not graph.receipt_audit:
        maps = [
            {
                "id": number(row, "ID"),
                "directory": row["Directory"],
                "tiles": "all",
                "wdt_fdid": number(row, "WdtFileDataID"),
            }
            for row in catalogs.rows("Map")
            if row.get("Directory")
        ]
    if graph.receipt_audit:
        from closure_root_products import seed_map_roots, source_catalog

        tiles = seed_map_roots(graph, config)
    else:
        tiles = seed_terrain(graph, {"maps": maps})
        seed_skyboxes(graph, catalogs, {map_spec["id"] for map_spec in maps})
    seed_loading_art(graph, graph.seeds.get("map_sources", maps))
    characters, player_displays = seed_characters(graph, catalogs, config["characters"])
    with readonly(world_path) as db:
        if config["npc_displays"] == "all":
            spawns = [
                dict(row)
                for row in db.execute(
                    "SELECT guid,id1,id2,id3,modelid,position_x,position_y FROM content_creature ORDER BY guid"
                )
            ]
            npc_ids = sorted(
                (
                    {
                        row[0]
                        for row in db.execute(
                            "SELECT CreatureDisplayID FROM content_creature_template_model"
                        )
                    }
                    | {row["modelid"] for row in spawns}
                )
                - {0}
            )
        else:
            spawns, npc_ids = npc_displays(db, tiles)
        items = config["items"]
        if items == "all":
            items = [row[0] for row in db.execute("SELECT ID FROM content_item ORDER BY ID")]
            if graph.receipt_audit:
                # Server content_policy.project_retail_items and
                # skyborne_data.project_items publish separate source projections.
                items = [
                    {"id": row[0], "definition_source": "Retail", "inventory_type": row[1]}
                    for row in db.execute("SELECT ID,InventoryType FROM content_item ORDER BY ID")
                ] + [
                    {"id": row[0], "definition_source": "Forever70205", "inventory_type": row[1]}
                    for row in db.execute("SELECT ID,InventoryType FROM skyborne_content_item ORDER BY ID")
                ]
        elif items == "starting":
            item_sources = set()
            for character in characters:
                if "class" not in character:
                    graph.issue(
                        "missing_starting_item_class",
                        f"starting items for race {character.get('race')}: class selection is required",
                        character.get("race"),
                    )
                    continue
                item_sources.update(
                    starting_items(graph, catalogs, db, character)
                )
            items = [
                {"id": item, "definition_source": source}
                for item, source in sorted(item_sources)
            ]
            if not graph.receipt_audit:
                graph.issue(
                    "world_loadout_source_identity",
                    "RawByteGraph does not authenticate the selected world loadout rows",
                )
                graph.issue(
                    "world_item_display_source_identity",
                    "RawByteGraph does not validate ItemModifiedAppearance/ItemAppearance source-table receipts; display traversal is candidate-only",
                )
        spells = config["spells"]
        if spells == "all":
            spells = [
                row[0] for row in db.execute("SELECT ID FROM spell_name ORDER BY ID")
            ]
            graph.issue(
                "spell_reachability_superset",
                "all spell_name rows, not a pruned server-reachable set",
            )
        elif spells == "spellbook":
            if any((c["race"], c["class"]) != (1, 1) for c in characters):
                raise ValueError(
                    "bounded spellbook selector is Human Warrior only; use explicit spells or all"
                )
            spells = sorted(
                {
                    spell
                    for character in characters
                    for spell in human_warrior_spellbook(db, character["level"])
                }
            )
        seed_items(graph, catalogs, db, items)
        if graph.receipt_audit:
            with source_catalog(graph, "wow") as runtime_catalogs:
                game_objects = seed_game_objects(
                    graph, runtime_catalogs, db, config["game_objects"], tiles
                )
        else:
            game_objects = seed_game_objects(
                graph, catalogs, db, config["game_objects"], tiles
            )
        selected = {
            "spawns": spawns,
            "displays": npc_ids,
            "game_objects": game_objects,
            "items": items,
            "spells": spells,
        }
        if config["items"] == "starting":
            selected["starting_loadouts"] = graph.seeds.pop("starting_loadout_rows", [])
        graph.seeds["world_selection"] = selected
        graph.seeds["world_selection_sha256"] = hashlib.sha256(
            json.dumps(selected, sort_keys=True).encode()
        ).hexdigest()
    seed_displays(graph, catalogs, sorted(player_displays | set(npc_ids)))
    seed_npc_appearance(graph, npc_ids)
    if graph.receipt_audit:
        with source_catalog(graph, "wow") as runtime_catalogs:
            seed_spell_roots(graph, runtime_catalogs, spells, config["spells"] == "all")
    else:
        seed_spell_roots(graph, catalogs, spells, config["spells"] == "all")


def seed_spell_roots(graph, catalogs, spells, include_visuals):
    seed_icons(graph, catalogs, spells)
    if include_visuals:
        from closure_spell_seeds import seed_spell_visuals

        seed_spell_visuals(graph, catalogs, spells)
