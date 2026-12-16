"""Optional local portrait packs for the offline HTML viewer."""

from base64 import b64encode
from collections import defaultdict
from pathlib import Path

from .catalog import _load, audit
from .rules import COST

_EXTENSIONS = (".png", ".webp", ".jpg", ".jpeg")


def _image(path: Path) -> str:
    data = path.read_bytes()
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        kind = "png"
    elif data.startswith(b"\xff\xd8\xff"):
        kind = "jpeg"
    elif data.startswith(b"RIFF") and data[8:12] == b"WEBP":
        kind = "webp"
    else:
        raise ValueError(f"Expected PNG, JPEG or WebP for portrait {path.name}")
    return f"data:image/{kind};base64," + b64encode(data).decode("ascii")


def _aliases(data: Path | None, separate_shop: bool) -> tuple[list[list[str]], list[list[str]]]:
    icons = [[str(k)] for k in range(len(COST))]
    shop = [[str(k)] if separate_shop else [] for k in range(len(COST))]
    if data is None:
        return icons, shop

    locales = [data] if data.name in ("en_US", "zh_CN") else [data / "en_US", data / "zh_CN"]
    localized = defaultdict(set)
    for locale in locales:
        if not locale.is_dir():
            continue
        ids = audit(locale)
        roster = _load(locale, "tft-champion")
        for index, key in enumerate(ids):
            row = roster[key]
            image = row.get("image") or {}
            icon = Path(image.get("icon") or key).stem
            full = Path(image.get("full") or "").stem
            icons[index].extend((icon, key))
            if full and full.casefold() not in (icon.casefold(), key.casefold()):
                shop[index].append(full)
            if separate_shop:
                shop[index].append(key)
            name = row["name"].casefold()
            localized[name].add(index)
            localized["".join(c for c in name if c.isalnum())].add(index)

    # Only use display names when all supplied locales agree on a single key.
    for alias, indices in localized.items():
        if alias and len(indices) == 1:
            index = next(iter(indices))
            icons[index].append(alias)
            if separate_shop:
                shop[index].append(alias)
    return icons, shop


def _pack(folder: Path, names: list[list[str]]) -> dict[int, str]:
    """Only files listed by this directory are read. Catalog strings are lookup keys."""
    files = {}
    for path in sorted(folder.iterdir()):
        if path.is_symlink() or not path.is_file() or path.suffix.lower() not in _EXTENSIONS:
            continue
        files.setdefault(path.name.casefold(), path)
    result = {}
    for index, aliases in enumerate(names):
        matches = ((name + ext).casefold() for name in aliases for ext in _EXTENSIONS)
        path = next((files[key] for key in matches if key in files), None)
        if path is not None:
            result[index] = _image(path)
    return result


def portraits(folder: Path, data: Path | None = None) -> dict[str, dict[int, str]]:
    """Accept a flat pack or separate icon and shop folders."""
    if not folder.is_dir():
        raise ValueError("Expected a local portrait directory")
    icons = folder / "icon"
    shop = folder / "shop"
    separate_shop = shop.is_dir() and not shop.is_symlink()
    square, wide = _aliases(data, separate_shop)
    source = icons if icons.is_dir() and not icons.is_symlink() else folder
    result = {"icon": _pack(source, square)}
    if any(wide):
        images = _pack(shop if separate_shop else folder, wide)
        if images:
            result["shop"] = images
    if not any(result.values()):
        raise ValueError("No matching portraits. Use numeric files such as 0.png or add --data")
    return result
