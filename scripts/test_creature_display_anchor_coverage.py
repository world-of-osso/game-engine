#!/usr/bin/env python3
"""Verify world-spawn creature anchors against the imported Retail/Forever cache."""

from __future__ import annotations

import argparse
import csv
import math
import sqlite3
import struct
from pathlib import Path

from db2_source import open_selected_csv

# VERIFIED: These are the only spawned IDs absent from Retail 12.1.5.70448 and Forever
# 1.60.1.70205 DB2 exports; the lead excludes this exact set as a separate Wrath content gap.
# The coverage check requires the actual missing set to equal this list exactly.
WRATH_ONLY_DISPLAY_IDS = frozenset(
    {
        16051, 16866, 17012, 17346, 17535, 17625, 18035, 18147, 18287, 18404,
        18515, 18736, 19286, 19338, 19716, 19717, 19730, 20076, 20770, 20918,
        20964, 21087, 21360, 21691, 22106, 22748, 23033, 23148, 23504, 23514,
        23646, 24446, 24472, 24922, 24923, 25030, 25452, 25572, 25579, 25662,
        26101, 26198, 26223, 26273, 26363, 26590, 26762, 27029, 27074, 27726,
        27861, 27905, 27973, 27983, 28283, 28827, 29438, 30521, 30996, 31658,
    }
)


def read_table(path: Path) -> dict[int, dict[str, str]]:
    with open_selected_csv(path) as source:
        return {int(row["ID"]): row for row in csv.DictReader(source)}


def spawned_displays(world_db: Path) -> tuple[set[int], set[tuple[int, int, int]]]:
    uri = world_db.resolve().as_uri() + "?mode=ro"
    with sqlite3.connect(uri, uri=True) as connection:
        rows = connection.execute(
            """
            WITH spawned_entries(entry, map) AS (
                SELECT id1, map FROM creature WHERE id1 > 0 AND spawnMask > 0
                UNION
                SELECT id2, map FROM creature WHERE id2 > 0 AND spawnMask > 0
                UNION
                SELECT id3, map FROM creature WHERE id3 > 0 AND spawnMask > 0
            )
            SELECT DISTINCT model.CreatureDisplayID, model.CreatureID, spawned_entries.map
            FROM spawned_entries
            JOIN creature_template_model AS model
              ON model.CreatureID = spawned_entries.entry
            WHERE model.CreatureDisplayID > 0 AND model.Probability > 0
            """
        )
        triples = {(int(display), int(entry), int(map_id)) for display, entry, map_id in rows}
    return {display for display, _, _ in triples}, triples


def round_milli(value: float) -> int:
    scaled = value * 1000.0
    return math.floor(scaled + 0.5) if scaled >= 0.0 else math.ceil(scaled - 0.5)


def positive_scale_milli(value: str, label: str) -> int:
    scale = float(value)
    if not math.isfinite(scale):
        raise ValueError(f"{label} is non-finite: {value!r}")
    return round_milli(scale if scale > 0.0 else 1.0)


def float32(value: float) -> float:
    return struct.unpack("<f", struct.pack("<f", value))[0]


def expected_box_height(model: dict[str, str]) -> float | None:
    bounds = [float32(float(model[f"GeoBox_{index}"])) for index in range(6)]
    if not all(math.isfinite(bound) for bound in bounds):
        raise AssertionError(f"model {model['ID']} has a non-finite GeoBox value")
    if any(bounds[i] > bounds[i + 3] for i in range(3)):
        return None
    height = float32(bounds[5] - bounds[2])
    return height if height >= 2**-22 else None


def verify(args: argparse.Namespace) -> None:
    retail_dir = args.data_dir / "db2/active"
    forever_dir = args.data_dir / "db2/1.60.1.70205"
    retail_displays = read_table(retail_dir / "CreatureDisplayInfo.csv")
    retail_models = read_table(retail_dir / "CreatureModelData.csv")
    forever_displays = read_table(forever_dir / "CreatureDisplayInfo.csv")
    forever_models = read_table(forever_dir / "CreatureModelData.csv")
    display_ids, spawn_triples = spawned_displays(args.world_db)

    missing_sources = display_ids - set(retail_displays) - set(forever_displays)
    if missing_sources != WRATH_ONLY_DISPLAY_IDS:
        added = sorted(missing_sources - WRATH_ONLY_DISPLAY_IDS)
        resolved = sorted(WRATH_ONLY_DISPLAY_IDS - missing_sources)
        raise AssertionError(
            f"spawned display source gaps differ from the documented Wrath set; "
            f"new={added}, no longer missing={resolved}"
        )

    cache_uri = args.cache.resolve().as_uri() + "?mode=ro"
    cache_displays: dict[int, tuple[int, int, float | None, str]] = {}
    with sqlite3.connect(cache_uri, uri=True) as cache:
        rows = cache.execute(
            "SELECT display_id, model_fdid, scale_milli, model_box_height, source_product "
            "FROM creature_displays"
        )
        cache_displays = {
            int(display_id): (
                int(model_fdid),
                int(scale_milli),
                height,
                str(source_product),
            )
            for display_id, model_fdid, scale_milli, height, source_product in rows
        }

    unresolved = display_ids - set(cache_displays)
    if unresolved != WRATH_ONLY_DISPLAY_IDS:
        added = sorted(unresolved - WRATH_ONLY_DISPLAY_IDS)
        resolved = sorted(WRATH_ONLY_DISPLAY_IDS - unresolved)
        raise AssertionError(
            f"cache misses differ from the documented Wrath set; "
            f"new={added}, no longer missing={resolved}"
        )

    extremes: list[tuple[int, int, int, float, float, float]] = []
    for display_id in sorted(display_ids - WRATH_ONLY_DISPLAY_IDS):
        displays, models = (
            (retail_displays, retail_models)
            if display_id in retail_displays
            else (forever_displays, forever_models)
        )
        display = displays[display_id]
        model_id = int(display["ModelID"])
        model = models.get(model_id)
        if model is None:
            raise AssertionError(f"display {display_id} references missing model row {model_id}")
        file_data_id = int(model["FileDataID"])
        if file_data_id == 0:
            raise AssertionError(f"display {display_id} model {model_id} has no FileDataID")
        height = expected_box_height(model)
        model_scale = positive_scale_milli(model["ModelScale"], f"model {model_id} ModelScale")
        display_scale = positive_scale_milli(
            display["CreatureModelScale"], f"display {display_id} CreatureModelScale"
        )
        expected_scale = (display_scale * model_scale + 500) // 1000
        expected_product = "wow" if display_id in retail_displays else "wow_classic_beta"
        cached = cache_displays[display_id]
        expected = (file_data_id, expected_scale, height, expected_product)
        if cached != expected:
            raise AssertionError(
                f"display {display_id} cache has {cached}; DB2 requires {expected}"
            )
        if height is not None and height >= 100.0:
            scale = expected_scale / 1000.0
            extremes.append((display_id, model_id, file_data_id, height, scale, height * scale))

    gaps = sorted(
        triple for triple in spawn_triples if triple[0] in WRATH_ONLY_DISPLAY_IDS
    )
    if args.gap_report:
        args.gap_report.parent.mkdir(parents=True, exist_ok=True)
        content = "display_id\ttemplate_entry\tmap\n" + "".join(
            f"{display_id}\t{entry}\t{map_id}\n" for display_id, entry, map_id in gaps
        )
        args.gap_report.write_text(content, encoding="utf-8")

    print(
        f"COVERAGE PASS: {len(display_ids) - len(WRATH_ONLY_DISPLAY_IDS)} spawned displays "
        f"have matching model FDID, combined scale, and GeoBox height in the imported cache."
    )
    print(
        f"DOCUMENTED GAP: {len(WRATH_ONLY_DISPLAY_IDS)} Wrath-only display IDs; "
        f"{len(gaps)} (display_id, template_entry, map) spawn tuples."
    )
    if args.gap_report:
        print(f"GAP REPORT: {args.gap_report}")
    print("Extreme GeoBox audit rows (height >= 100 model units; no clamp applied):")
    for row in sorted(extremes, key=lambda item: item[3], reverse=True):
        display_id, model_id, file_data_id, height, scale, scaled_height = row
        print(
            f"{display_id}\t{model_id}\t{file_data_id}\t{height:.9g}\t"
            f"{scale:.6g}\t{scaled_height:.9g}"
        )
    if not extremes:
        print("none")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-dir", type=Path, default=Path("data"))
    parser.add_argument("--world-db", type=Path, required=True)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--gap-report", type=Path)
    verify(parser.parse_args())


if __name__ == "__main__":
    main()
