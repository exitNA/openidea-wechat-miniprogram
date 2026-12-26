# OpenIDEA 微信小程序插件

[English](README.md) · 简体中文

**版本 0.1.0** · `exitna.wechat-miniprogram`

插件为 WXML、WXSS 和 WXS 提供语法高亮，并支持从 WXML 和 WXSS 跳转到关联文件中的定义。目标版本为 OpenIDEA 0.1.63，声明兼容插件 API `^1.26`，对应 API 1.26.0。其他 IDE 版本尚未验证。

## 安装

1. 在 [GitHub Releases](https://github.com/exitNA/openidea-wechat-miniprogram/releases) 核对版本。使用 `exitna.wechat-miniprogram-0.1.0.oiplugin` 和同名 `.sha256` 文件，在下载目录运行下方命令。校验失败请勿安装。
2. 在 OpenIDEA 打开 **Settings → Plugins → 齿轮 → Install Plugin from Package File…**，选择 `.oiplugin` 文件。
3. 这是未签名的本地安装包，未经官方市场认证。仅在信任来源时确认安装。启用插件后重新打开文件。

```sh
shasum -a 256 -c exitna.wechat-miniprogram-0.1.0.oiplugin.sha256
```

**可选权限** — 授予 `project.read` 后可使用定义跳转。插件仅在请求跳转时读取当前项目的相关源码和配置，包括 IDE 提供的未保存内容。它不会扫描整个项目，也不申请网络、命令执行、文件写入或项目外文件访问权限。拒绝授权仍可使用高亮。

## 跳转到定义

将光标放在下表中的名称或路径上，执行 **Go to Definition**。使用编辑器的导航历史可返回原位置。

| 光标位置 | 跳转目标 |
| --- | --- |
| `bindtap="save"` 或 `catch:tap="save"` 中的 `save` | 同名 JS 或 TS 文件的 `Page` 方法或 `Component.methods` 成员 |
| `{{user.name}}` 中的 `user` | `data` 或组件 `properties` 的直接字段 |
| 自定义组件标签名 | 同名 JSON 的 `usingComponents` 指向的 WXML 文件，局部未声明时查询 `app.json` |
| `class="card active"` 中的 `card` | 同名 WXSS 文件中唯一匹配的类选择器 |
| WXML 的 `import`、`include`、`wxs` 的源路径，或 WXSS 的 `@import` 路径 | 引用的本地 WXML、WXS 或 WXSS 文件 |

小程序根目录由项目根目录下 `project.config.json` 的 `miniprogramRoot` 指定，默认使用项目根目录。以斜杠开头的路径从小程序根目录解析，相对路径从声明文件所在目录解析。请使用标准 JSON，导入文件时写明本地路径和扩展名。插件会拒绝 URL、隐藏目录和通过 `..` 越过小程序根目录的路径。

**符号链接与项目边界** — OpenIDEA 0.1.63 检查编辑器项目边界时会解析符号链接。插件只能看到目标文件的元数据，无法判断链接是否跨过 `miniprogramRoot`。链接指向小程序目录以外、仍在同一编辑器项目内的文件时，插件仍可读取该文件或跳转到它。若需严格隔离，请仅将小程序目录作为独立项目打开，或拒绝 `project.read`。

跳转采用静态分析，每份输入上限为 1 MiB。文件缺失、定义重复或同名 JS 和 TS 并存时，可能没有跳转结果。含 `template` 标签的文档会跳过数据绑定查询。插件会避开可能与循环变量或 WXS 别名重名的字段。事件跳转只支持 `bindtap="save"` 这样的静态处理函数名，会跳过 `bindtap="{{handler}}"` 之类的动态事件值、运行时生成的方法、生成器方法和函数调用结果。插件不展开 npm 包、别名、动态路径或复杂 TypeScript 类型。

## 语法高亮

WXML 使用 Rust/WASM 词法分析器，覆盖标签、属性、事件、指令、插值表达式、HTML 注释和内联 WXS。WXSS 复用 CSS 高亮，支持选择器、`@import` 和 `rpx`。独立 WXS 复用 JavaScript 高亮。JS、TS、JSON、HTML 和 CSS 保留原有文件关联。

颜色随编辑器主题变化。未闭合的输入和复杂正则可能影响附近的着色。模板字符串整体着色。WXML 每次最多返回 20 万个高亮标记。

## 构建与复验

请在干净的 0.1.0 源码目录中使用 Rust 1.98、`wasm32-wasip2` 目标和 [openidea-plugin](https://openidea.sh/en/plugins/quickstart) 0.1.63。Cargo 在 `Cargo.toml` 和 `Cargo.lock` 中将 [OpenIDEA SDK](https://github.com/l0ng-ai/openidea/commit/7e204e15aed6c2305d36e565c8133a2b03639484) 固定到指定 Git 提交。SDK crate 版本为 0.1.0，WIT API 版本为 1.26.0。首次构建需要访问 GitHub 和 crates.io。编辑器测试需要 Node.js 24、npm、curl 和 unzip。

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

这些命令生成未签名的本地测试包。测试脚本在临时目录下载编辑器源码和依赖，检查包内 WASM、UTF-8 范围和编辑器样式。在 Unix 上可将 `OPENIDEA_SOURCE` 设为解压后的 [OpenIDEA v0.1.63 源码](https://github.com/l0ng-ai/openidea/tree/v0.1.63)目录，再运行 `python3 tests/host/run.py "$OPENIDEA_SOURCE"`。这项可选的[宿主集成测试](tests/host/run.py)会在临时目录编译 Wasmtime 运行时，验证授权、拒绝授权、未保存缓冲区和跨文件跳转。

## 贡献

提交修改时请附上最小复现示例和对应的回归测试。可在编辑器中打开[示例](fixtures/expressions.wxml)和[边界样例](fixtures/boundaries.wxml)，检查注释快捷键、浅深色主题对比度和编辑恢复。

## 许可

采用 [Apache-2.0](LICENSE)。第三方组件的许可与归属见 [NOTICE](NOTICE)。
