# 轻录 · 架构约定

对照 `D:/ai/dst_asset_view` 的职责分层和标准 Tauri 开发链路整理。产品仍为 Windows 便携 EXE/ZIP；配置、缓存和默认录像随程序目录携带。

## 分层

- `src/core/settings.ts`：纯 TypeScript 配置模型、默认值、参数范围和摘要。不依赖 React、Tauri 或 DOM。
- `src/core/themes.ts`、`src/themes.css`：五套主题的类型/清单与语义颜色令牌。APOLLO 用中性黑色分层（主画布 #080808、卡片 #161616、控件 #202020），银灰文字与金色（#e0b64d / #c79b38）点缀；录制选项为独立面板，勾选框使用金色，分区线和保存位置保留短金线。太阳射线、静态刻度、选中短线、菱形标记与局部角标代替重复金框；不铺金色背景、不染正文、不加大面积渐层或光晕。录制刻度 SVG 仅在 APOLLO 下挂载，作为静态装饰设置 aria-hidden 和 pointer-events:none；其他细节限定到该主题，其他配色保持原样。
- `src/settings/ThemeDialog.tsx`：主题预览和单选，复用通用 Dialog 的关闭与焦点行为。
- `src/desktop/bridge.ts`：集中封装 Tauri IPC、版本读取、目录浏览和保存目录打开；不管理界面状态。
- `src/settings/useRecorderSettings.ts`：加载配置、串行保存队列、保存状态和错误处理。只提交完整、有效的配置快照。
- `src/layout/AppLayout.tsx`：应用头部、底部及布局。
- `src/recording/RecordingWorkspace.tsx`：录制范围、音频选项、输出位置和当前参数摘要。
- `src/settings/SettingsDialog.tsx`：帧率、编码策略、画质或目标比特率、鼠标选项与默认恢复。
- `src/ui`：通用开关和数值输入控件。数值输入保留编辑草稿，提交前校验；无效草稿不写入配置。
- `src/App.tsx`：组合布局、录制工作区、设置弹窗与设置 hook。
- `src-tauri/src/settings.rs`：Rust 配置结构、默认值、反序列化与参数校验。
- `src-tauri/src/portable.rs`：开发/发行目录定位、配置读取、损坏配置警告、互斥访问与临时文件替换保存。
- `src-tauri/src/commands.rs`：Tauri command 白名单，仅转换 IPC 调用，不承载界面或存储细节。
- `src-tauri/src/folders.rs`：只返回真实子文件夹和快捷位置，规范化 DOS/UNC 路径；新建只允许一个合法子目录且不覆盖已有条目。原生文件选择插件及其权限已移除。
- `src-tauri/src/lib.rs`：注册插件、状态与命令，在创建 WebView 前设置数据目录，再创建原生窗口。
- `src/update/`：独立更新 hook 和关于页，启动延迟检查/六小时复查，以版本事件驱动红点、确认和下载进度。
- `src-tauri/src/updater/`：`manifest.rs` 校验 Ed25519、SemVer、发布地址、文件大小/SHA-256/x64 PE；`mod.rs` 管状态、HTTPS 下载和录制互斥；`installer.rs` 为同一 EXE 的提前启动模式，在旧进程退出后替换 EXE，保留备份并验证新版初始化，失败尝试回滚。只更改唯一暂存目录及目标 EXE，不触及用户数据。公钥/仓库内置，私钥在仓库外和 GitHub Actions Secret。见 `docs/releases.md`。

录制能力在 `src-tauri/src/recording/`：`targets.rs` 枚举显示器和窗口；`region.rs` 为原生框选遮罩；`capture.rs` 在独立线程用 WGC free-threaded frame pool 采集；`audio.rs` 用 WASAPI loopback/输入设备捕获并混合 PCM；`encoder.rs` 用 Media Foundation 编码 H.264 并复用 MP4。`mod.rs` 负责单会话生命周期、暂停时钟、状态事件和临时文件收尾。视频帧不经过 JSON IPC，前端只消费约 4 Hz 的状态事件。
`recorder-state` 的 `fileSizeBytes: number | null` 来源于 Rust 文件 metadata：周期更新当前 `.partial.mp4` 大小（包括暂停），收尾后读取正式 MP4 最终大小，异常退出读取保留文件大小。新会话重置为空，不能读取时保持 unknown 而非伪造 0。前端 `formatFileSize` 使用十进制文件单位，工具栏及结果条同步展示，不新增每帧 IPC，也不为刷新大小强制 Flush 编码器。

左侧“设置”页 `AutomationSettings.tsx` 持久化 `autoStop`（旧配置默认禁用）：单选 disabled/duration/size/silence，分别保存 seconds / sizeMb / silenceSeconds；action 为 stop 或 restart。`auto_stop.rs` 校验范围、判断触发和 −50 dBFS 峰值静默（混音后所有声道低于阈值才累计，暂停不累计）。禁音源时不能启用静默开录。时长按排除暂停的活动时钟；大小读取当前文件真实长度，编码缓存/Finalize 可能超出阈值。

`segment.rs` 管每段独立 Encoder、相对音视频时间戳、partial→正式 MP4 命名；自动续录不重启 WGC/音频设备，切换输出编码器并重置每段条件。手动停止、采集结束和任何错误不续录；原生状态 stopReason/segmentIndex 告知原因与段序号。Finalize/新编码器协商目前在录制线程串行执行，切换期间存在延迟及帧/音频缺口风险，不承诺逐帧/逐采样无缝；长录和真实音频跨段仍需专门验收。合成像素测试已覆盖时长自动停止、连续创建三段和手动停止，各段分别解码。输出恢复默认仅改视频音频参数，不重置自动规则、路径、快捷键和用户预设。

`region_frame.rs` 在所选显示器上创建常驻原生框体：28px 标题栏可移动，四边/四角可拖动缩放并显示对应鼠标指针；标题尺寸随实际裁切更新，松开鼠标后用原有 `recorder-region` 事件同步 React。调整固定对侧边缘、限制在当前显示器内，最小 2×2 像素，负坐标显示器按物理像素计算。窗口形状仅包含细边框、标题与八个调整手柄，中央内容可点击穿透；贴屏幕边缘时手柄移入可见范围，小选区也不产生整块遮挡。标题根据空间放在上/下方，整屏选区时覆盖顶部但不偏移真实裁切。选区显示阶段保持 `WDA_NONE`，不能提前捕获排除而让远程查看端看不到框体。录制时 RAII lease 同时锁住移动和缩放，设置 `WDA_EXCLUDEFROMCAPTURE`（不支持则临时隐藏）；停止/出错时恢复 `WDA_NONE` 及编辑能力。框体只作会话 UI，不写入设置；原生回归覆盖八向缩放、极端位移与最小尺寸、贴边手柄命中、点击穿透形状、裁切对齐及选择/录制/恢复的捕获属性。

`src/core/recording.ts` 定义状态和目标契约；`src/recording/useRecording.ts` 集中订阅、命令、目标/设备选择、快捷键和录制中锁定。`revision` 单调递增，防止异步快照覆盖更新的事件。浏览器预览不启动录制、不伪装原生设备；隔离浏览器测试使用显式 mock IPC，不能代替真实 WGC 验收。

`src-tauri/src/recording/window_picker.rs` 提供窗口模式的点选目标；主窗口临时隐藏，原生遮罩识别真实窗口 Z 序，悬停显示边框，单击选中，Esc/右键取消且不向目标窗口透传点击。

`src-tauri/src/folders.rs` 与 `src/settings/FolderPickerDialog.tsx` 提供主题化目录选择器：浏览磁盘、输入路径、新建文件夹和快捷位置。浏览/取消不保存配置，确认后才经原有保存队列写入 `outputDirectory`。

快捷键配置持久化 `recordHotkey`、`pauseHotkey` 及启用状态。前端编辑器只接受 Ctrl/Alt/Shift 组合和标准键名，保存由原生注册事务执行；冲突时恢复旧绑定，不保存新值。两项快捷键不能相同，F12、Alt+F4 等系统保留组合拒绝。

## 录制参数契约

配置仍使用 camelCase JSON，已有键和品质档位保持兼容：

| 字段 | 含义 | 默认值 | 有效值 |
| --- | --- | --- | --- |
| `frameRate` | 目标帧率 | `30` | 1–240 之间的整数 |
| `rateControl` | 编码优先策略 | `quality` | `quality` / `bitrate` |
| `quality` | 品质优先的画质档位 | `balanced` | `compact` / `balanced` / `high` |
| `bitrate` | 码率优先的目标比特率，单位 bit/s | `12000000` | `100000`–`500000000` |

界面统一以 kbps 编辑和显示码率，范围 100–500000 kbps，默认 12000 kbps；乘以 1,000 并四舍五入到整数 bit/s 保存。两种策略保留各自的参数，切换不会清除另一种策略的选择。旧配置没有 `rateControl`、`bitrate` 时使用默认值，不改变原有帧率或画质。

帧率与码率在回车或失去焦点时提交；空值、越界和小数帧率均保留为无效草稿并提示错误，不覆盖最后的有效设置。“完成”会阻止带无效数值的弹窗提交；恢复默认会清除草稿错误。

录制时将参数交给真实编码器：`qualityValue` 为可空整数 0–100，直接传给 Media Foundation `CODECAPI_AVEncCommonQuality`；旧配置和旧用户预设缺少或为空时按 quality 档位映射 55/75/90，默认仍为 75。前端快捷档位与数值输入同步，主界面和预设摘要显示 Q 值；预设应用时规范化旧字段，避免继承上一个自定义值。Q 不是画质百分比或 CRF，100 不是无损，不能跨编码器推算文件大小。码率优先仍设置 CBR 与目标 bit/s；静态画面按指定 FPS 复制末帧，避免只按画面变化写帧造成时长缩短。时间戳来自排除暂停时间的单调时钟，不包含 MP4 收尾耗时。分辨率为所选目标或裁切区域，奇数宽高仅在右侧/底部补到偶数。

`videoCodec` 支持 `h264`（旧配置/旧预设默认）和 `h265`，对应真实 Media Foundation subtype `MFVideoFormat_H264` / `MFVideoFormat_HEVC`，profile 分别为 High / Main 8-bit。内置「小段演示」替代原「交付 / 演示」，固定为 H.265／hardware／30 FPS／品质优先 Q25（quality=compact），保留备用码率 500 kbps，音频 AAC／96 kbps／立体声／44100 Hz；只应用输出参数，不更改目录、快捷键、采集模式或自动结束规则。`VideoCodecSetting.tsx` 通过带 `encoderMode` 的 `recording_video_codecs` 调用 `recording/codecs.rs`，用临时 MP4 和合成帧按格式、策略、编码方式分别检测，返回实际 encoder 信息；临时文件测试后删除。能力失败明确提示，不将 H.265 回退成 H.264，也不保存无效编码方式。基础探测不保证所有尺寸/音频组合支持。品质/码率参数通过 SetInputMediaType 的 encoding attributes 在协商阶段传入，同时通过 ICodecAPI 设置，防止 BeginWriting 重配时恢复默认值。

内置「交付视频」另存当前输出参数为 H.265／hardware／50 FPS／码率优先 4000 kbps，保留备用 Q25（quality=compact），音频 AAC／128 kbps／立体声／44100 Hz；与「小段演示」并列，二者独立应用和匹配选中状态。

`encoderMode` 在 Settings/OutputParams/UserPreset 中为 `auto`（旧数据默认）／`hardware`／`software`。`encoder_backend.rs` 统一处理选择和核实：auto 先尝试硬件，失败才尝试软件并保留失败原因；另外两种是严格模式，不互相回退。硬件模式启用 MFT 并绑定 D3D11/DXGI manager，关闭时保留对应设备直到 writer 释放；软件模式不允许硬件 MFT。BeginWriting 后从 IMFSinkWriterEx 枚举实际视频编码 transform，通过硬件 URL、标志和 MFT catalog/CLSID 核实身份；缺少身份属性的内置软件 MFT 以实际 COM 实现匹配枚举工厂，不能凭选择值或格式臆造名称。身份不明或与严格模式不符则报错。

`recorder-state.encoder` 为可空的真实 EncoderInfo（name/hardware/clsid/requested/fallbackReason），新会话清空、协商完成及每次分段后更新，最终结果保留。界面显示实际硬件/软件与名称，自动回退有明确标记。像素读回和 BGRA→NV12 仍走 CPU，不宣称全程 GPU 零拷贝。`scripts/test-encoder-modes.ps1 -Ffmpeg <test-only exe>` 编码 12 个格式/方式/策略组合并逐个完整解码本机可用成片，不采集用户桌面、不修改录制配置，FFmpeg 仅为测试工具。
当前输出容器为 MP4，已在本机用合成色条和 440 Hz 音调验证 H.264 + AAC（30 FPS / 44.1 kHz / 立体声）可解码，以及品质优先可编码。MP3/Opus 和非标准采样组合由本机编码器决定；不支持时明确报错，不换成其他格式。保存时先创建唯一 `.partial.mp4`，Finalize 成功后重命名为正式 `.mp4`；失败保留有内容的临时文件，不覆盖已有录像。

音频能力通过 `recording_audio_formats` → `audio_formats.rs` 调用 MFTranscodeGetAudioOutputAvailableTypes，按格式/采样率/声道列出真实码率组合，并以短合成 MP4 检查音频格式与容器是否兼容，不能把“系统存在 MP3 编码器”当作“MP4 可录 MP3”。`AudioSettingsFields.tsx` 根据组合联动筛选；切换格式/声道/采样率造成参数调整时明确提示。开录前在创建/公布临时文件之前再次校验，不支持时报音频组合及可用码率，不再笼统归因 H.265。当前机器 AAC 44.1/48 kHz 单/双声道枚举到 96/128/160/192 kbps；64/256/320 在实际 1342×786、40 FPS H.265 录制参数下复现 0xC00D36B4。能力以本机探测为准，不写死此机器结果为跨设备规则。

Windows 锁屏/安全桌面不支持 WGC，启动前与采集中明确检查；不尝试解锁或绕过。实际画面、区域鼠标交互、物理设备混音和全局热键仍需在解锁的真实桌面完成验收。鼠标点击高亮、托盘尚未实现，界面不将点击效果标为可用。

## 主题偏好

`theme` 与录制设置一起保存，可选 `obsidian`（默认）、`paper`、`dusk`、`sand`、`apollo`。Rust 枚举拒绝未知值，旧配置缺少字段时自动补默认。切换仅更新主题，不改变输出参数、预设和保存目录；输出参数恢复默认也保留当前主题。桌面端沿用串行 IPC 保存，浏览器预览单独用 localStorage 保存主题，不写桌面配置。`App.tsx` 将所选主题写到 `html[data-theme]`，让原生 dialog 顶层和独立提示层同样继承配色；根页面背景仍保持透明，不影响窗口圆角。
## 开发启动

日常通过 Portkeeper 启停，项目 ID 为 `casual-record`。双击 `start.bat` 或执行 `npm run service:desktop`，由 `.dev-services/preview.mjs` 请求启动/复用 `preview`；管理器调用 `.dev-services/start.mjs`。

桌面入口准备 MSVC 环境，先启动 Vite，再以 `tauri dev --config` 注入同一端口的 devUrl/devCsp 并清空 beforeDevCommand，避免第二个 Vite。Portkeeper 先通过 `ports request` 申请命名端口，再携 lease 登记；当前 web/desktop 首选 3000/3001，入口只使用管理器传入的值，端口被占立即失败、不自行换号或杀进程。两服务可同时运行，不另造启动器。

React/CSS 由 Vite 热更新，Rust 由 Tauri 重新编译。Debug 使用项目根目录 `data/config.json`、`data/webview`、`data/Recordings`；编译缓存位于标准 `src-tauri/target/debug`。

## 便携发行

Release 数据路径独立于开发目录，始终由当前 EXE 所在目录推导：

```text
CasualRecord-portable-x64/
  CasualRecord.exe
  README.txt
  data/
    config.json
    webview/
  Recordings/
```

配置写入经过 Rust 校验、互斥锁、临时文件写入和替换；损坏配置保留原文件并提示。自选输出目录仍保存绝对路径。打包脚本只将 EXE 与 README 放入 ZIP，不附带本机配置或 WebView 缓存。

## 验证与发布顺序

1. `npm run build`：TypeScript 检查与前端构建。
2. `npm test`：Rust 参数范围、旧配置兼容、序列化、持久化、损坏文件保护和目录布局测试。
3. 先通过 Portkeeper 启动预览，再执行 `npm run test:ui`：使用临时 Chrome/Edge 会话检查真实 DOM 交互、非法输入、两种策略切换、默认恢复及最小宽度。
4. 本地桌面检查 IPC、原生路径和开发窗口行为。不要停止用户已有的 `preview` 或用其配置做破坏性回归。
5. 测试通过后，需要发布时再执行 `npm run portable`；功能修改不自动触发便携打包。

界面回归不依赖额外 npm 包，使用本机 Chrome/Edge 和 CDP。可通过 `CASUAL_RECORD_TEST_BROWSER` 指定浏览器，`CASUAL_RECORD_TEST_URL` 指定已有预览 URL。测试浏览器与临时配置目录在结束后清理，结果与截图写入 `release/qa`。
