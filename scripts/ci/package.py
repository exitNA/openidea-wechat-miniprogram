"""Validate package coordinates before using them as paths or release tags."""
import os
import re
import sys
import tomllib
from pathlib import Path

plugin = tomllib.loads(Path("plugin.toml").read_text())
crate = tomllib.loads(Path("Cargo.toml").read_text())["package"]
version = plugin["version"]
number = r"(?:0|[1-9][0-9]*)"
if not re.fullmatch(rf"{number}\.{number}\.{number}", version) or version != crate["version"]:
    sys.exit("Expected matching stable X.Y.Z versions in plugin.toml and Cargo.toml")
public_id = "exitna.wechat-miniprogram"
if plugin["id"] != public_id:
    sys.exit("Unexpected plugin id")
tag = os.environ.get("RELEASE_TAG")
if os.environ.get("GITHUB_REF_TYPE") == "tag":
    tag = os.environ["GITHUB_REF_NAME"]
if tag is not None:
    if version.startswith("0.0."):
        sys.exit("Minimum release version is 0.1.0")
    if tag != f"v{version}":
        sys.exit("Expected tag vX.Y.Z matching manifest version")
    if not Path("LICENSE").is_file() or any(
        m.get("license") != "Apache-2.0" for m in (plugin, crate)
    ):
        sys.exit("Release requires LICENSE and Apache-2.0 manifests")
    if not Path("tests/navigation.rs").is_file():
        sys.exit("Missing navigation regression suite")
print(f"{plugin['id']}-{version}.oiplugin")
