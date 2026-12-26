# WeChat Mini Program Plugin for OpenIDEA

English · [简体中文](README.zh-CN.md)

**Planned first release · 0.1.0 (`v0.1.0`)**
Final integration review and signing are pending. This document describes the candidate. No official package is available yet.

This plugin highlights WXML, WXSS and WXS files in OpenIDEA. Use **Go to Definition** in WXML or WXSS to open related project files. The plugin targets OpenIDEA 0.1.63 and declares plugin API `^1.26` (reference API 1.26.0). Other IDE versions are unverified.

## Install

1. If you used the experimental `local.wechat-miniprogram`, disable or uninstall it first. The new ID, `exitna.wechat-miniprogram`, requires a separate installation. Enabling both can cause conflicting file associations.
2. After publication, download `exitna.wechat-miniprogram-0.1.0.oiplugin` and its SHA-256 file from [Releases](https://github.com/exitNA/openidea-wechat-miniprogram/releases). Verify the checksum.
3. Choose **Settings → Plugins → gear → Install Plugin from Package File…**, select the package, enable it and reopen your files. Installing a package requires neither Rust nor Node.js.

**Optional permission** — Grant `project.read` for navigation. On each request the plugin reads related source and configuration files in the open project, including unsaved buffers supplied by the IDE. It does not scan the whole project or request network, shell, write or external file access. Highlighting works without this permission.

## Go to Definition

Place the cursor on the indicated name or path and invoke **Go to Definition**. Use the editor’s navigation history to return.

| Cursor position | Destination |
| --- | --- |
| `save` in `bindtap="save"` or `catch:tap="save"` | A `Page` method or a `Component.methods` entry in the matching JS or TS file |
| `user` in `{{user.name}}` | A direct field of `data` or component `properties` |
| Custom component tag | The WXML file mapped by `usingComponents` in the matching JSON file, falling back to `app.json` |
| `card` in `class="card active"` | A unique class selector in the matching WXSS file |
| WXML `import`, `include` or `wxs` source, or WXSS `@import` | The referenced local WXML, WXS or WXSS file |

The plugin uses `miniprogramRoot` in the project’s `project.config.json`, defaulting to the project root. Leading slashes resolve from the Mini Program root. Relative paths resolve from the declaring file. Use standard JSON and explicit local paths with file extensions for imports. The plugin rejects URLs, hidden directories and paths that use `..` to leave the Mini Program root.

**Symlinks and project boundaries** — OpenIDEA 0.1.63 resolves symlinks when checking the editor project boundary. The plugin receives metadata for the target and cannot tell whether a link crosses `miniprogramRoot`. It can read or navigate to a linked file elsewhere in the same editor project. For stricter isolation, open only the Mini Program directory as a separate project or decline `project.read`.

Navigation uses static analysis with a 1 MiB limit per input. Missing or ambiguous targets, including paired JS and TS files, may yield no result. The plugin skips binding lookups in documents containing `template` tags and avoids possible loop or WXS aliases. Only static handler names such as `bindtap="save"` resolve to handlers. Dynamic handler values such as `bindtap="{{handler}}"`, generated methods, generator methods and function results are skipped. The plugin does not expand npm packages, aliases, dynamic paths or complex TypeScript types.

## Highlighting

A Rust/WASM lexer handles WXML tags, attributes, events, directives, bindings, HTML comments and inline WXS. WXSS uses CSS highlighting for selectors, `@import` and `rpx`. Standalone WXS uses JavaScript highlighting. Existing JS, TS, JSON, HTML and CSS associations stay unchanged.

Colors follow the editor theme. Incomplete input and complex regular expressions can affect nearby colors. Template strings use one style. WXML highlighting returns up to 200,000 tokens per request.

## Build and verify

Run these commands from a clean checkout of the 0.1.0 source with Rust 1.98, the `wasm32-wasip2` target and [openidea-plugin](https://openidea.sh/en/plugins/quickstart) 0.1.63. Cargo pins the [OpenIDEA SDK](https://github.com/l0ng-ai/openidea/commit/7e204e15aed6c2305d36e565c8133a2b03639484) by Git revision in both `Cargo.toml` and `Cargo.lock`. The SDK crate version is 0.1.0 and the WIT API version is 1.26.0. The first build needs GitHub and crates.io. The editor tests use Node.js 24, npm, curl and unzip.

```sh
cargo test --locked
export CARGO_TARGET_WASM32_WASIP2_RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$PWD=project"
cargo build --locked --release --target wasm32-wasip2
mkdir -p dist
cp target/wasm32-wasip2/release/wechat_miniprogram.wasm dist/plugin.wasm
openidea-plugin check .
openidea-plugin pack . --out dist/exitna.wechat-miniprogram-0.1.0.oiplugin
openidea-plugin check dist/exitna.wechat-miniprogram-0.1.0.oiplugin
sh tests/run.sh
(cd dist && shasum -a 256 exitna.wechat-miniprogram-0.1.0.oiplugin > exitna.wechat-miniprogram-0.1.0.oiplugin.sha256)
```

This produces an unsigned local test package. The test script fetches editor sources and dependencies in a temporary directory, then checks the packaged WASM, UTF-8 ranges and editor styles. For optional [host integration tests](tests/host/run.py) on Unix, run `python3 tests/host/run.py "$OPENIDEA_SOURCE"` with `OPENIDEA_SOURCE` pointing to the unpacked [OpenIDEA v0.1.63 source](https://github.com/l0ng-ai/openidea/tree/v0.1.63). The script builds the Wasmtime runtime in a temporary directory to test permission grants and denials, unsaved buffers and cross-file navigation.

**Desktop verification is pending.** The automated tests do not exercise the desktop GUI. Check comment shortcuts, theme contrast and recovery after edits in the [example](fixtures/expressions.wxml) and [boundary cases](fixtures/boundaries.wxml).

## License

[Apache-2.0](LICENSE). See [NOTICE](NOTICE) for third-party licenses and attribution.
