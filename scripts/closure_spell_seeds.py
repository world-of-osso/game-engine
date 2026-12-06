"""Spell visual asset joins matching godot/core/src/spell_visual.rs.

Enumerate every authored variant for the selected spells, not one conditional
cast. Unsupported kit effects remain explicit unresolved edges.
"""

import json
import os
from pathlib import Path, PurePosixPath
import subprocess
import tempfile

from closure_seeds import add_spell_icon, authored_model_kind


def value(row, key):
    return int(row.get(key) or 0)


def seed_sound_kits(graph, catalogs, kits):
    found = set()
    spell_entries = []
    for row in catalogs.rows("SoundKitEntry"):
        kit = value(row, "SoundKitID")
        if kit not in kits:
            continue
        found.add(kit)
        fdid = value(row, "FileDataID")
        if not fdid:
            continue
        if graph.receipt_audit:
            spell_entries.append((fdid, kit, row['ID']))
            continue
        kind = PurePosixPath(graph.paths.get(fdid, "")).suffix.lstrip(".")
        numeric_audio = graph.data / f"sounds/{fdid}.audio"
        if kind not in {"ogg", "mp3", "wav"}:
            kind = identify_local_sound(numeric_audio)
            if kind is None:
                graph.issue(
                    "unknown_sound_file_type", f"SoundKit {kit} file {fdid}", fdid
                )
                kind = "audio"
            else:
                graph.resolve(
                    "sound_file_type",
                    fdid,
                    "resolved",
                    f"local extracted header identifies {kind}; no listfile extension invented",
                )
        alias = f"sounds/spells/{fdid}.ogg" if kind in {"ogg", "audio"} else None
        graph.add(fdid, kind, f"SoundKit {kit} entry {row['ID']}", alias=alias)
        if kind != "audio" and numeric_audio.is_file():
            graph.add(
                fdid,
                kind,
                f"SoundKit {kit} extracted header",
                alias=f"sounds/{fdid}.audio",
            )
    if spell_entries:
        seed_native_spell_sounds(graph, spell_entries)
    for kit in sorted(kits - found):
        graph.issue("missing_metadata_row", f"SoundKitEntry SoundKitID={kit}")


def seed_native_spell_sounds(graph, entries):
    # Keep the exact runtime path, including its historical .ogg suffix.
    paths = {fdid: graph.data / f"sounds/spells/{fdid}.ogg" for fdid, _, _ in entries}
    present = {fdid: path for fdid, path in paths.items() if path.is_file()}
    non_ogg = {fdid: path for fdid, path in present.items() if not has_ogg_header(path)}
    decoded = decode_native_spell_sounds(non_ogg)
    # Bind the production decode result to the actual receipt bytes, not just FDID.
    graph.native_spell_decodes.update({
        f"sounds/spells/{fdid}.ogg": result for fdid, result in decoded.items()
    })
    for fdid, kit, entry in entries:
        seed_native_spell_sound(graph, fdid, kit, entry, present, decoded)


def has_ogg_header(path):
    with path.open("rb") as sound:
        return sound.read(4) == b"OggS"


def decode_native_spell_sounds(paths):
    if not paths:
        return {}
    project = Path(os.environ.get("GAME_ENGINE_SPELL_DECODER_PROJECT", Path(__file__).resolve().parents[1] / "godot"))
    version = "4.7.2-pr123946-pr123546-pr123391-matlist-bonepose-present-audiobus"
    default = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "game-engine/godot" / version / f"godot-{version}"
    godot = os.environ.get("GODOT_BIN", str(default))
    with tempfile.TemporaryDirectory(prefix="spell-sound-decode-") as tmp:
        request = Path(tmp) / "paths.json"
        request.write_text(json.dumps({fdid: str(path.resolve()) for fdid, path in paths.items()}))
        command = [godot, "--headless", "--path", str(project), "--script",
                   "res://tests/probe_spell_sound_decode.gd", "--", str(request)]
        process = subprocess.run(command, text=True, capture_output=True, timeout=600)
    prefix = "SPELL_SOUND_DECODE "
    records = [line[len(prefix):] for line in process.stdout.splitlines() if line.startswith(prefix)]
    if process.returncode or len(records) != 1:
        raise RuntimeError(f"Native spell decode failed ({process.returncode}): {process.stdout}\n{process.stderr}")
    results = {int(fdid): result for fdid, result in json.loads(records[0]).items()}
    if results.keys() != paths.keys():
        raise RuntimeError("Native spell decode response does not match requested FDIDs")
    return results


def seed_native_spell_sound(graph, fdid, kit, entry, present, decoded):
    relative = f"sounds/spells/{fdid}.ogg"
    declared = PurePosixPath(graph.paths.get(fdid, "")).suffix.lstrip(".")
    reason = f"SoundKit {kit} file {fdid}"
    if fdid in present:
        if fdid in decoded and decoded[fdid] is None:
            graph.issue("unsupported_spell_sound_format", f"{reason}: native spell decoder rejected bytes", fdid)
        else:
            kind = decoded[fdid][0] if fdid in decoded else "ogg"
            if declared != kind:
                graph.resolve("sound_file_type", fdid, "resolved", f"native spell path {relative}: {kind} bytes")
    elif declared == "wav":
        graph.issue("unsupported_spell_sound_format", f"{reason}: listfile declares wav; native spell decoder supports Ogg and MP3", fdid)
    elif declared not in {"ogg", "mp3"}:
        graph.issue("unknown_sound_file_type", reason, fdid)
    graph.add_flat(fdid, "ogg", f"SoundKit {kit} entry {entry}", exact_path=relative)


def identify_local_sound(path):
    if not path.is_file():
        return None
    with path.open("rb") as stream:
        header = stream.read(12)
    if header.startswith(b"OggS"):
        return "ogg"
    if header.startswith(b"ID3"):
        return "mp3"
    if header[:4] == b"RIFF" and header[8:12] == b"WAVE":
        return "wav"
    if len(header) >= 4 and header[0] == 0xFF and header[1] & 0xE0 == 0xE0:
        # MPEG audio frame: reject reserved version/layer/rate/sample-rate bits.
        if (
            header[1] & 0x18 != 0x08
            and header[1] & 0x06
            and header[2] >> 4 not in {0, 15}
            and header[2] & 0x0C != 0x0C
        ):
            return "mp3"
    return None


def expand_kit_ids(catalogs, kits):
    rows = catalogs.index("SpellVisualKit")
    pending = list(kits)
    while pending:
        kit = pending.pop()
        other = value(rows.get(kit, {}), "FallbackSpellVisualKitID")
        if other and other not in kits:
            kits.add(other)
            pending.append(other)
    return kits


def seed_spell_visuals(graph, catalogs, spells):
    wanted = set(spells)
    visuals = set()
    for row in catalogs.rows("SpellMisc"):
        spell = value(row, "SpellID")
        if spell in wanted:
            for field in ["SpellIconFileDataID", "ActiveIconFileDataID"]:
                add_spell_icon(
                    graph,
                    value(row, field),
                    f"spell {spell} difficulty {row.get('DifficultyID', '')} {field}",
                )
    for row in catalogs.rows("SpellXSpellVisual"):
        spell = value(row, "SpellID")
        if spell not in wanted:
            continue
        visuals.add(value(row, "SpellVisualID"))
        for field in ["SpellIconFileID", "ActiveIconFileID"]:
            add_spell_icon(graph, value(row, field), f"spell {spell} {field}")
    visuals.discard(0)
    kits = {
        value(row, "SpellVisualKitID")
        for row in catalogs.rows("SpellVisualEvent")
        if value(row, "SpellVisualID") in visuals
    } - {0}
    kits = expand_kit_ids(catalogs, kits)
    effects = set()
    sounds = set()
    attachments = catalogs.index("SpellVisualKitModelAttach")
    from closure_kit_effects import KitEffectReferences
    from collections import defaultdict

    attach_names = defaultdict(set)
    for row in attachments.values():
        attach_names[value(row, "ParentSpellVisualKitID")].add(
            value(row, "SpellVisualEffectNameID")
        )
    kit_rows = defaultdict(list)
    for row in catalogs.rows("SpellVisualKitEffect"):
        kit_rows[value(row, "ParentSpellVisualKitID")].append(row)
    references = KitEffectReferences(graph, catalogs, effects, sounds, kits)
    visited = set()
    while kits - visited:
        expand_kit_ids(catalogs, kits)
        for kit in sorted(kits - visited):
            visited.add(kit)
            effects.update(attach_names[kit])
            for row in kit_rows[kit]:
                kind, effect = value(row, "EffectType"), value(row, "Effect")
                references.seed(
                    kind, effect, f"kit {kit} effect type {kind} effect {effect}"
                )
    missiles = {
        value(row, "SpellVisualMissileSetID")
        for row in catalogs.rows("SpellVisual")
        if value(row, "ID") in visuals
    } - {0}
    for row in catalogs.rows("SpellVisualMissile"):
        if value(row, "SpellVisualMissileSetID") in missiles:
            effects.add(value(row, "SpellVisualEffectNameID"))
            sounds.add(value(row, "SoundEntriesID"))
    names = catalogs.index("SpellVisualEffectName")
    for effect in sorted(effects - {0}):
        row = names.get(effect)
        if row is None:
            graph.issue("missing_metadata_row", f"SpellVisualEffectName ID={effect}")
            continue
        model = value(row, "ModelFileDataID")
        if model > 0:
            reason = f"SpellVisualEffectName {effect} model"
            kind = authored_model_kind(graph, model, reason)
            if kind is not None:
                graph.add(model, kind, reason)
        elif model < 0:
            graph.issue(
                "unsupported_spell_procedural_model",
                f"SpellVisualEffectName {effect} model {model}",
            )
        graph.add(
            value(row, "TextureFileDataID"),
            "blp",
            f"SpellVisualEffectName {effect} texture",
        )
    seed_sound_kits(graph, catalogs, sounds - {0})
