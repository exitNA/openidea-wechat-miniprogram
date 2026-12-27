"""Locate the exact OpenIDEA checkout used by Cargo, including editor and host."""
import json
import subprocess
import sys
import tomllib
from pathlib import Path

url = "https://github.com/l0ng-ai/openidea"
rev = "7e204e15aed6c2305d36e565c8133a2b03639484"  # v0.1.63, API 1.26
dep = tomllib.loads(Path("Cargo.toml").read_text())["dependencies"]["openidea-plugin"]
if dep.get("git") != url or dep.get("rev") != rev:
    sys.exit("Expected the pinned OpenIDEA SDK Git dependency")
metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version=1"]))
sdk, = (p for p in metadata["packages"] if p["name"] == "openidea-plugin")
if sdk["source"] != f"git+{url}?rev={rev}#{rev}":
    sys.exit("Unexpected SDK source in Cargo.lock")
root = Path(sdk["manifest_path"]).parents[3]
if subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=root, text=True).strip() != rev:
    sys.exit("Unexpected OpenIDEA checkout")
print(root)
