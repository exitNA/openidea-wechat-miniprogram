"""Validate the unsigned CI archive without unpacking or repacking it."""
import os
import re
import sys
import tomllib
from pathlib import Path
from zipfile import ZipFile

files = [Path("plugin.toml"), Path("README.md"), Path("NOTICE"), Path("LICENSE"), Path("locales/zh-CN.json")]
files.extend(Path("languages").glob("*.toml"))
manifest = tomllib.loads(Path("plugin.toml").read_text(encoding="utf-8"))
if "icon-dark" in manifest and "icon" not in manifest:
    sys.exit("icon-dark needs icon")
for key in ("icon", "icon-dark"):
    if key not in manifest:
        continue
    name = manifest[key]
    if not isinstance(name, str) or not re.fullmatch(
        r"(?:[A-Za-z0-9_-][A-Za-z0-9_.-]*/)*[A-Za-z0-9_-][A-Za-z0-9_.-]*\.svg", name
    ):
        sys.exit(f"Invalid {key} path")
    icon = Path(name)
    if icon.resolve() != Path.cwd() / icon or not icon.is_file() or icon.stat().st_size > 16 * 1024:
        sys.exit(f"Invalid {key} file")
    if icon not in files:
        files.append(icon)
wasm = "dist/plugin.wasm"
with ZipFile(Path("dist") / os.environ["PACKAGE"]) as package:
    expected = [str(path) for path in files] + [wasm]
    if sorted(package.namelist()) != sorted(expected):
        sys.exit("Unexpected unsigned package contents")
    if package.testzip() is not None:
        sys.exit("Damaged package")
    for path in files:
        if package.read(str(path)) != path.read_bytes():
            sys.exit(f"Package differs from the tested commit: {path}")
