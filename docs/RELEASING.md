# 发布与上架

## GitHub 手动发布（未签名）

1. 从通过 CI 的提交创建受保护的新版本标签。禁止移动或删除已发布标签。手动发布和自动签名发布不能同时运行。
2. 核对标签提交、成功的 CI 运行编号、尝试次数和制品摘要。解压该次运行的 `tested-<commit>-<attempt>-<tag>` 制品，使用原始 `.oiplugin`。检查插件 ID、版本、文件清单、权限与源码一致，执行 `openidea-plugin check`，在干净配置中测试安装和权限确认。
3. 在安装包目录执行 `shasum -a 256 "$PACKAGE" > "$PACKAGE.sha256"`，其中 `PACKAGE` 是安装包文件名。仅附上安装包和同名校验文件。说明未签名、需要用户确认来源及可选权限。发布后重新下载并比对两份文件。已发布版本有误时递增版本。
4. SHA-256 可用于校验文件完整性，不能证明发布者身份。未签名包不适用于官方市场。未登记的发布者签名可能导致已加载官方索引的 IDE 拒绝安装。

## 自动签名发布与官方市场
以下仅适用于另行配置的签名发布。自动工作流不会向[官方插件仓库](https://github.com/l0ng-ai/openidea-plugins#publishing-a-plugin)提交 PR。

## 首次准备

1. 在官方仓库和待审 PR 中核对 `publishers/exitna.toml`、`plugins/exitna.wechat-miniprogram.toml` 及前缀占用情况。确认 GitHub 账号为 `exitNA`，遇到占用先联系维护人。源码仓库须公开，保留 Apache-2.0 LICENSE、第三方 NOTICE 和完整可构建源码。README 要说明功能、可选项目读取权限的用途和拒绝后的行为，尤其解释任何高风险权限。
2. 确认插件 ID 为 `exitna.wechat-miniprogram`，分类有效，版本与 Cargo.toml 一致。升版时检查 `tests/host/run.py` 使用的包名与本次实际产物一致，避免误测旧包。
3. 使用可信 Linux x86_64 环境和[官方 v0.1.63 CLI](https://github.com/l0ng-ai/openidea/releases/tag/v0.1.63)，核对压缩包 SHA-256 与 `scripts/ci/cli.sh` 一致。若尚无发布者密钥，由持有人在仓库外的安全目录设置 `umask 077`，仅执行一次 `openidea-plugin keygen exitna.key`，记录打印的 Ed25519 公钥。私钥文件应为 600，离线加密备份，禁止入库、贴到日志、放入缓存或上传为制品。
4. **以下 GitHub 设置必须由仓库管理员完成，YAML 不会创建这些保护。** 将默认分支设为 `main`，要求 PR 独立审查、CI 通过，禁止强推和删除，尤其审查工作流、构建脚本和锁文件。对 `v*` 标签启用规则集，限制创建者并禁止更新和删除。不要授予能改写版本标签的绕过权限。
5. 在 GitHub Settings → Environments 配置 `release`，部署来源只允许 **branch main**，不允许标签或其他分支。设置独立的 Required reviewers，启用 Prevent self-review，关闭 Allow administrators to bypass configured protection rules，禁止自动审批。未核实这些保护前不要配置密钥或推送正式标签。将私钥文件原文作为该环境的 Secret `OPENIDEA_PLUGIN_SIGNING_KEY`，对应公钥作为该环境的变量 `OPENIDEA_PLUGIN_PUBLIC_KEY`。勿在仓库或组织层面保存同名私钥。只有签名步骤接收私钥，缺任一项均不会发布。

## 构建与发布

- 先在分支和 PR 通过 CI。Ubuntu 24.04 使用 Rust 1.98.0、wasm32-wasip2、Node 24.18.1、插件 Cargo.lock、裁剪宿主的 `tests/host/Cargo.lock` 和 `scripts/ci/package-lock.json`。SDK、编辑器和宿主共用 [OpenIDEA v0.1.63 提交](https://github.com/l0ng-ai/openidea/tree/7e204e15aed6c2305d36e565c8133a2b03639484)，对应 Plugin API 1.26.0。Cargo 直接锁定 Git rev，禁止跟踪 main。升级时一起复核 SDK rev、锁文件、CLI 摘要、引擎兼容范围及宿主回归。更新宿主锁时，在与 `tests/host/run.py` 相同的临时裁剪工作区放入官方 Cargo.lock，运行 `cargo metadata --format-version=1` 裁剪后复核差异，将结果保存到 `tests/host/Cargo.lock`。宿主测试始终使用 `cargo run --locked`。官方仓库还会用最新 IDE 校验。
- 分支 push 和 PR 执行格式、Clippy、Rust 单测、路径重映射、WASM 构建、官方 check/pack、包内容和编辑器渲染断言、宿主定义跳转回归。CI 不接收签名密钥。发布前手动在目标 IDE 复验安装、亮暗主题、定义跳转与拒绝权限场景，确认更新说明、版本和实际构建一致。
- 仅从已审核、已合并、工作树干净的 main 创建全新稳定标签。完成最终审查后才能打标签。标签严格为不低于 `v0.1.0` 的 `vX.Y.Z`，去掉小写 v 后必须等于两份清单版本，无前导零、预发布或构建后缀。先确认目标标签和 Release 未使用。

```sh
git switch main
git pull --ff-only
git status --short
test "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" || exit 1
git log -1 --oneline
PACKAGE=$(python3 scripts/ci/package.py) || exit 1
VERSION=${PACKAGE#exitna.wechat-miniprogram-}
VERSION=${VERSION%.oiplugin}
git tag -a "v$VERSION" -m "Release $VERSION" HEAD && git push origin "refs/tags/v$VERSION"
```

- 受保护的版本标签触发完整 CI，仅成功的标签运行上传短期未签名包。默认分支上的 Release 工作流通过 [workflow_run](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_run) 接手。只有本仓库指定 CI 的 push 成功、受测提交仍是 main 最新提交，且同一次运行存在对应版本的制品，才会请求环境审批。普通分支和 PR 不产生发布制品。
- 审批人核对原始 CI、标签、提交及工作流。签名任务只检出默认分支触发时的提交。在下载制品前、签名前和创建 Release 前均要求受保护的远端 main、远端标签解引用后的提交、工作流提交、受测提交和本地 HEAD 完全一致，并排除同名 Release 或草稿。发布完成前请勿推进 main。签名后逐文件比对，运行 CLI check 和基于预期公钥的 index 验签。只附加签名包和同名 `.sha256`。已有 Release 不覆盖。失败先核对远端、草稿和资产状态，确认尚未创建才重跑全部任务。已公开版本有误时递增版本，禁止移动标签或替换包。
- 下载两份发布资产，在干净目录运行下列检查。核对校验文件中的文件名和实际包，记录签名包的 64 位小写十六进制摘要。

```sh
sha256sum -c "$PACKAGE.sha256"
openidea-plugin check "$PACKAGE"
```

## 提交官方仓库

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
