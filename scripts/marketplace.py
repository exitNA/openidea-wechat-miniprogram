"""Verify a locally signed copy of the tested package and draft a first listing."""
import argparse
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path
from zipfile import ZipFile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("signed", type=Path, help="signed package outside the checkout")
parser.add_argument("public", type=Path, help="trusted publisher public key (.pub), base64 only")
parser.add_argument("out", type=Path, help="new directory outside the checkout")
args = parser.parse_args()

root = Path(__file__).resolve().parents[1]
os.chdir(root)
if args.public.suffix != ".pub" or args.public.is_symlink():
    sys.exit("Expected a publisher .pub file")
if any(path.resolve().is_relative_to(root) for path in (args.signed, args.public, args.out)):
    sys.exit("Keep signing material and output outside the checkout")
if args.out.exists() or args.out.is_symlink():
    sys.exit("Use a fresh output directory")
public = args.public.read_text(encoding="ascii").strip()
if len(base64.b64decode(public, validate=True)) != 32:
    sys.exit("Invalid Ed25519 public key")

package = subprocess.check_output([sys.executable, "scripts/ci.py", "package"], text=True).strip()
subprocess.run([sys.executable, "scripts/ci.py", "verify"], env=dict(os.environ, PACKAGE=package), check=True)
manifest = tomllib.loads(Path("plugin.toml").read_text(encoding="utf-8"))
version = manifest["version"]
plugin = manifest["id"]
repo = "https://github.com/exitNA/openidea-wechat-miniprogram"
asset = f"wechat-miniprogram-{version}.oiplugin"
if args.signed.name != asset or args.signed.is_symlink():
    sys.exit(f"Expected {asset}")

with tempfile.TemporaryDirectory() as folder:
    temp = Path(folder)
    signed = temp / asset
    data = args.signed.read_bytes()
    signed.write_bytes(data)
    with ZipFile(Path("dist") / package) as tested, ZipFile(signed) as candidate:
        if sorted(candidate.namelist()) != sorted([*tested.namelist(), "SIGNATURE.json"]):
            sys.exit("Unexpected signed package contents")
        for name in tested.namelist():
            if candidate.read(name) != tested.read(name):
                sys.exit(f"Changed after tests: {name}")

    # Trust the separately recorded public key, never one supplied by the package.
    index = temp / "index.json"
    publisher = {"id": "exitna", "name": "exitNA", "keys": [{"key": public}]}
    index.write_text(json.dumps({"format": 1, "publishers": [publisher]}))
    subprocess.run(["openidea-plugin", "check", signed], check=True)
    subprocess.run(["openidea-plugin", "index", temp, "--out", index], check=True)
    entry, = json.loads(index.read_text())["plugins"]
    if (entry["id"], entry["version"], entry["publisher"]) != (plugin, version, "exitna"):
        sys.exit("Unexpected marketplace identity")

digest = hashlib.sha256(data).hexdigest()
args.out.mkdir(mode=0o700)
for directory in ("publishers", "plugins"):
    (args.out / directory).mkdir()
(args.out / asset).write_bytes(data)
(args.out / (asset + ".sha256")).write_text(f"{digest}  {asset}\n")
(args.out / "publishers/exitna.toml").write_text(
    f'name = "exitNA"\nowners = ["exitNA"]\nkeys = ["{public}"]\nrevoked-keys = []\n'
)
(args.out / "plugins" / f"{plugin}.toml").write_text(
    f'repository = "{repo}"\n\n[[versions]]\nversion = "{version}"\n'
    f'package = "{repo}/releases/download/v{version}/{asset}"\nsha256 = "{digest}"\n'
)
print("Local drafts only. Verify the public download before submitting either entry.")
