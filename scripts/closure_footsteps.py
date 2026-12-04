"""Native Retail footstep roots for selected players and reached surfaces."""

from collections import defaultdict

from asset_closure import records, u32
from closure_seeds import Catalogs, number

TABLES = (
    "ChrRaceXChrModel", "ChrModel", "CreatureDisplayInfo", "CreatureModelData",
    "CreatureSoundData", "TerrainType", "FootstepTerrainLookup", "SoundKit",
    "SoundKitEntry", "GroundEffectTexture",
)
DEFAULT_TERRAIN_TYPE = 0


def wmo_surface(table):
    mats = list(records(table.get("MOMT", b""), 64))
    if not mats:
        return None
    # terrain/assets.rs::wmo_ground_type uses max_by_key (last wins ties).
    _, mat = max(enumerate(mats), key=lambda pair: (
        u32(pair[1], 32) != 0, pair[1][31] != 0, u32(pair[1], 12), pair[0],
    ))
    value = u32(mat, 32)
    return value if value <= 255 else None


class FootstepRoots:
    def __init__(self, graph, characters):
        self.graph = graph
        self.catalogs = Catalogs(graph, source=("db2/active", "wow"))
        self.ready = all((graph.data / "db2/active" / f"{table}.csv").is_file() for table in TABLES)
        self.files = defaultdict(list)
        self.parents_by_surface = {}
        self.audio_fdids = set()
        if not self.ready:
            # Runtime metadata seeding diagnoses missing required inputs.
            return
        self.selectors = self.player_selectors(characters)
        self.ground = self.catalogs.index("GroundEffectTexture")
        self.terrain = self.catalogs.index("TerrainType")
        self.lookup = {
            (number(row, "CreatureFootstepID"), number(row, "TerrainSoundID")): row
            for row in self.catalogs.rows("FootstepTerrainLookup")
            if number(row, "TerrainSoundID") >= 0
        }
        self.kits = self.catalogs.index("SoundKit")
        for row in self.catalogs.rows("SoundKitEntry"):
            if number(row, "Frequency"):
                self.files[number(row, "SoundKitID")].append(row)

    def player_selectors(self, characters):
        links = {(number(row, "ChrRacesID"), number(row, "Sex")): row
                 for row in self.catalogs.rows("ChrRaceXChrModel")}
        pairs = sorted(links) if characters == "all" else sorted({(row["race"], row["sex"]) for row in characters})
        models = self.catalogs.index("ChrModel")
        displays = self.catalogs.index("CreatureDisplayInfo")
        bodies = self.catalogs.index("CreatureModelData")
        voices = self.catalogs.index("CreatureSoundData")
        selectors = set()
        for race, sex in pairs:
            link = links.get((race, sex))
            model = models.get(number(link or {}, "ChrModelID"))
            display = displays.get(number(model or {}, "DisplayID"))
            if not link or not model or not display:
                self.graph.issue("missing_footstep_source", f"Retail footstep display race={race} sex={sex}")
                continue
            voice = number(display, "SoundID")
            if not voice:
                body = bodies.get(number(display, "ModelID"))
                if body is None:
                    self.graph.issue("missing_footstep_source", f"CreatureModelData ID={number(display, 'ModelID')}")
                    continue
                voice = number(body, "SoundID")
            if not voice:
                continue
            if voice not in voices:
                self.graph.issue("missing_footstep_source", f"CreatureSoundData ID={voice}")
                continue
            selector = number(voices[voice], "SoundFootstepID")
            if selector:
                selectors.add(selector)
        return selectors

    def effects(self, effects):
        # Native uses type 0 for an absent effect mapping.
        return {number(self.ground.get(effect, {}), "Sound") for effect in effects} | {DEFAULT_TERRAIN_TYPE}

    def kit_for(self, selector, surface, field):
        for terrain in (surface, DEFAULT_TERRAIN_TYPE):
            row = self.terrain.get(terrain)
            if row is None:
                continue
            lookup = self.lookup.get((selector, number(row, "SoundID")))
            kit = number(lookup or {}, field)
            if kit:
                return kit
        return None

    def expand(self, surfaces, parent):
        for surface in sorted(surfaces):
            if self.graph.receipt_audit:
                first = surface not in self.parents_by_surface
                self.record_surface_parent(surface, parent)
                if not first:
                    continue
                self.expand_surface(surface, None)
            else:
                self.expand_surface(surface, parent)

    def record_surface_parent(self, surface, parent):
        asset = self.graph.active_asset
        identity = (asset["requested_product"], asset["asset_build_key"], asset["type"])
        sources = self.parents_by_surface.setdefault(surface, defaultdict(set))
        sources[identity].add(parent)

    def surface_sources(self):
        return [
            {"terrain_type": surface, "sources": [
                {"product": product, "build_key": build, "type": kind, "fdids": sorted(fdids)}
                for (product, build, kind), fdids in sorted(sources.items())
            ]}
            for surface, sources in sorted(self.parents_by_surface.items())
        ]

    def expand_surface(self, surface, parent):
        for selector in sorted(self.selectors):
            for field, mode in (("SoundID", "dry"), ("SoundIDSplash", "splash")):
                kit = self.kit_for(selector, surface, field)
                if kit:
                    reason = f"footstep selector {selector} terrain {surface} {mode}"
                    self.add_kit(kit, reason, parent)

    def add_kit(self, kit, reason, parent):
        # Only factored diagnostics need the terrain join. Raw diagnostics still
        # attach to the actual parent and deduplicate by its original message.
        diagnostic_prefix = f"{reason} " if self.graph.receipt_audit else ""
        if kit not in self.kits or kit not in self.files:
            self.graph.issue("missing_footstep_source", f"{diagnostic_prefix}SoundKit {kit}: required kit or nonzero-frequency entries unavailable", parent)
            return
        for row in self.files[kit]:
            fdid = number(row, "FileDataID")
            if not fdid:
                self.graph.issue("missing_footstep_source", f"{diagnostic_prefix}SoundKit {kit} entry {row['ID']}: FDID zero", parent)
                continue
            edge = f"{reason} SoundKit {kit} entry {row['ID']}"
            if self.graph.receipt_audit:
                self.audio_fdids.add(fdid)
                self.graph.add(fdid, "ogg", edge, parent, product="wow")
            else:
                self.graph.add_flat(fdid, "ogg", edge, parent)

    def record_audio_metadata_build(self, assets):
        if not self.audio_fdids:
            return
        build = self.graph.inputs["db2/active/SoundKitEntry.csv"]["actual_build"]
        for asset in assets:
            if (asset["type"], asset["requested_product"]) == ("ogg", "wow") and asset["fdid"] in self.audio_fdids:
                asset["metadata_build"] = build


def seed_footsteps(graph, parent, *, effects=None, surface=None):
    characters = graph.seeds.get("characters")
    if not characters or not graph.seeds.get("maps"):
        return
    if getattr(graph, "footstep_roots", None) is None:
        graph.footstep_roots = FootstepRoots(graph, characters)
    roots = graph.footstep_roots
    if not roots.ready:
        return
    surfaces = roots.effects(effects) if effects is not None else {surface}
    roots.expand(surfaces, parent)
