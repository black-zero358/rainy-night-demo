# 雨夜 II · 资产与来源

街区按照参考视频的构图、路灯色温、车流节奏和雨雾层次重新布置。V2 的运行包、模型包和音轨均未使用原片的画面、声音、光照差分或相机采样数据。

## 开放模型与地表

下表使用 [Poly Haven 的 CC0 资产](https://polyhaven.com/license)。另有一辆 [Mint · Realistic Modern Car](https://mint.gg/free-3d-models/realistic-modern-car)，发布页标注 CC0。原车有 19,326 个三角形。场景按实际车辆尺寸缩放，按连通区域拆轮胎和轮毂，再给不同实例设置车漆、灯光和轨迹。街景里的车辆共享这一款车身。

| 资产 | 原作者 | V2 中的使用方式 |
| --- | --- | --- |
| [Tree Small 02](https://polyhaven.com/a/tree_small_02) | Rico Cilliers | 树干、树枝和树冠采样，调整树形，建立近中远网格 |
| [Grass Medium 01](https://polyhaven.com/a/grass_medium_01) | Rob Tuytel、Rico Cilliers | 选取成簇草叶，按整株叶片抽稀 |
| [Shrub 01](https://polyhaven.com/a/shrub_01) | Rico Cilliers | 公园边的灌木 |
| [Street Lamp 01](https://polyhaven.com/a/street_lamp_01) | Josh Dean | 公园灯柱和灯罩 |
| [Painted Wooden Bench](https://polyhaven.com/a/painted_wooden_bench) | Kirill Sannikov | 树下长椅 |
| [Water Manhole Cover](https://polyhaven.com/a/water_manhole_cover) | Raunox | 车道上的井盖和外圈 |
| [Pavement 04](https://polyhaven.com/a/pavement_04) | Jan Burghardt | 与 28 × 14 厘米错缝砖对齐的地表 |
| [Asphalt 02](https://polyhaven.com/a/asphalt_02) | Rob Tuytel | 车道沥青、砖面细小颗粒 |
| [Sparse Grass](https://polyhaven.com/a/sparse_grass) | Amal Kumar | 草地和树池底土 |
| [Concrete Pavement 02](https://polyhaven.com/a/concrete_pavement_02) | Charlotte Baglioni | 路缘、步道、窗台 |
| [Concrete Wall 004](https://polyhaven.com/a/concrete_wall_004) | Dario Barresi、Charlotte Baglioni | 建筑、构件和围墙 |
| [Bark Willow](https://polyhaven.com/a/bark_willow) | Dario Barresi、Dimitrios Savva | 近景树皮微表面细节 |

住宅外壳、窗框、空调外机、立管、栏杆、配电箱、分块铺装、树池、排水槽和浅积水由项目按米制尺寸生成。所有模型都和用户相机共享同一个三维坐标系。

## 叶片

扫描来自 [ambientCG](https://docs.ambientcg.com/license/) 的 CC0 资产。使用 2K JPG 版本的颜色、不透明度、OpenGL 法线、粗糙度贴图。

[LeafSet007](https://ambientcg.com/a/LeafSet007) ·
[LeafSet009](https://ambientcg.com/a/LeafSet009) ·
[LeafSet011](https://ambientcg.com/a/LeafSet011) ·
[LeafSet015](https://ambientcg.com/a/LeafSet015) ·
[LeafSet024](https://ambientcg.com/a/LeafSet024) ·
[LeafSet027](https://ambientcg.com/a/LeafSet027)

从扫描图集中选出 16 个叶形。近景沿轮廓和中脉布点、三角化并卷曲，透明通道保留细锯齿和虫孔。每种叶形有三档细节。近景水珠通过三角形上的重心坐标贴合曲面。树冠复用部分扫描，组合成沿树枝分布的叶簇，远处采用简化面片。

落叶另用 2048 × 2048 的 RGB 透光图集 assets/transmission.jpg。LeafSet027 的两种叶形取自压缩包内的 Scattering 图。其余五组依据扫描色彩、局部高度差、叶缘和斑痕估算透光颜色，不能用作厚度或透射率的实测数据。tools/art/transmission.py 对齐烘焙坐标并填充纹理边界。实时版和 Blender 共用这张图，通用 GLB 保留基础 PBR 材质。

## 独立音轨

| 录音 | 作者 | 授权与处理 |
| --- | --- | --- |
| [Forest Rainstorm 02](https://freesound.org/people/rifualk/sounds/648475/) | rifualk | CC0，滤波后提供空间底雨 |
| [Rain recorded inside with open window.WAV](https://freesound.org/people/BonnyOrbit/sounds/392304/) | BonnyOrbit | CC0，补足近处水滴和室外雨声 |

两段录音使用 Freesound 的高质量 MP3 预览，截取、滤波、交叉淡化后混为 48 kHz 的立体声雨底。两辆车的发动机、路面摩擦和排水声由带通噪声与谐波合成，独立控制传播时延、声像与距离衰减。

## 重建与许可范围

[源文件清单](tools/art/sources.json) 记录 68 个实际输入的 HTTPS 地址、字节数和 SHA-256。音频只取清单规定的前段。下载器会校验所有输入，遇到内容变化会报错。发布包不依赖这些链接在线可用。常规运行和编译使用仓库内已打包的资产。

以上 CC0 说明仅涉及各自的开放源资产。程序依赖许可随发行包内的 THIRD_PARTY.txt 提供。
