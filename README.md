# 雨夜 · Rainy Night

在铺满落叶的人行道上看两辆车驶过。近处的树干挡住车灯，影子横穿湿砖，尾灯在树干另一侧闪了一下。约 8 秒后，街道暗下来，雨声和渐远的车声仍在继续。

**[在线体验 · Cloudflare Pages](https://rainy-night-demo.pages.dev/)**　打开后点击「播放原声」，建议戴耳机体验。

[![雨夜开场画面](docs/cover.jpg)](https://rainy-night-demo.pages.dev/)

## 本地运行

[从源码构建](#从源码构建)后，可在 `dist/` 中找到以下文件。预览和对照视频需要另行导出。

| 文件 | 用法 |
| --- | --- |
| Windows 单文件 `RainyNight.exe` | Windows x64 双击运行，默认播放原声 |
| Windows 便携包 `RainyNight-Windows-x64.zip` | 解压后运行 `RainyNight.exe`，附中文操作说明 |
| 离线网页 `RainyNight.html` | 在 Chrome 或 Edge 打开，点「播放原声」。旁边的扬声器按钮可静音进入 |
| 有声预览 `RainyNight-preview.mp4` | 20 秒，1920 × 1080，60 帧/秒，48 kHz 立体声 |
| 左右对照 `RainyNight-comparison.mp4` | 左侧为参考视频，右侧为程序输出，按各自第一帧对齐，共用演示的音轨 |
| 静态站点包 `RainyNight-Web.zip` | 用于静态服务器。解压到站点根目录，Wasm 的 MIME 类型为 `application/wasm` |

双击版自带全部素材。播放时无需联网、原视频、Python、Node 或 FFmpeg。

## 操作

移动指针可以唤出底部控制条。想看清树影，建议在 **2.4 秒**暂停。想看两辆车交错和湿砖反光，可以拖到 **3.7 至 5.2 秒**。约 **7.2 至 7.7 秒**，留意最右侧树干和地面。

| 操作 | 效果 |
| --- | --- |
| 空格、K 或单击画面 | 播放或暂停 |
| 拖动时间轴、← / → | 定位到任意时刻，或每次前后移动一秒 |
| M、↑ / ↓ | 切换静音，或每次调整 5% 音量 |
| S、Tab 或滑杆图标 | 音量、雨量、雾气、车灯、曝光和手持镜头 |
| F 或 Enter | 切换全屏 |
| H | 隐藏或显示控制条 |
| R 或 Home | 回到开头并播放 |
| 滚轮、拖动 | 以指针为中心放大，放大后平移 |
| 0 | 恢复默认画面、取景和音量，保留当前播放位置和静音状态 |
| Esc | 收起面板、退出全屏或还原取景 |

画面设置只影响本次运行。雨量调节控制可见雨滴，原始录音保持完整，可独立调节音量。

## 还原方法与范围

仓库包含从实拍视频提取的贴图、镜头轨迹和立体声录音，原视频未收录。两端使用同一套 Rust、wgpu 和 WGSL。渲染器使用原片标定的**固定机位**，可以缩放和平移观察，无法绕到树后或沿街自由行走。车辆采用参数化三维车身，细节和透视与原片有差异。

- 对齐 600 帧，利用静态纹理上的光流估算手持轨迹。中值滤波去除瞬时雨丝，提取夜景底光、地面材质、树干遮挡和不同入射角下的反射强度。镜头抖动经过平滑与减幅。
- 每帧投影两辆车和四盏灯，计算光线经过树列时的遮挡与雾中散射。路面高光会随车灯位置移动。雨滴、树梢滴水、撞击后的飞溅和镜头光斑在 GPU 上生成。程序里没有原片视频流或逐帧图片序列。
- 使用原片两声道录音。保留雨点、行车和轮胎压水声，将第 20 秒后的 6400 个采样帧与开头等功率交叉淡化，得到 20 秒循环。音频设备可用时用它的时钟驱动画面，无设备时仍可看画面。
- 为了让循环从暗处自然接回第一帧，约 **17.52 秒**起让下一轮车灯逐渐靠近。这是和原片结尾最明显的时间差异。其余暗场保留了原片偏暗的曝光。
- Windows 默认高画质。网页默认均衡档，光雾在独立网格上计算，叶片、雨滴、砖面和界面在输出分辨率合成。网页优先使用 WebGPU，可在兼容模式使用 WebGL 2。

## 运行参数

以下命令在项目根目录的 PowerShell 中运行。Windows 版是图形程序，批量操作用管道等待进程结束。

~~~powershell
.\dist\RainyNight.exe --time 3.75 --paused --panel
.\dist\RainyNight.exe --backend dx12 --preset balanced --fullscreen
.\dist\RainyNight.exe --time 2.4 --still --capture frame.png | Out-Host
.\dist\RainyNight.exe --times 0,1.4,2.4,3.75,4.5,5.8,7.35 --capture frames | Out-Host
.\dist\RainyNight.exe --width 2560 --height 1440 --benchmark 240 --report bench.txt | Out-Host
.\dist\RainyNight.exe --export new-preview.mp4 --fps 60 | Out-Host
~~~

`--still` 关闭手持晃动，`--paused` 暂停时间，`--hide-controls` 隐藏控件。`--rain`、`--fog`、`--lights` 取值 0 到 3，`--exposure` 取值 0.1 到 4，默认值均为 1。`--preset` 可选 `low`、`balanced`、`high`、`ultra`。`--benchmark` 测的是离屏吞吐率，窗口播放上限为 60 帧/秒。`--export` 需要 PATH 中的 FFmpeg，始终从 0 秒开始导出完整有声循环，已有文件不会被覆盖。

网页也支持地址参数。`?time=3.75&motion=0&hide=1&preset=high` 打开静止对照帧。`?play=1&backend=gl` 静音自动播放兼容版。按 M 可以在用户手势后启用声音。离线用单文件 HTML，静态目录使用 localhost 或 HTTPS。

## 从源码构建

使用支持 Edition 2024 的当前稳定版 Rust、Windows 链接工具链、Node.js 20 以上、pnpm 和与锁文件匹配的 wasm-bindgen CLI。工作区内已有的隔离工具链可通过 `tools/environment.ps1` 在当前 PowerShell 会话中启用。其他电脑可用标准 Rust 和 Windows SDK。

~~~powershell
. .\tools\environment.ps1
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.114 --locked
pnpm install --frozen-lockfile
.\tools\build.ps1 -Check
~~~

已安装相应组件时可跳过重复安装。`-Check` 会运行 Rust 单元测试、Clippy 和本机 Chrome 的离线网页测试，两种浏览器渲染后端各跑一整轮。使用 Edge 可先设置 `$env:BROWSER_CHANNEL='msedge'`。不带 `-Check` 只构建与打包。仅需 Windows 时运行 `cargo build --release --locked --bin RainyNight` 即可。仅需网页时运行 `pnpm run build:web`。

### 素材重建与对照

通常直接使用 `assets`。以下步骤用于重新标定同一原片或生成对照文件。将 `$source` 指向原片所在位置。标定点和灯光轨迹专用于这一机位，重建会更新贴图与原声。界面图集使用 Windows 上的微软雅黑与 Consolas，仅附栅格化标签。运行校验前先用程序导出 1080p60 预览。

~~~powershell
uv venv --python 3.12
uv pip install -r tools/requirements.txt
$source = '.\reference.mp4'
uv run python tools/calibrate.py $source
uv run python tools/materials.py $source
uv run python tools/interface.py
.\tools\build.ps1
.\dist\RainyNight.exe --export fresh-preview.mp4 --fps 60 | Out-Host
uv run python tools/review.py $source --preview fresh-preview.mp4 --compare fresh-comparison.mp4
~~~

`tools/review.py` 对照音轨、时长、声道、循环处的画面变化和前 8 秒的平均亮度曲线。亮度曲线只衡量明暗节奏。实际构图、材质、运动轨迹和水花可直接看左右对照。

第三方依赖信息见 `dist/THIRD_PARTY.txt`。线上演示使用 `dist/web/` 目录中的静态文件。
