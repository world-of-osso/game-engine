"""Native zone-music roots from selected ADT area IDs and generated catalogs."""

from collections import defaultdict
import csv
import struct

from db2_source import open_csv

EXTENSIONS = ("flac", "mp3", "ogg", "wav")


def rows(path, opener):
    with opener(path) as stream:
        yield from csv.DictReader(stream)


def generated_csv(path):
    return path.open(encoding='utf-8-sig', newline='')


def root_area(parents, area):
    # Same bounded walk as core/area_zone_data.rs::root_area.
    for _ in range(16):
        if area not in parents:
            break
        area = parents[area]
    return area


class ZoneMusic:
    def __init__(self, graph):
        self.graph = graph
        self.parents = {}
        self.tracks = defaultdict(dict)
        self.paths = {}
        self.load()

    def load(self):
        area, music, ambient = (self.graph.data / name for name in (
            "AreaTable.csv", "music_zone_links.csv", "music_manifest.csv",
        ))
        # Missing files are diagnosed by record_runtime_music_catalogs.
        # Raw parser fixtures can also expand ADTs without any catalog config.
        if not all(path.is_file() for path in (area, music, ambient)):
            return
        if self.graph.receipt_audit and not self.graph.verify_metadata(area, 'AreaTable', product='wow'):
            return
        try:
            self.parents = {
                int(row["ID"]): int(row["ParentAreaID"])
                for row in rows(area, open_csv) if int(row["ParentAreaID"])
            }
        except (OSError, ValueError, KeyError, AttributeError, TypeError) as error:
            self.graph.issue('metadata_receipt_mismatch', f'AreaTable.csv: {error}')
            return
        for row in rows(music, generated_csv):
            if row["extracted"] == "1":
                self.add_track(int(row["area_id"]), row, "music")
        for row in rows(ambient, generated_csv):
            if row["extracted"] != "1" or "ambient" not in row["wow_path"].lower():
                continue
            for area_id in row["area_ids"].split("|"):
                if area_id.isdigit():
                    self.add_track(int(area_id), row, "ambient")

    def add_track(self, zone, row, channel):
        fdid = int(row["fdid"])
        # Native removes ambient indices from the zone-music catalog.
        existing = self.tracks[zone].get(fdid)
        if existing is None or channel == "ambient":
            self.tracks[zone][fdid] = (row["ext"], channel)

    def track_path(self, fdid, ext):
        if fdid not in self.paths:
            # Native scans sound/music first, then music, each sorted by filename.
            for base in ("sound/music", "music"):
                candidates = [f"{base}/{fdid}.{suffix}" for suffix in EXTENSIONS]
                actual = next((p for p in candidates if (self.graph.data / p).is_file()), None)
                if actual:
                    self.paths[fdid] = actual
                    break
            else:
                # A generated extracted=1 row requires the named local payload even
                # when native discover_tracks silently omits an absent file.
                if ext not in EXTENSIONS:
                    raise ValueError(f"invalid local music extension for {fdid}: {ext!r}")
                self.paths[fdid] = f"music/{fdid}.{ext}"
        return self.paths[fdid]

    def expand(self, fdid, stream):
        areas = {struct.unpack_from("<I", payload, 0x34)[0]
                 for tag, payload in stream if tag == "MCNK" and len(payload) >= 128}
        for zone in sorted({root_area(self.parents, area) for area in areas}):
            for track, (ext, channel) in sorted(self.tracks.get(zone, {}).items()):
                path = self.track_path(track, ext)
                kind = path.rsplit(".", 1)[-1]
                if kind == "flac":
                    kind = "audio"
                    self.graph.issue("unsupported_music_format", path, track)
                reason = f"ADT root zone {zone} {channel}"
                if self.graph.receipt_audit:
                    self.graph.add(track, kind, reason, fdid, product="wow", exact_path=path)
                else:
                    self.graph.add_flat(track, kind, reason, fdid, exact_path=path)
