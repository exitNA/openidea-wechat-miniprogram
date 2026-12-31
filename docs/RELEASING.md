# GitHub 发布

当前发布未签名的 `.oiplugin` 和同名 `.sha256`。SHA-256 校验文件完整性，不能证明发布者身份。仅信任来源时才确认安装。正式发布走受保护的标签和人工审批。管理员核实下文所有保护前，保持 Release 工作流停用。不得绕过审批或并行手动发布。

## 构建与打标

- 先在分支和 PR 通过 CI。Ubuntu 24.04 使用 Python 3.11+、Rust 1.98.0、wasm32-wasip2、Node 24.18.1、插件 Cargo.lock、裁剪宿主的 `tests/host/Cargo.lock` 和 `tests/package-lock.json`。SDK、编辑器和宿主共用 [OpenIDEA v0.1.63 提交](https://github.com/l0ng-ai/openidea/tree/7e204e15aed6c2305d36e565c8133a2b03639484)，对应 Plugin API 1.26.0。Cargo 直接锁定 Git rev，禁止跟踪 main。升级时一起复核 SDK rev、锁文件、CLI 摘要、引擎兼容范围及宿主回归。更新宿主锁时，在与 `tests/host/run.py` 相同的临时裁剪工作区放入官方 Cargo.lock，运行 `cargo metadata --format-version=1` 裁剪后复核差异，将结果保存到 `tests/host/Cargo.lock`。宿主测试始终使用 `cargo run --locked`。
- 分支 push 和 PR 执行格式、Clippy、Rust 单测、路径重映射、WASM 构建、官方 check/pack、包内容和编辑器渲染断言、宿主定义跳转回归。CI 不接收签名密钥。发布前手动在目标 IDE 复验安装、亮暗主题、定义跳转与拒绝权限场景，确认更新说明、版本和实际构建一致。
- 仅从已审核、已合并、工作树干净的 main 创建全新稳定标签。完成最终审查后才能打标签。标签严格为不低于 `v0.1.0` 的 `vX.Y.Z`，去掉小写 v 后必须等于两份清单版本，无前导零、预发布或构建后缀。先确认目标标签和 Release 未使用。

```sh
git switch main
git pull --ff-only
test -z "$(git status --porcelain)" || exit 1
test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" || exit 1
git log -1 --oneline
PACKAGE=$(python3 scripts/ci.py package) || exit 1
VERSION=${PACKAGE#exitna.wechat-miniprogram-}
VERSION=${VERSION%.oiplugin}
git tag -a "v$VERSION" -m "Release $VERSION" HEAD && git push origin "refs/tags/v$VERSION"
```

## 审批前验包

1. 核对受保护的版本标签、源码提交、成功的标签 CI 运行编号及尝试次数。下载该次 `tested-<commit>-<attempt>-<tag>` 制品，核对制品摘要。解压到对应提交的干净工作树 `dist/`，使用原始包，禁止重新打包。标签 CI 制品保留一天。
2. 核对插件 ID、版本、文件清单和权限。执行下列检查，并在干净的 IDE 配置中测试安装及拒绝权限后的行为。

```sh
PACKAGE=$(python3 scripts/ci.py package) || exit 1
export PACKAGE
python3 scripts/ci.py verify || exit 1
(cd dist && openidea-plugin check "$PACKAGE" && shasum -a 256 "$PACKAGE" > "$PACKAGE.sha256")
```

3. 批准前再次核对远端标签指向审核通过的提交，确认没有同名 Release 或草稿。发布后在空目录重新下载两份文件，运行 `shasum -a 256 -c "$PACKAGE.sha256"` 并与原件比对。禁止移动标签、替换资产或覆盖 Release，修正请递增版本。

## 审批后自动发布

管理员必须先在 GitHub 配置下列保护，YAML 无法代为启用。

- 默认分支为受保护的 `main`，要求通过 PR 合并，并将 GitHub Actions 的 `test` 设为必需检查，禁止强推和删除。限制 `v*` 标签创建者，禁止更新、删除和绕过规则。
- 为 `release` 环境只允许 **branch main**，设置独立 Required reviewers，启用 Prevent self-review，关闭管理员绕过，禁止自动审批。完成核查后才可启用 Release 工作流。该工作流不接收签名密钥。

受保护标签通过 CI 后，由默认分支的 Release 工作流读取本仓库同一次标签运行的制品。审核人先核对上面的安装测试、提交和制品，再批准。下载前和发布前均要求存在独立人工批准记录，且受保护的 main、远端标签、受测提交和本地 HEAD 完全一致。发布完成前请勿推进 main。遇到已有 Release、草稿或 API 错误立即停止。若失败，先核清远端状态，确认从未创建 Release 后重跑整次标签 CI 并重新审批，禁止复用旧审批。发布后按上文复验。

## 桌面验收

在独立的 OpenIDEA 0.1.63 用户配置中安装受测包，打开 `fixtures/shop`。已有实例会接收新窗口请求，先确认不会影响日常工程。

- 拒绝项目读取，检查 WXML 高亮、插件图标和亮暗主题。此时插件不应提供跨文件定义。
- 允许项目读取，在 `mini/pages/home.wxml` 对 `submit`、`user.name` 中的 `name`、`x-item` 和 `./cart` 分别执行「转到定义」。应依次定位到 `home.ts` 的方法和字段、`mini/ui/item.wxml` 和 `mini/pages/cart.wxml`。用编辑器历史返回。
- 在 `home.ts` 对 `/pages/cart` 验证页面跳转。若有动态服务绑定或复杂类型，核对插件没有跳到无关同名字段。

## 首次申请官方市场

[官方规则](https://github.com/l0ng-ai/openidea-plugins#publishing-a-plugin)要求公开源码、开源许可和发布者签名。确认前缀 `exitna` 未被占用、GitHub 所有者为 `exitNA`。复核分类 `languages`、`frameworks` 和可选的 `project.read`。以下操作只在可信本地环境执行，使用 Python 3.11+ 和核验过的官方 `openidea-plugin`。禁止将私钥放进仓库、CI、日志或 PR。

**密钥只创建一次。** 先向所有者确认是否已有专用密钥及备份。已有则使用已登记或独立留存的公钥，禁止重新生成。仅在确认首次创建后执行以下命令。将私钥加密离线备份，分开保管公钥。丢失密钥应联系市场维护者撤销。

```sh
set -eu
umask 077
keys="$HOME/.config/openidea/publishers/exitna"
mkdir -p "$(dirname "$keys")"
mkdir -m 700 "$keys"
openidea-plugin keygen "$keys/exitna.key"
chmod 600 "$keys/exitna.key"
```

将输出中 `public key:` 后的 **公钥** 单独一行保存到同目录的 `exitna.pub`。不要复制私钥文件内容。

**离线签名。** 在审核通过的标签源码根目录执行。按上文还原并校验标签 CI 的原包，保留该未签名包与校验文件。签名副本只使用原包解出的文件，不重新编译。脚本核对除签名外的每个字节，用独立公钥运行官方 `index` 验签，最后生成签名包的 SHA-256 和首次登记草稿。

```sh
set -eu
umask 077
keys="$HOME/.config/openidea/publishers/exitna"
PACKAGE=$(python3 scripts/ci.py package)
export PACKAGE
python3 scripts/ci.py verify
(cd dist && shasum -a 256 -c "$PACKAGE.sha256")
stage=$(mktemp -d "$HOME/openidea-release.XXXXXXXX")
unzip -q "dist/$PACKAGE" -d "$stage/files"
asset="${PACKAGE#exitna.}"
openidea-plugin pack "$stage/files" --publisher exitna --key "$keys/exitna.key" --out "$stage/$asset"
python3 scripts/marketplace.py "$stage/$asset" "$keys/exitna.pub" "$stage/review"
(cd "$stage/review" && shasum -a 256 -c "$asset.sha256")
printf '%s\n' "$stage/review"
```

**提交前。** 先独立复审签名包和公钥，再由所有者单独批准将 `wechat-miniprogram-<版本>.oiplugin` 及同名校验文件作为新增资产附到该版本 Release。不得替换已有资产或绕过保护。若仓库禁止追加资产，先停止并调整发布方案。未登记的签名可能被 IDE 拒绝安装。

从公开 Release 重新下载签名资产，比对原件及 `review/plugins/exitna.wechat-miniprogram.toml` 的 URL 和 SHA-256。未核验前不要提交。首次 PR 只含该条目及 `review/publishers/exitna.toml`，附源码提交、构建方法、授权理由和测试结果。后续版本追加版本记录，保留已有密钥与兼容版本。官方 CI 还会使用最新 CLI 复核。合并并更新索引后从 Available 验证安装。


### Refresh official WeChat API documentation

`python3 scripts/sdk.py --latest` reports the published npm version and integrity. To update, pin the reviewed version and SHA-512 integrity in `scripts/sdk.py`, update `BUNDLED_VERSION` in `src/sdk/mod.rs`, run `python3 scripts/sdk.py`, check the MIT license in NOTICE and run the full CI checks. No update automatically publishes a plugin release.

The extractor indexes official linked entries of the global `Wx` interface. It does not infer undocumented versions, instance-method signatures, or project type information; at runtime it uses a readable project-local package when available, otherwise labels the bundled snapshot. No network access or dependency execution is used by the plugin. SDK hover uses bounded lexical recognition of the global wx receiver, not a full JS/TS type checker: ambiguous syntax, unrecognized regular-expression contexts, or a local binding/write to wx anywhere in the document can conservatively suppress the hover.
