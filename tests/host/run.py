"""Run the packaged component through OpenIDEA 0.1.63 on Unix.

Pass an unpacked official source tree. Only the temporary workspace manifest
and generated example change. All runtime, capability and WIT code is upstream.
"""
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

source = Path(sys.argv[1]).resolve()
plugin = Path(__file__).resolve().parents[2]
# The manifest uses simple double-quoted fields above its first table.
header = (plugin / "plugin.toml").read_text(encoding="utf-8").split("\n[", 1)[0]
fields = dict(re.findall(r'^(id|version)\s*=\s*"([A-Za-z0-9_.+-]+)"\s*$', header, re.M))
package = plugin / "dist" / f"{fields['id']}-{fields['version']}.oiplugin"
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    with zipfile.ZipFile(package) as archive:
        assert archive.read("plugin.toml") == (plugin / "plugin.toml").read_bytes()
        (root / "plugin.wasm").write_bytes(archive.read("dist/plugin.wasm"))
    manifest = (source / "Cargo.toml").read_text()
    assert 'version = "0.1.63"' in manifest
    manifest = re.sub(r"^members = .*", 'members = ["crates/ide-plugin", "crates/ide-core", "crates/ide-extension"]', manifest, flags=re.M)
    manifest = re.sub(r"^tauri-plugin-mcp-bridge = \{ path.*", "", manifest, flags=re.M)
    (root / "Cargo.toml").write_text(manifest)
    # The reduced workspace has its own lock, derived from the pinned upstream lock.
    shutil.copy(Path(__file__).with_name("Cargo.lock"), root)
    for path in ["wit", "crates/ide-core", "crates/ide-extension", "crates/ide-plugin"]:
        shutil.copytree(source / path, root / path)

    # Only the desktop callbacks are synthetic. Fail on any unexpected call.
    crate = root / "crates/ide-plugin"
    api = (crate / "src/runtime.rs").read_text().split("pub trait HostApi")[1].split("\n}")[0]
    demo = Path(__file__).with_name("navigation.rs").read_text()
    stubs = []
    for name, args in re.findall(r"^    fn (\w+)(\([^;{}]+);", api, re.M):
        if f"fn {name}(" in demo:
            continue
        args = args.replace("crate::types::", "").replace("crate::", "")
        stubs.append(f'fn {name}{args} {{ unimplemented!("{name}") }}')
    (crate / "examples").mkdir(exist_ok=True)
    (crate / "examples/navigation.rs").write_text(demo.replace("//STUBS", "\n".join(stubs)))
    subprocess.run(["cargo", "run", "--locked", "-j", "4", "-p", "ide-plugin", "--example",
                    "navigation", "--", "plugin.wasm", fields["id"], fields["version"]], cwd=root, check=True)
