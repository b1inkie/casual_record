# GitHub 发布与便携更新

## 仓库与用户行为

- 仓库：<https://github.com/b1inkie/casual_record>；正式分支 `main`。
- 只分发 Windows x64 便携 ZIP，不引入安装器、不单独上传 EXE；ZIP 内含 EXE 和说明。EXE 可重命名；更新替换当前运行的确切文件名。
- 首个正式发布版本为 `0.1.1`；`v0.1.0` 标签保留为失败构建记录，无正式附件。仅在用户授权发布后创建版本标签。
- 启动约 3 秒后检查最新正式 Release，再每 6 小时复查；关于页可手动重试。
- 有更新时侧栏「关于轻录」右上角红点保持，直到版本不再有更新；打开关于页不消除。
- 更新会下载、校验、提示并退出重启。录制中和开发预览不允许安装。

## 协议及安全边界

版本源：`https://github.com/b1inkie/casual_record/releases/latest/download/update.json`，配套 `update.json.sig`。

清单字段：`version`、`notes`、`publishedAt`、`platform=windows-x86_64`、`url`、`size`、`sha256`。Ed25519 对清单原始 UTF-8 字节签名，`.sig` 为 Base64。新发布地址为此仓库对应 `vVERSION/CasualRecord-portable-x64.zip`，长度和摘要都对应完整 ZIP。仅 HTTPS，重定向仅放行 GitHub 官方附件域名；限制大小为 128 MiB。应用内置公钥保存在 `src-tauri/update-config.json`。为读取历史清单保留旧 EXE 协议支持，但不再生成该附件。

签名检查在比较版本前执行；只接受更新的稳定 SemVer，不安装旧版本/同版本。先校验 ZIP 长度和 SHA-256，再检查归档内容：只允许 `CasualRecord-portable-x64/CasualRecord.exe`、`README.txt` 和可选的根目录项，拒绝额外文件、路径穿越、符号链接、重复项和超限解压。仅提取并校验 Windows x64 PE，绝不把整包解压到用户数据目录。TLS、文件哈希和签名职责不同，不能互相替代。

独立助手位于程序旁唯一 `.casual-update-*` 目录，包含 `helper.exe`、`package.zip`、签名清单、请求和 `previous.exe` 备份。它重新验签和校验 ZIP，从经过校验的字节创建 `next.exe`（已有同名暂存文件则拒绝），打开旧进程句柄，发送就绪标记，等待旧进程退出后只替换目标 EXE。新版原生窗口初始化后写入就绪标记；启动失败尝试恢复旧版并重启。错误留在暂存目录并在下次启动显示。该启动检查不等于长期功能健康检查。

不覆盖 `data/config.json`、WebView 数据、用户预设、Recordings 或外部录像目录。原文件无法移走、目录不可写、下载中断、签名错误时停止，不把半个文件当成功更新。新版失败后无法安全终止/恢复的极端情况保留 `previous.exe` 并给出错误，不能承诺覆盖所有系统故障的原子回滚。备份不自动删除，避免未验收就丢失旧版。

## 签名密钥

首次初始化用 `node scripts/setup-update-key.mjs`。私钥位于仓库外 `~/.casual-record/update-signing-private.pem`；必须备份，绝不提交或贴入日志。已部署后不要重新生成/替换密钥，否则旧版将拒绝新签名。公钥可以公开。

GitHub Actions Secret：`CASUAL_RECORD_UPDATE_PRIVATE_KEY`，值为完整 PEM 私钥。`scripts/configure-github-update-secret.mjs` 使用现有 Git credential helper，经校验的官方临时 GitHub CLI 把私钥写入加密 Secret；不输出凭据、不保存到仓库，不安装系统级 CLI。没有仓库管理员凭据时应由仓库管理员手动设置，不在客户端嵌入 PAT。

## 正式发布

1. 在 dev 模式完成测试；修改 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json` 版本并更新 `CHANGELOG.md`。
2. 提交并推送 `main`，确认 CI 签名 Secret 与内置公钥匹配。
3. 明确确认发版后优先使用本机缓存构建 `npm run portable`，签名、校验后上传 Release（先草稿、完整附件校验通过再发布）。云端 Windows 构建作为备选；`vX.Y.Z` 推送会触发 `.github/workflows/release.yml`，本地发布时需取消重复任务，避免竞争。版本与标签必须一致，已发布附件不覆盖。
4. 附件仅为：`CasualRecord-portable-x64.zip`、`update.json`、`update.json.sig`；唯一给用户下载的软件包是 ZIP，后两项供更新器使用。
5. 手动 `workflow_dispatch` 只构建并上传 Actions artifact，不发布正式 Release。
6. 在隔离便携目录完成原生端到端升级：实际检查、HTTPS 下载、签名验证、退出替换、重启和配置/录像比对。无需等待未来版本：可构建同一更新代码的低版本测试副本，升级到当前真实 GitHub Release。不发布假版本、不放宽 TLS/签名/来源校验；报告明确区分“降版本测试副本”与历史正式程序，不能把助手测试或 mock IPC 当作完整验收。

本地签名清单：将私钥仅通过进程环境传入 `CASUAL_RECORD_UPDATE_PRIVATE_KEY`，执行 `node scripts/create-update-manifest.mjs --zip PATH --out release/update --notes CHANGELOG.md`。该命令签的是完整便携 ZIP，不代替正式构建，不覆盖用户录像。

本地发布入口：已完成回归并提交后，运行 `npm run portable`；为提交建立对应标签并推送，再执行 `node scripts/publish-local-release.mjs vX.Y.Z`。脚本会取消该标签重复的云端任务，校验本地 EXE 版本/ZIP 内容、沿用原签名密钥，先上传草稿的三个附件再发布。随后执行 `node scripts/verify-published-release.mjs vX.Y.Z`，重新下载正式附件验签。脚本拒绝覆盖已有 Release，不输出凭据或私钥。

兼容性：历史 v0.1.1 程序仅接受 EXE 更新 URL，无法识别 ZIP 协议；需手动下载 ZIP、关闭程序并只替换 EXE 一次，之后可按 ZIP 协议自动更新。用户要求只保留当前下载入口，v0.1.1 Release 及附件已删除，源码提交和标签保留。新的 Release 不再挂独立 EXE。

## 测试

- `cargo test --locked --manifest-path src-tauri/Cargo.toml`：签名/来源/版本/回滚/数据保留测试及已有回归。
- `npm run test:recording`：隔离浏览器 mock IPC 验证更新红点、无更新、确认、下载进度、错误、录制锁定、开发模式禁装和主题布局。
- `node scripts/test-portable-update.mjs`：临时自建 x64 测试程序，通过真实助手测试 ZIP 成功替换、签名错误、文件哈希错误、启动失败恢复、额外配置文件拒绝、暂存 EXE 注入拒绝及历史 EXE 协议兼容。需要当前 dev EXE、Windows .NET Framework compiler 和本地签名密钥；测试文件只在 TEMP，绝不替换用户 preview。
- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/prepare-update-e2e.ps1`：将当前源码与已构建前端复制到被忽略的 `release/qa/update-e2e/source`，只调整副本版本元数据，生成 release 模式低版本程序。更新器、公钥、来源、TLS、签名和辅助进程代码保持不变；不重签正式包、不发布测试 Release。
- `node scripts/test-published-update.mjs`：在隔离目录运行上述原生程序，透过仅该测试 WebView2 的临时 CDP 端点点击真实前端，检查真实 native IPC、GitHub 更新发现/红点/确认、下载 ZIP、旧进程退出、新程序哈希、健康标记、实际重启版本、配置/预设/录像/缓存标记保留及同版本不再升级。无 mock IPC，不读取系统桌面，不停止用户 preview；报告与日志在 `release/qa/update-e2e/`。目标固定为已验签的 v0.1.2；未来版本复测需先更新目标和预期哈希。
- 当前宿主以管理员运行时，WebView2 150+ 会忽略 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 的调试端口。本测试通过 `scripts/update-e2e-launcher.cs` 创建普通完整性级别的受限测试进程，保留进程内环境继承，不写 HKLM/HKCU 策略、不启用全局远程调试，也不修改程序的 WebView/更新实现。
- 七场景助手安全测试与端到端成功路径互补。版本元数据降级副本可以在没有未来 Release 时验证当前完整更新机制，但不能声称历史 v0.1.1 支持 ZIP 协议。

### v0.1.2 原生完整更新验收

`release/qa/update-e2e/result.json` 已记录 **8 项通过**：同一更新代码、仅版本号降为 0.1.1 的 release 模式副本，从 GitHub 真实检查/下载 v0.1.2 ZIP，核对红点与确认界面，真实退出/助手替换/重启，重启后的 EXE SHA-256 与正式附件一致，关于页显示 0.1.2，再检查显示已是最新。配置文件、用户预设、主题、录像/缓存标记和用户 README 保留，用户 preview 未停，隔离测试进程通过 OS 关闭正常退出。此报告不是历史 v0.1.1 ZIP 兼容性声明。

验收另发现正式 v0.1.2 的标题栏最小化/关闭缺少显式 Tauri 权限，这不是更新安装失败。源码已在 `src-tauri/capabilities/default.json` 增加 `allow-minimize` / `allow-close`；旧版下载附件保持不变。端到端更新脚本把这项发布版缺陷单独记录，测试进程通过 OS `WM_CLOSE` 收尾，不把强杀当作正常关闭。用 `scripts/prepare-update-e2e.ps1 -WindowControls` 准备隔离修复构建，再运行 `node scripts/test-native-window-controls.mjs`，实际点击标题栏最小化与关闭的 **4 项验收通过**，进程退出码为 0，报告在 `release/qa/update-e2e/window-controls-result.json`。这项修复尚未包含在现有 v0.1.2 下载包中。

窗口权限修复随 v0.1.3 交付，v0.1.2 可从关于页自动更新。历史验收脚本固定目标为 v0.1.2，原测试记录保留，不将降版本测试副本误称为历史发布程序；后续版本通过发布后正式附件复核和对应原生按钮验收继续验证。
