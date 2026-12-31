"""Refresh the offline wx API index from a pinned official npm release."""
import argparse
import base64
import hashlib
import io
import json
import re
import subprocess
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
INDEX = ROOT / "src/sdk/index.json"
LICENSE = ROOT / "src/sdk/LICENSE-MIT"
REGISTRY = "https://registry.npmjs.org/miniprogram-api-typings"
VERSION = "5.3.2"
INTEGRITY = "sha512-U3fUqM3fD92R9s40KAIlrYIIm53N1FfgqwIm/5OuZ6y1FwgyzBp0BfNJwqzYIprxwh9KI48kfhVHpFL1pTMWsw=="


def download(url, limit):
    with urllib.request.urlopen(url, timeout=30) as response:
        data = response.read(limit + 1)
    if len(data) > limit:
        raise SystemExit("Oversized response")
    return data


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify generated files without changing them")
    parser.add_argument("--latest", action="store_true", help="Report latest published version without changing files")
    args = parser.parse_args()
    if args.latest:
        latest = json.loads(download(REGISTRY + "/latest", 2 << 20))
        print(f"Pinned: {VERSION}; latest: {latest['version']}; integrity: {latest['dist']['integrity']}")
        return
    metadata = json.loads(download(f"{REGISTRY}/{VERSION}", 2 << 20))
    if metadata["version"] != VERSION or metadata["license"] != "MIT" or metadata["dist"]["integrity"] != INTEGRITY:
        raise SystemExit("Unexpected npm metadata")
    url = f"{REGISTRY}/-/miniprogram-api-typings-{VERSION}.tgz"
    if metadata["dist"]["tarball"] != url:
        raise SystemExit("Unexpected npm tarball URL")
    data = download(url, 8 << 20)
    digest = "sha512-" + base64.b64encode(hashlib.sha512(data).digest()).decode()
    if digest != INTEGRITY:
        raise SystemExit("Official npm package integrity mismatch")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        source = archive.extractfile("package/types/wx/lib.wx.api.d.ts").read(4 << 20)
        license_file = archive.extractfile("package/LICENSE").read(16 << 10)
        license_file = b"\n".join(line.rstrip() for line in license_file.splitlines()) + b"\n"
    # Read only the exact official declaration; no npm installation or scripts.
    import tempfile
    (ROOT / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as tmp:
        path = Path(tmp) / "lib.wx.api.d.ts"
        path.write_bytes(source)
        index = subprocess.check_output(["cargo", "run", "--locked", "--quiet", "--bin", "sdk-index", "--", str(path)], cwd=ROOT)
    if f'const BUNDLED_VERSION: &str = "{VERSION}";' not in (ROOT / "src/sdk/mod.rs").read_text():
        raise SystemExit("Plugin index version label differs from pinned SDK")
    if f"miniprogram-api-typings {VERSION}" not in (ROOT / "NOTICE").read_text():
        raise SystemExit("NOTICE is missing pinned SDK version")
    assert len(json.loads(index)) > 400
    assert re.search(rb"MIT License|The MIT License", license_file)
    for path, content in [(INDEX, index), (LICENSE, license_file)]:
        if args.check:
            if path.read_bytes() != content:
                raise SystemExit(f"Generated file differs: {path.relative_to(ROOT)}")
        else:
            path.write_bytes(content)
    print(f"{VERSION}: {len(json.loads(index))} documented APIs")

if __name__ == "__main__":
    main()
