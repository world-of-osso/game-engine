"""Forever-only NPC joins. Retail display IDs never enter the overlay."""

import csv
import sqlite3
import struct
from collections import defaultdict
from contextlib import closing

from db2_source import open_csv
from npc_bake import has_exclusive_hd_bake
from server_db2 import db2_casc

try:
    from scripts import import_npc_appearance
except ModuleNotFoundError:
    import import_npc_appearance


TABLES = {
    "CreatureDisplayInfoExtra": 1264997,
    "CreatureDisplayInfoOption": 3692043,
    "CreatureDisplayInfoGeosetData": 1720141,
    "NPCModelItemSlotDisplayInfo": 1340661,
    "ItemDisplayInfo": 1266429,
    "ItemDisplayInfoMaterialRes": 1280614,
    "ModelFileData": 1337833,
    "ComponentModelFileData": 1349053,
    "ComponentTextureFileData": 1278239,
    "HelmetGeosetData": 2821752,
}


def encrypted_record_ids(raw, *, available_keys):
    """Read cleartext ID metadata for sections with unavailable TACT keys.

    WDC5 stores one counted ID list per keyed section after palette/common data;
    see wowless tools/db2.lua (encpos). These IDs identify omissions only.
    """
    fields = struct.unpack_from("<I", raw, 176)[0]
    common, palette, sections = struct.unpack_from("<3I", raw, 192)
    position = 204 + sections * 40 + fields * 28 + common + palette
    dropped = []
    for index in range(sections):
        key = struct.unpack_from("<Q", raw, 204 + index * 40)[0]
        if not key:
            continue
        ids_count = struct.unpack_from("<I", raw, position)[0]
        position += 4
        ids = struct.unpack_from(f"<{ids_count}I", raw, position)
        position += ids_count * 4
        if db2_casc.key_is_unavailable(key, available_keys):
            dropped.extend(ids)
    return sorted(set(dropped))


def index_rows(tables, name, column):
    return {int(row[column]): row for row in tables.get(name, [])}


def group_rows(tables, name, column):
    groups = defaultdict(list)
    for row in tables.get(name, []):
        groups[int(row[column])].append(row)
    return groups


def collect_material_assets(resources, texture_rows):
    missing = {
        resource
        for resource in resources - {0}
        if not any(int(row["FileDataID"]) for row in texture_rows.get(resource, []))
    }
    if missing:
        raise ValueError(
            f"missing TextureFileData material resources {sorted(missing)}"
        )
    return {
        (int(row["FileDataID"]), "blp")
        for resource in resources - {0}
        for row in texture_rows.get(resource, [])
        if int(row["FileDataID"])
    }


def collect_choice_assets(tables, choices, texture_rows):
    elements = [
        row
        for row in tables.get("ChrCustomizationElement", [])
        if int(row["ChrCustomizationChoiceID"]) in choices
    ]
    materials = {int(row["ChrCustomizationMaterialID"]) for row in elements} - {0}
    collections = {int(row["ChrCustomizationSkinnedModelID"]) for row in elements} - {0}
    resources = {
        int(row["MaterialResourcesID"])
        for row in tables.get("ChrCustomizationMaterial", [])
        if int(row["ID"]) in materials
    }
    assets = collect_material_assets(resources, texture_rows)
    assets.update(
        (int(row["CollectionsFileDataID"]), "m2")
        for row in tables.get("ChrCustomizationSkinnedModel", [])
        if int(row["ID"]) in collections and int(row["CollectionsFileDataID"])
    )
    return assets


def collect_item_assets(item_ids, tables, texture_rows, include_components=True):
    items = index_rows(tables, "ItemDisplayInfo", "ID")
    missing = item_ids - items.keys()
    if missing:
        raise ValueError(f"missing ItemDisplayInfo {sorted(missing)}")
    models, resources = set(), set()
    for item in item_ids:
        for column, value in items[item].items():
            if column.startswith("ModelResourcesID_"):
                models.add(int(value))
            elif column.startswith("ModelMaterialResourcesID_"):
                resources.add(int(value))
    if include_components:
        resources.update(
            int(row["MaterialResourcesID"])
            for row in tables.get("ItemDisplayInfoMaterialRes", [])
            if int(row["ItemDisplayInfoID"]) in item_ids
        )
    model_rows = group_rows(tables, "ModelFileData", "ModelResourcesID")
    missing = {
        model
        for model in models - {0}
        if not any(int(row["FileDataID"]) for row in model_rows.get(model, []))
    }
    if missing:
        raise ValueError(f"missing ModelFileData model resources {sorted(missing)}")
    assets = collect_material_assets(resources, texture_rows)
    assets.update(
        (int(row["FileDataID"]), "m2")
        for model in models - {0}
        for row in model_rows[model]
        if int(row["FileDataID"])
    )
    return assets


def require_body_model(display, models):
    model_id = int(display["ModelID"])
    model = models.get(model_id)
    if model is None or not int(model["FileDataID"]):
        raise ValueError(f"missing CreatureModelData ModelID {model_id}")
    return model


def select_body_material(values, model_fdid, model_paths):
    return import_npc_appearance.select_material(values, model_paths.get(model_fdid))


def collect_baked_asset(extra, model_fdid, model_paths, textures):
    values = tuple(
        int(extra[name])
        for name in (
            "ID",
            "DisplayRaceID",
            "DisplaySexID",
            "DisplayClassID",
            "Flags",
            "BakeMaterialResourcesID",
            "HDBakeMaterialResourcesID",
        )
    )
    material = select_body_material(values, model_fdid, model_paths)
    if not material:
        return set()
    fdids = {
        int(row["FileDataID"])
        for row in textures.get(material, [])
        if int(row["UsageType"]) == 0
    }
    if len(fdids) != 1 or not all(fdids):
        raise ValueError(
            f"unresolved/ambiguous baked material {material}: {sorted(fdids)}"
        )
    return {(next(iter(fdids)), "blp")}


def npc_asset_roots(tables, requested, retail_ids, model_paths):
    displays = index_rows(tables, "CreatureDisplayInfo", "ID")
    models = index_rows(tables, "CreatureModelData", "ID")
    extras = index_rows(tables, "CreatureDisplayInfoExtra", "ID")
    options = group_rows(
        tables, "CreatureDisplayInfoOption", "CreatureDisplayInfoExtraID"
    )
    items = group_rows(tables, "NPCModelItemSlotDisplayInfo", "NpcModelID")
    textures = group_rows(tables, "TextureFileData", "MaterialResourcesID")
    assets, failures = {}, {}
    for display_id in sorted(requested - retail_ids):
        roots, errors = set(), []
        row = displays.get(display_id)
        if row is None:
            failures[display_id] = ["missing readable CreatureDisplayInfo"]
            continue
        try:
            model = require_body_model(row, models)
        except ValueError as error:
            failures[display_id] = [str(error)]
            continue
        fdid = int(model["FileDataID"])
        roots.add((fdid, "m2"))
        roots.update(
            (int(value), "blp")
            for key, value in row.items()
            if key.startswith("TextureVariationFileDataID_") and int(value)
        )
        extra_id = int(row["ExtendedDisplayInfoID"])
        if extra_id:
            baked_assets = set()
            extra = extras.get(extra_id)
            if extra is None:
                errors.append(f"missing CreatureDisplayInfoExtra {extra_id}")
            else:
                try:
                    baked_assets = collect_baked_asset(
                        extra, fdid, model_paths, textures
                    )
                    roots.update(baked_assets)
                except (ValueError, KeyError) as error:
                    errors.append(str(error))
            choices = {
                int(option["ChrCustomizationChoiceID"])
                for option in options.get(extra_id, [])
            }
            try:
                roots.update(collect_choice_assets(tables, choices, textures))
            except ValueError as error:
                errors.append(str(error))
            item_ids = {
                int(item["ItemDisplayInfoID"])
                for item in items.get(extra_id, [])
                if int(item["ItemSlot"]) != 11
            }
            for item_id in sorted(item_ids):
                try:
                    roots.update(
                        collect_item_assets(
                            {item_id},
                            tables,
                            textures,
                            include_components=not baked_assets,
                        )
                    )
                except ValueError as error:
                    errors.append(str(error))
            for table in (
                "CreatureDisplayInfoOption",
                "CreatureDisplayInfoGeosetData",
                "NPCModelItemSlotDisplayInfo",
            ):
                if table not in tables:
                    errors.append(f"missing {table}")
        assets[display_id] = roots
        if errors:
            failures[display_id] = errors
    return assets, failures


GEAR_KEYS = {
    "ItemDisplayInfo": "ID",
    "ItemDisplayInfoMaterialRes": "ItemDisplayInfoID",
    "ModelFileData": "ModelResourcesID",
    "TextureFileData": "MaterialResourcesID",
}


def overlay_gear_tables(forever, retail):
    merged = dict(forever)
    retail_displays = {int(row["ID"]) for row in retail.get("ItemDisplayInfo", [])}
    for table, key in GEAR_KEYS.items():
        base = retail.get(table, [])
        blocked = {int(row[key]) for row in base}
        if table == "ItemDisplayInfoMaterialRes":
            blocked = retail_displays
        merged[table] = base + [
            row for row in forever.get(table, []) if int(row[key]) not in blocked
        ]
    return merged


def read_body_paths(data, needed):
    if not needed:
        return {}
    with (data / "community-listfile.csv").open(newline="") as handle:
        return {
            int(fdid): path
            for fdid, path in csv.reader(handle, delimiter=";")
            if int(fdid) in needed and path
        }


def unnamed_hd_bake_roots(data, tables):
    extra_ids = {
        int(row["ID"])
        for row in tables["CreatureDisplayInfoExtra"]
        if has_exclusive_hd_bake(
            int(row["BakeMaterialResourcesID"]), int(row["HDBakeMaterialResourcesID"])
        )
    } - {0}
    model_ids = {
        int(row["ModelID"])
        for row in tables["CreatureDisplayInfo"]
        if int(row["ExtendedDisplayInfoID"]) in extra_ids
    }
    fdids = {
        int(row["FileDataID"])
        for row in tables["CreatureModelData"]
        if int(row["ID"]) in model_ids
    } - {0}
    return fdids - read_body_paths(data, fdids).keys()


def read_npc_import_inputs(data, requested, tables):
    with open_csv(data / "db2/active/CreatureDisplayInfo.csv") as handle:
        retail_ids = {int(row["ID"]) for row in csv.DictReader(handle)}
    paths = read_body_paths(
        data, {int(row["FileDataID"]) for row in tables["CreatureModelData"]}
    )
    retail_gear = {}
    for table in GEAR_KEYS:
        with open_csv(data / 'db2/active' / f"{table}.csv") as handle:
            retail_gear[table] = list(csv.DictReader(handle))
    merged = overlay_gear_tables(tables, retail_gear)
    roots, errors = npc_asset_roots(merged, requested, retail_ids, paths)
    return roots, errors, retail_ids, paths


def publish_display_rows(data, tables, requested, retail_ids):
    """Add Forever-only rows to the native catalog; existing Retail rows stay byte-for-byte."""
    displays = index_rows(tables, "CreatureDisplayInfo", "ID")
    models = index_rows(tables, "CreatureModelData", "ID")
    entries = []
    for display in sorted(requested - retail_ids):
        row = displays.get(display)
        model = models.get(int(row["ModelID"])) if row else None
        if model is None or not int(model["FileDataID"]):
            continue
        scale = round(
            float(row["CreatureModelScale"]) * float(model["ModelScale"]) * 1000
        )
        skins = [int(row.get(f"TextureVariationFileDataID_{i}", 0)) for i in range(3)]
        entries.append((display, int(model["FileDataID"]), *skins, scale))
    path = data / "cache/creature_display.sqlite"
    with (
        closing(
            sqlite3.connect(path.resolve().as_uri() + "?mode=rw", uri=True)
        ) as connection,
        connection,
    ):
        connection.executemany(
            "INSERT OR IGNORE INTO creature_displays VALUES (?, ?, ?, ?, ?, ?)", entries
        )
    return len(entries)


def npc_appearance_rows(tables, selected, model_paths):
    displays = index_rows(tables, "CreatureDisplayInfo", "ID")
    models = index_rows(tables, "CreatureModelData", "ID")
    extras = {
        int(row["ID"]): (
            tuple(
                int(row[name])
                for name in (
                    "ID",
                    "DisplayRaceID",
                    "DisplaySexID",
                    "DisplayClassID",
                    "Flags",
                    "BakeMaterialResourcesID",
                    "HDBakeMaterialResourcesID",
                )
            ),
            None,
        )
        for row in tables.get("CreatureDisplayInfoExtra", [])
    }
    options = {
        index: (
            (
                int(row["ChrCustomizationOptionID"]),
                int(row["ChrCustomizationChoiceID"]),
            ),
            int(row["CreatureDisplayInfoExtraID"]),
        )
        for index, row in enumerate(tables.get("CreatureDisplayInfoOption", []))
    }
    geosets = {
        index: (
            (int(row["GeosetIndex"]), int(row["GeosetValue"])),
            int(row["CreatureDisplayInfoID"]),
        )
        for index, row in enumerate(tables.get("CreatureDisplayInfoGeosetData", []))
    }
    chosen = {
        display: int(displays[display]["ExtendedDisplayInfoID"]) for display in selected
    }
    body_materials = {}
    for display, extra in chosen.items():
        try:
            model = require_body_model(displays[display], models)
        except ValueError as error:
            raise ValueError(f"display {display}: {error}") from error
        if extra:
            body_materials[display] = select_body_material(
                extras[extra][0], int(model["FileDataID"]), model_paths
            )
    materials = set(body_materials.values())
    textures = {}
    for row in tables.get("TextureFileData", []):
        material, fdid = int(row["MaterialResourcesID"]), int(row["FileDataID"])
        if material not in materials or int(row["UsageType"]) != 0:
            continue
        if material in textures and textures[material] != fdid:
            raise ValueError(f"ambiguous baked material {material}")
        textures[material] = fdid
    return import_npc_appearance.join_appearance_materials(
        chosen, extras, options, geosets, body_materials, textures
    )


def publish_appearance_rows(data, rows):
    path = data / "cache/npc_appearance.sqlite"
    with (
        closing(
            sqlite3.connect(path.resolve().as_uri() + "?mode=rw", uri=True)
        ) as connection,
        connection,
    ):
        existing = {
            row[0]
            for row in connection.execute("SELECT display_id FROM display_coverage")
        }
        for table, values in zip(
            ("appearances", "choices", "geosets", "display_coverage"), rows, strict=True
        ):
            new_rows = [row for row in values if row[0] not in existing]
            if new_rows:
                placeholders = ",".join("?" for _ in new_rows[0])
                connection.executemany(
                    f"INSERT INTO {table} VALUES ({placeholders})", new_rows
                )


def summarize_asset_closures(roots_by_display, graph, visited, failed):
    report = {}
    for display, roots in roots_by_display.items():
        closure, pending = set(), set(roots)
        while pending:
            asset = pending.pop()
            if asset in closure:
                continue
            closure.add(asset)
            pending.update(graph.get(asset, set()) - closure)
        missing = (closure - visited) | (closure & failed)
        report[display] = {
            "resolved": len(closure - missing),
            "failed": len(missing),
            "assets": sorted(f"{fdid}.{ext}" for fdid, ext in closure),
            "missing": sorted(f"{fdid}.{ext}" for fdid, ext in missing),
        }
    return report
