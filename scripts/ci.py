"""Build checks for OpenIDEA plugins. Run with Python 3.11+ from the repository root."""
import argparse
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path
from zipfile import ZipFile


def install_cli():
    """Install the pinned Linux CLI on the GitHub runner."""
    root = Path(os.environ["RUNNER_TEMP"])
    archive = root / "cli.gz"
    url = "https://github.com/l0ng-ai/openidea/releases/download/v0.1.63/openidea-plugin-linux-x86_64.gz"
    subprocess.run(["curl", "-fsSL", "--retry", "3", url, "-o", archive], check=True)
    digest = "f233800d86c15d880c111f4fc8b439993efdc8de7a8636891afcc91313b11f7f"
    if hashlib.sha256(archive.read_bytes()).hexdigest() != digest:
        sys.exit("Unexpected CLI checksum")
    binary = root / "plugin-bin" / "openidea-plugin"
    binary.parent.mkdir()
    with gzip.open(archive) as src, binary.open("xb") as dst:
        shutil.copyfileobj(src, dst)
    binary.chmod(0o755)
    with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as paths:
        print(binary.parent, file=paths)


def package_name():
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
    return f"{public_id}-{version}.oiplugin"


def sdk():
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


def regression():
    """Run the editor checks with the locked npm dependencies."""
    base = Path(os.environ["OPENIDEA_SOURCE"]) / "src"
    with tempfile.TemporaryDirectory() as tmp:
        for name in ("package.json", "package-lock.json", "check.cjs"):
            shutil.copy(Path("tests") / name, tmp)
        subprocess.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"], cwd=tmp, check=True)
        entries = ["syntaxHighlight", "highlight", "cssTags", "jsTags"]
        for name in entries + ["renderLineContent", "rainbowBrackets", "inlineBg"]:
            shutil.copy(base / "editor/core/cm" / f"{name}.ts", tmp)
        shutil.copy(base / "styles/tokens.css", tmp)
        esbuild = Path(tmp) / "node_modules/.bin/esbuild"
        subprocess.run([esbuild, *(f"{n}.ts" for n in entries), "--bundle", "--platform=node",
                        "--packages=external", "--outdir=build"], cwd=tmp, check=True)
        subprocess.run(["node", "check.cjs", Path.cwd()], cwd=tmp, check=True)


def verify():
    """Compare the unsigned archive with the tested checkout."""
    if os.environ.get("PACKAGE") != package_name():
        sys.exit("Unexpected package name")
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


def release_guard():
    """Repeat before consuming the artifact and immediately before publication."""
    env = os.environ
    tag = env.get("RELEASE_TAG")
    if not tag:
        sys.exit("Missing tested tag")
    sha = env["GITHUB_SHA"]
    if (env["GITHUB_REF"] != "refs/heads/main" or env["GITHUB_REF_PROTECTED"] != "true"
            or sha != env["TESTED_SHA"] or sha != subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()):
        sys.exit("Expected the tested commit on protected main")
    package_name()

    def query(endpoint, jq, *options):
        path = f"repos/{env['GITHUB_REPOSITORY']}/{endpoint}"
        return subprocess.check_output(["gh", "api", *options, path, "--jq", jq], text=True).splitlines()

    reviewers = query(f"actions/runs/{env['GITHUB_RUN_ID']}/approvals",
                      '.[] | select(.state == "approved" and .user.type == "User" '
                      'and any(.environments[]; .name == "release")) | .user.login')
    actors = {env["GITHUB_ACTOR"].lower(), env["GITHUB_TRIGGERING_ACTOR"].lower()}
    if not any(login and login.lower() not in actors for login in reviewers):
        sys.exit("Independent release approval required")
    main = query("branches/main", "select(.protected == true) | .commit.sha")
    remote_tag = query(f"commits/refs/tags/{tag}", ".sha")
    if main != [sha] or remote_tag != [sha]:
        sys.exit("Protected main, remote tag and tested commit must still match")
    if tag in query("releases?per_page=100", ".[].tag_name", "--paginate"):
        sys.exit("Release or draft already exists for this tag")


if __name__ == "__main__":
    commands = {
        "cli": install_cli,
        "package": lambda: print(package_name()),
        "sdk": sdk,
        "regression": regression,
        "verify": verify,
        "release-guard": release_guard,
    }
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=commands)
    commands[parser.parse_args().command]()
