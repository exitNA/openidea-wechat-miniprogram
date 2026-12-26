"""Validate the unsigned CI archive without unpacking or repacking it."""
import os
import sys
from pathlib import Path
from zipfile import ZipFile

files = [Path("plugin.toml"), Path("README.md"), Path("NOTICE"), Path("LICENSE")]
files.extend(Path("languages").glob("*.toml"))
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
