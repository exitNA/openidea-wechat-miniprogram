"""Compare all tested bytes, then prepare a trust root for CLI index verification."""
import json
import os
import sys
from pathlib import Path
from zipfile import ZipFile

release = Path(os.environ["RUNNER_TEMP"]) / "release"
package = os.environ["PACKAGE"]
with ZipFile(Path("dist") / package) as tested, ZipFile(release / package) as signed:
    if sorted(signed.namelist()) != sorted([*tested.namelist(), "SIGNATURE.json"]):
        sys.exit("Unexpected signed package contents")
    for name in tested.namelist():
        if signed.read(name) != tested.read(name):
            sys.exit(f"Changed after tests: {name}")

key = os.environ["OPENIDEA_PLUGIN_PUBLIC_KEY"]
if not key:
    sys.exit("Missing release environment public key")
publisher = {"id": "exitna", "name": "exitna", "keys": [{"key": key, "revoked": False}]}
index = {"format": 1, "publishers": [publisher], "plugins": [], "revoked": []}
(release / "index.json").write_text(json.dumps(index))
