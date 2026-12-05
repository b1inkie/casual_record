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
3. 明确确认发版后打 `vX.Y.Z` 标签并推送。`.github/workflows/release.yml` 在 Windows runner 跑 Rust 和前端测试，构建真正 release EXE、干净 ZIP，生成签名清单，发布附件。版本必须与 tag 相符；已存在 Release 不覆盖。
4. 附件仅为：`CasualRecord-portable-x64.zip`、`update.json`、`update.json.sig`；唯一给用户下载的软件包是 ZIP，后两项供更新器使用。
5. 手动 `workflow_dispatch` 只构建并上传 Actions artifact，不发布正式 Release。
6. 在真实旧版便携目录完成升级，核对配置、录像和新版本。只用 dev 模拟 UI 或临时替换助手，不可声称已完成真实线上升级。

本地签名清单：将私钥仅通过进程环境传入 `CASUAL_RECORD_UPDATE_PRIVATE_KEY`，执行 `node scripts/create-update-manifest.mjs --zip PATH --out release/update --notes CHANGELOG.md`。该命令签的是完整便携 ZIP，不代替正式构建，不覆盖用户录像。

兼容性：v0.1.1 已发布的程序仅接受 EXE 更新 URL，无法识别 ZIP 协议；需手动下载 ZIP、关闭程序并只替换 EXE 一次，之后可按 ZIP 协议自动更新。历史 Release 不改写，避免破坏已签名清单的对应关系；新的 Release 不再挂独立 EXE。

## 测试

- `cargo test --locked --manifest-path src-tauri/Cargo.toml`：签名/来源/版本/回滚/数据保留测试及已有回归。
- `npm run test:recording`：隔离浏览器 mock IPC 验证更新红点、无更新、确认、下载进度、错误、录制锁定、开发模式禁装和主题布局。
- `node scripts/test-portable-update.mjs`：临时自建 x64 测试程序，通过真实助手测试 ZIP 成功替换、签名错误、文件哈希错误、启动失败恢复、额外配置文件拒绝、暂存 EXE 注入拒绝及历史 EXE 协议兼容。需要当前 dev EXE、Windows .NET Framework compiler 和本地签名密钥；测试文件只在 TEMP，绝不替换用户 preview。
- 测试合成程序不能替代“已发布旧版 → GitHub 真实新版”的完整实机验收；首次 Release 后仍须单独做。
