# GitHub 发布

当前发布未签名的 `.oiplugin` 和同名 `.sha256`。SHA-256 校验文件完整性，不能证明发布者身份。仅信任来源时才确认安装。正式发布走受保护的标签和人工审批。管理员核实下文所有保护前，保持 Release 工作流停用。不得绕过审批或并行手动发布。

## 构建与打标

- 先在分支和 PR 通过 CI。Ubuntu 24.04 使用 Rust 1.98.0、wasm32-wasip2、Node 24.18.1、插件 Cargo.lock、裁剪宿主的 `tests/host/Cargo.lock` 和 `scripts/ci/package-lock.json`。SDK、编辑器和宿主共用 [OpenIDEA v0.1.63 提交](https://github.com/l0ng-ai/openidea/tree/7e204e15aed6c2305d36e565c8133a2b03639484)，对应 Plugin API 1.26.0。Cargo 直接锁定 Git rev，禁止跟踪 main。升级时一起复核 SDK rev、锁文件、CLI 摘要、引擎兼容范围及宿主回归。更新宿主锁时，在与 `tests/host/run.py` 相同的临时裁剪工作区放入官方 Cargo.lock，运行 `cargo metadata --format-version=1` 裁剪后复核差异，将结果保存到 `tests/host/Cargo.lock`。宿主测试始终使用 `cargo run --locked`。
- 分支 push 和 PR 执行格式、Clippy、Rust 单测、路径重映射、WASM 构建、官方 check/pack、包内容和编辑器渲染断言、宿主定义跳转回归。CI 不接收签名密钥。发布前手动在目标 IDE 复验安装、亮暗主题、定义跳转与拒绝权限场景，确认更新说明、版本和实际构建一致。
- 仅从已审核、已合并、工作树干净的 main 创建全新稳定标签。完成最终审查后才能打标签。标签严格为不低于 `v0.1.0` 的 `vX.Y.Z`，去掉小写 v 后必须等于两份清单版本，无前导零、预发布或构建后缀。先确认目标标签和 Release 未使用。

```sh
git switch main
git pull --ff-only
test -z "$(git status --porcelain)" || exit 1
test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" || exit 1
git log -1 --oneline
PACKAGE=$(python3 scripts/ci/package.py) || exit 1
VERSION=${PACKAGE#exitna.wechat-miniprogram-}
VERSION=${VERSION%.oiplugin}
git tag -a "v$VERSION" -m "Release $VERSION" HEAD && git push origin "refs/tags/v$VERSION"
```

## 审批前验包

1. 核对受保护的版本标签、源码提交、成功的标签 CI 运行编号及尝试次数。下载该次 `tested-<commit>-<attempt>-<tag>` 制品，核对制品摘要。解压到对应提交的干净工作树 `dist/`，使用原始包，禁止重新打包。标签 CI 制品保留一天。
2. 核对插件 ID、版本、文件清单和权限。执行下列检查，并在干净的 IDE 配置中测试安装及拒绝权限后的行为。

```sh
PACKAGE=$(python3 scripts/ci/package.py) || exit 1
export PACKAGE
python3 scripts/ci/verify.py || exit 1
(cd dist && openidea-plugin check "$PACKAGE" && shasum -a 256 "$PACKAGE" > "$PACKAGE.sha256")
```

3. 批准前再次核对远端标签指向审核通过的提交，确认没有同名 Release 或草稿。发布后在空目录重新下载两份文件，运行 `shasum -a 256 -c "$PACKAGE.sha256"` 并与原件比对。禁止移动标签、替换资产或覆盖 Release，修正请递增版本。

## 审批后自动发布

管理员必须先在 GitHub 配置下列保护，YAML 无法代为启用。

- 默认分支为受保护的 `main`，要求通过 PR 合并，并将 GitHub Actions 的 `test` 设为必需检查，禁止强推和删除。限制 `v*` 标签创建者，禁止更新、删除和绕过规则。
- 为 `release` 环境只允许 **branch main**，设置独立 Required reviewers，启用 Prevent self-review，关闭管理员绕过，禁止自动审批。完成核查后才可启用 Release 工作流。此流程不使用签名密钥。

受保护标签通过 CI 后，由默认分支的 Release 工作流读取本仓库同一次标签运行的制品。审核人先核对上面的安装测试、提交和制品，再批准。下载前和发布前均要求存在独立人工批准记录，且受保护的 main、远端标签、受测提交和本地 HEAD 完全一致。发布完成前请勿推进 main。遇到已有 Release、草稿或 API 错误立即停止。若失败，先核清远端状态，确认从未创建 Release 后重跑整次标签 CI 并重新审批，禁止复用旧审批。发布后按上文复验。

## 可选的官方市场上架（另行审核）

当前未签名包不能用于[官方插件仓库](https://github.com/l0ng-ai/openidea-plugins#publishing-a-plugin)。如将来单独批准上架，先核实 `exitna` 前缀、公开源码和开源许可，按官方规则准备 Ed25519 发布者密钥及独立的新签名版本，检查签名与安装兼容性。不要给既有版本补签或替换下载资产。未登记的发布者签名可能导致 IDE 拒绝安装。

由所有者 fork 官方仓库并新建分支。首次新增以下两个文件，替换占位符及示例版本。URL 指向公开 Release 的签名包，区分大小写。

`publishers/exitna.toml`

```toml
name = "exitNA"
owners = ["exitNA"]
keys = ["<ED25519_PUBLIC_KEY_BASE64>"]
revoked-keys = []
```

`plugins/exitna.wechat-miniprogram.toml`

```toml
repository = "https://github.com/exitNA/openidea-wechat-miniprogram"

[[versions]]
version = "<VERSION>"
package = "https://github.com/exitNA/openidea-wechat-miniprogram/releases/download/v<VERSION>/exitna.wechat-miniprogram-<VERSION>.oiplugin"
sha256 = "<SIGNED_PACKAGE_SHA256>"
```

向上游 main 发 PR，附源码提交、构建步骤、授权理由、许可和测试结果。官方 CI 会下载包、核对 SHA-256、用最新 CLI 检查并验证签名。首次上架由维护人审核源码与权限，检查通过后等待维护人合并、索引更新，再从 Available 验证安装。后续由已有 owner 追加 `[[versions]]`，保留旧 API 可用的版本。轮换密钥先按[官方规则](https://github.com/l0ng-ai/openidea-plugins#rules)登记新公钥并保留旧公钥。丢失私钥立即联系维护人申请撤销。
