"""Select the authored NPC bake without guessing a path for unnamed models."""

from pathlib import PurePosixPath


def has_exclusive_hd_bake(sd_material, hd_material):
    return sd_material == 0 and hd_material != 0


def uses_hd_bake(model_path, sd_material, hd_material):
    if not model_path:
        if has_exclusive_hd_bake(sd_material, hd_material):
            return True
        raise ValueError("unnamed model has no exclusive authored HD bake")
    path = PurePosixPath(model_path.replace("\\", "/").lower())
    if path.suffix != ".m2":
        raise ValueError(f"unsupported model path {str(path)!r}")
    return path.stem.endswith("_hd")
