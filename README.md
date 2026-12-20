# 雨夜 II · Rainy Night

![实时渲染的雨夜林荫道](docs/cover.jpg)

沿着湿润的砖路看两辆车从林间驶过。可以停下时间，走到车灯前，蹲下看水珠和叶脉，也可以飞到对街，转身看尾灯。

V2 使用 Rust、wgpu 和 WGSL 构建米制三维街区。Windows 和浏览器共享几何、材质、动画、相机及光照代码。原片仅用于观察构图、气氛和节奏。程序运行、模型重建、音效与预览导出都不读取原视频。

## 开始体验

发行文件在 `dist/v2/`。Windows 可直接运行 `RainyNight.exe`，离线网页版可双击 `RainyNight.html`。网页版选择「进入雨夜」以启用声音。要将静态站点放到 HTTPS 服务上，使用 `web/` 中的文件。

本次交付的 `RainyNight-V2.zip` 包含以上两个离线入口、可编辑模型和渲染示例。单独的 `RainyNight-Source.zip` 包含编译所需的打包素材。`RainyNight-Source-and-Assets.zip` 还包含 68 个公开输入文件，解压后可以跳过素材下载，直接校验和重新烘焙。二者均需按下文安装开发工具与依赖。

1. 按 **2** 贴近枫叶。约第 3～5 秒按空格暂停，按住鼠标左键转头，配合 **C + WASD** 缓慢靠近。
2. 按 **3** 看砖缝里的倒影和涟漪。**B** 切到日景，**U** 比较干湿，**O** 切换近摄景深。
3. 按 **V** 依次检查法线、粗糙度、深度、阴影和三角网格。线框中落叶为橙色，砖和水珠为青色。
4. 按 **0** 恢复默认设置，按 **G** 再按 **R** 从头观看自动漫游。拖动或移动可接管镜头。

![近景枫叶、湿润砖面与弯曲表面上的水珠](docs/maple.jpg)

| 操作 | 效果 |
| --- | --- |
| 1 / 2 / 3 / 4 / 5 / 6 | 林荫道、落叶、积水、对街、反向、高处 |
| 鼠标左键拖动，或 I J K L | 环视 |
| W S / A D / Q E | 前后、横向、升降 |
| Z X / 滚轮 | 横滚、视野角 |
| Shift / C | 加速、精细移动 |
| 空格或轻点画面 / ← → / R | 播放或暂停、前后跳一秒、从头播放 |
| ↑ ↓ / M / F / H | 音量、静音、全屏、隐藏控件 |
| B / U / O / G / V | 昼夜、干湿、景深、漫游、材质检查 |
| P 或 Tab / 斜杠 | 画面和声音调节、快捷键提示 |
| 左右方括号 | 调整来车横向位置 |
| 0 / Esc | 恢复默认、退出当前面板或模式 |

触屏可用左下方摇杆移动、右侧加减键升降，在空白处单指拖动环视，双指捏合或张开调节视野。顶部第一项循环切换机位。控制条会在播放时淡出。

![通过真实三角网格检查叶片、水珠和铺砖](docs/mesh.jpg)

## 场景与渲染

- **街区**。接近 200 米的长轴包含人行道、路缘、沥青车道、树池、草地、灌木、围墙、长椅、路灯、停放和行驶的车辆及两侧楼房。相机活动范围约 26 × 86 米，高度从当地表面以上约 5 厘米到 21 米。外围街景提供视线延伸。
- **落叶**。从 6 套扫描素材提取 16 种叶形。近景沿叶缘、中脉和叶柄构网格，加入弯曲、扭转、卷边和法线，再按草带、树池及路沿分配。共 30,070 个落叶实例，其中 84 个带飘落轨迹。近处叶面另有独立水珠几何。
- **湿地表**。9,341 块倒角砖各有单独的姿态和细微高度变化。贴图控制色彩、法线、粗糙度和积水倾向。另绘制浅水面，以深度测试区分砖、叶和水的遮挡。镜像街景参与反射，雨滴产生随时间扩散的波纹。
- **光照**。每辆来车有两盏带深度阴影的车灯。路面、林间散射和雨丝共享遮挡判断。另计算叶片近地遮蔽、日景平行光阴影、高光、景深及色调映射。
- **声音**。两段 CC0 雨声混成 48 kHz 立体声环境底，两辆车各有独立合成的引擎和轮胎声。相机的位置和朝向影响声像，距离变化影响传播延迟。20 秒一轮，两车经过后会有一段安静的暗场。
- **范围**。自由相机可以穿过场景物件。建筑以外立面为主。树冠使用立体叶簇，远处减少几何细节。水面采用近似的平面反射和程序波纹，落叶运动使用预设动力学曲线。位置与尺寸依据观察估计，无法从单一镜头确定真实测量值。

详见 [模型、材质和音频清单](ASSETS.md)。

![日景下的浅水，砖缝、叶片和树影之间的波纹](docs/puddle.jpg)

![升到车道上空看灯光与行道树](docs/aerial.jpg)

## 构建

Windows x64 需要 Rust 1.88 或更新版本、匹配的链接工具、Node.js 与 pnpm。Wasm 目标使用与 Cargo.lock 一致的 wasm-bindgen CLI。下列命令从仓库根目录运行。若工作区有本地工具链，第一行会启用它。

```powershell
. .\tools\environment.ps1
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.114 --locked
pnpm install --frozen-lockfile
.\tools\build.ps1 -Check
```

`-Check` 会运行格式检查、Rust 单元测试、原生和 Wasm 的 Clippy 检查，以及 Chrome 下的 WebGPU、WebGL 2 和移动触屏测试。浏览器测试在本机环回地址运行，并在单文件测试中禁用网络。常规打包可省略 `-Check`。

```powershell
cargo run --locked --release --bin RainyNight -- --view 2 --time 3.6 --paused
pnpm run build:web
pnpm run test:web --full
```

Windows 程序支持 Vulkan 和 Direct3D 12。画质有 `low`、`balanced`、`high`、`ultra`，Windows 默认 `high`。最低档缩小贴图并简化环境反射。浏览器默认使用均衡档，根据播放速度调整三维渲染分辨率和远景网格，暂停且停止移动后恢复细节。指定 `preset` 时固定画质，指定 `scale` 时固定内部比例。可在 HTML 或站点地址后附加参数。

| 查询字符串 | 用途 |
| --- | --- |
| `?view=2&time=3.6&motion=0` | 以暂停状态观察叶片 |
| `?view=3&time=4.25&day=1&hide=1` | 查看积水和树冠倒影 |
| `?tour=1&play=1` | 静音开始漫游，点音量键开启声音 |
| `?backend=gl&preset=low` | 强制 WebGL 2，使用较低画质 |
| `?view=2&debug=5&time=3.6` | 查看线框 |

## 截图与视频

截图和模型导出均可在没有原视频的环境中完成。MP4 编码另需 PATH 中有 FFmpeg 和 libx264。导出从零秒开始，包含当前视角的完整循环立体声。选择新的输出文件名，编码器会保护已有的视频文件。

```powershell
.\dist\v2\RainyNight.exe --time 3.7 --capture street.png --preset ultra --still
.\dist\v2\RainyNight.exe --view 2 --debug wire --capture mesh.png
.\dist\v2\RainyNight.exe --view 3 --day --wet 1 --time 4.6 --capture puddle.png
.\dist\v2\RainyNight.exe --camera "-0.23,0.129,0.23,9,-21.5,49" --time 4 --paused
.\dist\v2\RainyNight.exe --tour --export tour.mp4 --fps 60 --preset ultra
.\dist\v2\RainyNight.exe --benchmark 180 --report benchmark.txt
```

自定义相机按 X、Y、Z、偏航角、俯仰角、水平视野角排列。长度用米，角度用度。世界坐标 Y 向上，来车沿正 Z 行驶。可用 `--deep-focus` 关闭景深，`--still` 关闭手持微动。

## 模型文件与再制作

`RainyNight-Avenue.glb` 和 `RainyNight-Avenue.blend` 记录第 3.60 秒的场景，二者都保存六个机位。GLB 使用通用 PBR 材质和 `EXT_mesh_gpu_instancing`，需要支持该扩展的查看器。部分建筑构件做了合并，远景简化，水边界为静态近似。雨丝、车声、动态投影、实时反射与动画请在程序中体验。

在 Blender 5.3.1 打开 `.blend`，时间线第 1～6 帧可切换与程序数字键对应的六个镜头，所有镜头观察同一时刻。小键盘 0 进出相机，F12 用 Cycles 渲染。贴图已内嵌，另配有车灯、薄雾和辉光。选择 `Fallen leaves`、`Dew`、`Paving` 或 `Standing water` 下的网格可编辑叶片透射、水珠、湿膜、颗粒与水波节点。离线渲染和实时着色器的颜色与反光会有差异。

重新导出模型只需要仓库内的打包素材。以下步骤使用 uv 管理 Python 环境，最后一步可选。

```powershell
. .\tools\environment.ps1
uv venv --python 3.13
uv pip install -r tools/requirements.txt
New-Item -ItemType Directory -Force .work/v2 | Out-Null
cargo run --locked --release --features authoring --example layout -- .work/v2/layout.bin
uv run python tools/art/export.py
pnpm run test:model
uv run --isolated --python 3.13 --with bpy==5.3.1 python tools/art/blender.py
```

要重新烘焙运行包中的素材，额外需要约 240 MiB 的下载缓存、FFmpeg 和 `pnpm install --frozen-lockfile` 安装的 meshoptimizer。公开素材只在这一步获取。

```powershell
uv run python tools/art/fetch.py
uv run python tools/art/fetch.py --verify-only
uv run python tools/art/bake.py
uv run python tools/art/sound.py
```

缓存位于 `.work/sources/`。下载器会按照 [输入清单](tools/art/sources.json) 校验完整性。程序内的中文标签已预生成，只有修改标签时才需要在安装微软雅黑和 Consolas 的 Windows 机器上运行 `uv run python tools/interface.py`。
