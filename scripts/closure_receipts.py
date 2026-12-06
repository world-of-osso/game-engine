"""Receipt-selected auditor model IO, separate from raw producer byte discovery.

Native references: assets/creature.rs authored_asset_resolver/cache_model_files/
cache_model_textures. Model children select each asset's unique product receipt.
Native WMO roots, groups and materials also select each asset's own receipt before IO.
"""

import hashlib
from pathlib import Path

from asset_closure import RawByteGraph
from model_asset_publication import index_asset_receipts, read_indexes

MODEL_KINDS = {"m2", "skin", "skel", "anim", "bone", "blp"}
PRODUCTS = {"wow", "wow_classic_beta"}


def asset_path(product, build_key, fdid, kind):
    directory = "textures" if kind == "blp" else "models"
    return f"products/{product}/{build_key}/{directory}/{fdid}.{kind}"


def validate_receipt(row, alias=False):
    product, key, kind = row["product"], row["build_key"], row["kind"]
    hashes = [(key, 32), (row["sha256"], 64)]
    if not alias or row.get("content_key"):
        hashes.append((row["content_key"], 32))
    if (
        product not in PRODUCTS
        or (not alias and not row.get("build"))
        or row["bytes"] <= 0
    ):
        raise ValueError(f"Incomplete verified receipt: {row['path']}")
    if any(
        len(value) != size or any(c not in "0123456789abcdefABCDEF" for c in value)
        for value, size in hashes
    ):
        raise ValueError(f"Invalid verified receipt hashes: {row['path']}")
    expected = asset_path(product, key, row["fdid"], kind)
    prefix = Path("products") / product / key
    path = Path(row["path"])
    if path.is_absolute() or ".." in path.parts or not path.is_relative_to(prefix):
        raise ValueError(f"Receipt outside product/build namespace: {row['path']}")
    if not alias and row["path"] != expected:
        raise ValueError(f"Asset has wrong namespace; expected {expected}")


def receipt_rows(document):
    yield from ((row, False) for row in document["assets"])
    yield from ((row, True) for row in document.get("aliases", []))


class ReceiptClosure(RawByteGraph):
    receipt_audit = True

    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.active_asset = None
        self.adding_product = None
        self.adding_flat = False
        self.source_appearances = {}
        self.source_catalogs = {}
        self.db2_policy_exclusions = {}
        self.native_spell_decodes = {}
        documents = read_indexes(self.data)
        base = self.data / "cache/model-asset-index.json"
        # Native ModelAssetIndex::load reads the base first, then fragments.
        # WMO/material resolution also gates index selection on the base file.
        if documents and base not in documents:
            raise ValueError(f"Missing required model asset base index: {base}")
        self.receipts = {
            key: row for key, (_, row) in index_asset_receipts(documents).items()
        }
        scoped_receipts = {}
        for path, document in documents.items():
            self.input_file(path)
            for row, alias in receipt_rows(document):
                validate_receipt(row, alias)
                previous = scoped_receipts.get(row["path"])
                if previous and any(
                    previous[field] != row[field]
                    for field in ["product", "fdid", "kind", "bytes", "sha256"]
                ):
                    raise ValueError(f"Conflicting scoped receipt: {row['path']}")
                scoped_receipts[row["path"]] = row

    def request(self, fdid, kind):
        parent = self.active_asset
        product = self.adding_product or (
            parent["requested_product"] if parent else self.product
        )
        wowf_flat = kind in {"ogg", "mp3", "wav", "audio"} or (
            kind == "blp" and self.adding_flat
        )
        if product not in PRODUCTS and not (product == "wowf" and wowf_flat):
            raise ValueError(f"Unsupported requested product {product}")
        receipt = self.receipts.get((product, int(fdid), kind))
        wmo_parent = parent is not None and parent["type"] == "wmo"
        # WMO geometry and materials select independently by receipt identity,
        # never by the WMO root's build or by which payload happens to exist.
        if kind == "wmo" or (wmo_parent and kind == "blp"):
            scoped = not self.adding_flat and receipt is not None
            return (
                product,
                receipt["build_key"] if scoped else "",
                scoped,
                receipt["path"] if scoped else None,
            )
        scoped = bool(
            not self.adding_flat
            and kind in MODEL_KINDS
            and (not parent or parent["receipt_selected"] or kind == "m2")
        )
        # Native dependent_asset_path selects the unique product/FDID/kind owner,
        # even when its build differs from the referring model's build.
        owner = receipt if scoped else None
        return (
            product,
            owner["build_key"] if owner else "",
            scoped,
            owner["path"] if owner else None,
        )

    def asset_key(self, fdid, kind):
        product, key, scoped, _ = self.request(fdid, kind)
        namespace = "model:" + key if scoped else "flat"
        return product, namespace, int(fdid), kind

    def wmo_context_key(self, fdid):
        return self.asset_key(fdid, "wmo")

    def add(self, fdid, kind, reason, parent=None, alias=None, *, product=None, exact_path=None):
        if not fdid:
            return
        previous = self.adding_product
        self.adding_product = product
        try:
            requested, build_key, scoped, path = self.request(fdid, kind)
            key = self.asset_key(fdid, kind)
            if exact_path is not None:
                if scoped:
                    raise ValueError("Exact native flat path cannot select a scoped receipt")
                key = (*key, exact_path)
            super().add(fdid, kind, reason, parent, alias if not scoped else None, exact_path=exact_path)
        finally:
            self.adding_product = previous
        asset = self.assets[key]
        asset.update(
            requested_product=requested,
            metadata_build=self.active_asset["metadata_build"]
            if self.active_asset
            else self.metadata_build,
            asset_build_key=build_key,
            receipt_selected=scoped,
        )
        if scoped:
            asset["locations"] = {path} if path else set()
        source = self.active_asset if parent is not None else None
        source_edge = (
            source["requested_product"] if source else None,
            source["asset_build_key"] if source else None,
            parent,
            reason,
        )
        # Shared sounds/textures can have thousands of referring ADTs. Preserve
        # first-seen order without scanning every previous source edge on add.
        asset.setdefault("source_edges", {})[source_edge] = None

    def add_flat(self, fdid, kind, reason, parent=None, *, exact_path=None):
        previous = self.adding_flat
        self.adding_flat = True
        try:
            self.add(fdid, kind, reason, parent, exact_path=exact_path)
        finally:
            self.adding_flat = previous

    def verify_metadata(self, path, name, *, product=None, receipt_path=None):
        from closure_nonmodel_receipts import verify_table

        return verify_table(self, path, name, product=product, receipt_path=receipt_path)

    def add_model_texture(self, model_fdid, texture_fdid, reason):
        model_asset = self.assets.get(self.asset_key(model_fdid, "m2"))
        if model_asset is None:
            self.issue(
                "missing_product_source",
                f"texture {texture_fdid}: model {model_fdid} namespace unavailable",
                texture_fdid,
            )
            return
        previous = self.active_asset
        self.active_asset = model_asset
        try:
            self.add(texture_fdid, "blp", reason, model_fdid)
        finally:
            self.active_asset = previous

    def inspect(self, asset):
        if not asset["receipt_selected"]:
            if "receipt_family" in asset:
                for name in (
                    "receipt_family", "verified_builds", "file_receipt_build_keys"
                ):
                    del asset[name]
                asset.update(
                    source_product=None, actual_build=None, identity_status="unverified"
                )
            return super().inspect(asset)
        asset.update(
            source_product=None, actual_build=None, identity_status="unverified"
        )
        path = next(iter(asset["locations"]), None)
        receipt = self.receipts.get(
            (asset["requested_product"], asset["fdid"], asset["type"])
        )
        if receipt is None:
            self.issue(
                "missing_asset_receipt",
                f"{asset['requested_product']} {asset['fdid']}.{asset['type']} expected matching product receipt",
                asset["fdid"],
            )
            asset.update(present=False, present_files=[], size=None, sha256=None)
            return None
        found = super().inspect(asset)
        if found is None:
            return None
        with found.open("rb") as stream:
            md5 = hashlib.file_digest(stream, "md5").hexdigest()
        valid = (
            asset["size"] == receipt["bytes"]
            and asset["sha256"] == receipt["sha256"]
            and md5 == receipt["content_key"]
        )
        if not valid:
            self.issue(
                "receipt_payload_mismatch",
                f"{asset['requested_product']} {path}: size/SHA256/content-key mismatch",
                asset["fdid"],
            )
            return None
        asset.update(
            source_product=receipt["product"],
            actual_build=receipt["build"],
            identity_status="verified_receipt",
        )
        return found

    def expand(self, asset, data):
        previous = self.active_asset
        self.active_asset = asset
        try:
            super().expand(asset, data)
        finally:
            self.active_asset = previous

    def asset_row(self, asset):
        row = super().asset_row(asset)
        row["source_edges"] = [
            {
                "parent_product": product,
                "parent_build_key": build,
                "parent_fdid": parent,
                "reason": reason,
            }
            for product, build, parent, reason in asset["source_edges"]
        ]
        return row

    def asset_rows(self, keys, *, consume):
        for key in keys:
            asset = self.assets.pop(key) if consume else self.assets[key]
            yield self.asset_row(asset)

    def release_discovery_state(self):
        self.paths = self.by_path = self.runtime_paths = {}
        self.local_paths = self.local_bindings = {}
        self.source_appearances.clear()
        self.source_catalogs.clear()
        self.wdt_selections.clear()
        self.wmo_root_flags.clear()
        self.appearance = self.terrain = self.footstep_roots = None

    def run(self, *, stream=False):
        from closure_nonmodel_receipts import qualify_flat_assets

        self.discover()
        surfaces = self.record_footstep_sources()
        if stream:
            self.release_discovery_state()
        keys = self.reinspect_assets()
        if stream:
            self.receipts.clear()
        qualify_flat_assets(self, (self.assets[key] for key in keys))
        rows = self.asset_rows(keys, consume=stream)
        result = self.manifest(rows if stream else list(rows), stream=stream)
        if surfaces is not None:
            result["footstep_surface_sources"] = surfaces
        return self.add_receipt_manifest_fields(result)

    def record_footstep_sources(self):
        if footsteps := getattr(self, "footstep_roots", None):
            footsteps.record_audio_metadata_build(self.assets.values())
            return footsteps.surface_sources()
        return None

    def add_receipt_manifest_fields(self, result):
        result["schema_version"] = 2
        result["db2_policy_exclusions"] = [
            self.db2_policy_exclusions[path]
            for path in sorted(self.db2_policy_exclusions)
        ]
        for field in ["excluded_records", "excluded_copy_records", "excluded_rows"]:
            result["summary"]["db2_policy_" + field] = sum(
                row[field] for row in result["db2_policy_exclusions"]
            )
        for name in [
            "closure_receipts.py",
            "closure_root_products.py",
            "closure_nonmodel_receipts.py",
            "closure_db2_policy.py",
            "closure_row_sources.py",
            "closure_casc.py",
            "closure_player_roots.py",
        ]:
            result["resolver_tool_sha256"][name] = hashlib.sha256(
                Path(__file__).with_name(name).read_bytes()
            ).hexdigest()
        result["summary"]["unverified_identity"] = sum(
            row["identity_status"] != "verified_receipt" for row in self.assets.values()
        )
        result["io_policy"] = (
            "Receipt-selected model roots and independent dependency owners; actual flat ADT/WMO/texture/sound bytes require separate matching source receipts, never scoped substitution. DB2 exports require matching table receipts. RawByteGraph is producer discovery, not audit."
        )
        return result
