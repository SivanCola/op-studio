<p align="center">
  <img src="./crates/op-host-desktop/assets/icon.png" alt="OP Studio" width="120" />
</p>

<h1 align="center">OP Studio</h1>

<p align="center"><a href="https://github.com/ZSeven-W/op-studio/releases/latest">下载 Cloudspire · 云阙</a> &nbsp;·&nbsp; <a href="#安装">安装</a> &nbsp;·&nbsp; <a href="#automation">CLI / MCP</a></p>

<p align="center">
  <strong>从一张参考图开始，做出能逐层修改的界面、原型和 3D 模型。</strong><br />
  <sub>Rust · Jian · 原生桌面与 WebAssembly · 内置 MCP 服务器</sub>
</p>

<p align="center">
  <a href="./README.md">English</a> · <a href="./README.zh.md"><b>简体中文</b></a> · <a href="./README.zh-TW.md">繁體中文</a> · <a href="./README.ja.md">日本語</a> · <a href="./README.ko.md">한국어</a> · <a href="./README.fr.md">Français</a> · <a href="./README.es.md">Español</a> · <a href="./README.de.md">Deutsch</a> · <a href="./README.pt.md">Português</a> · <a href="./README.ru.md">Русский</a> · <a href="./README.hi.md">हिन्दी</a> · <a href="./README.tr.md">Türkçe</a> · <a href="./README.th.md">ไทย</a> · <a href="./README.vi.md">Tiếng Việt</a> · <a href="./README.id.md">Bahasa Indonesia</a>
</p>

<p align="center">
  <a href="https://github.com/ZSeven-W/op-studio/stargazers"><img src="https://img.shields.io/github/stars/ZSeven-W/op-studio?style=flat&color=cfb537" alt="Stars" /></a>
  <a href="https://github.com/ZSeven-W/op-studio/blob/main/LICENSE"><img src="https://img.shields.io/github/license/ZSeven-W/op-studio?color=64748b" alt="License" /></a>
  <a href="https://github.com/ZSeven-W/op-studio/actions/workflows/rust-check.yml"><img src="https://img.shields.io/github/actions/workflow/status/ZSeven-W/op-studio/rust-check.yml?label=CI" alt="CI" /></a>
  <a href="https://discord.gg/h9Fmyy6pVh"><img src="https://img.shields.io/badge/Discord-Join%20chat-5865F2?logo=discord&logoColor=white" alt="Discord" /></a>
</p>

<p align="center">
  <a href="https://trendshift.io/repositories/24088?utm_source=repository-badge&amp;utm_medium=badge&amp;utm_campaign=badge-repository-24088" target="_blank" rel="noopener noreferrer"><img src="https://trendshift.io/api/badge/repositories/24088" alt="ZSeven-W%2Fop-studio | Trendshift" width="250" height="55" /></a>
</p>

<br />

<p align="center">
  <a href="https://op.zseven.tech">
    <img src="./screenshot/op-cover.png" alt="OP Studio — One canvas. UI, Motion &amp; 3D" width="100%" />
  </a>
</p>
<p align="center"><a href="./docs/3d-stage.md">3D 舞台</a> · <a href="./docs/examples/native-3d.op">native-3d.op</a> · <a href="./docs/NATIVE_3D.md">MCP</a></p>

**OpenPencil 已更名为 OP Studio。** 原有的 `.op` 文件可以继续打开。一个文件里可以同时放界面、交互原型、幻灯片和可编辑的 3D 模型。设计稿留在 `.op` 里，交付时再按用途导出。

[安装](#安装) · [试做模型](#在-op-studio-里建模) · [用 AI 设计](#ai-原生设计) · [CLI 和 MCP](#automation) · [嵌入编辑器](#embed) · [从源码构建](#development)

## 为什么选择 OP Studio

| 想做什么 | 从哪里开始 | 可以交付什么 |
| --- | --- | --- |
| 把草图或截图做成界面 | 把参考图发给智能体，再调整图层、组件和变量 | `.op` 源文件、图片资源或[前端代码](#功能特性) |
| 制作可点击的原型 | 把按钮连到目标页面，在预览中走一遍流程 | 交互原型或 HTML 页面 |
| 制作 3D 资产 | 打开[金顶小亭](./docs/examples/native-3d.op)，选中屋顶并旋转 | GLB 模型，每个可见部件都有独立的命名网格节点 |
| 制作动效 | 打开 [3d-motion.op](./docs/examples/3d-motion.op)，按 `M` 拖动时间线 | [动画视频](./docs/MOTION_GRAPHICS.md)或指定时刻的静帧 |
| 制作演示文稿 | 每个画板放一页幻灯片，在编辑器中放映 | PDF、HTML、PowerPoint 或视频 |
| 在产品里嵌入设计稿 | 按用途选择[查看器 SDK 或可编辑画布](#embed) | 只读预览或可直接编辑的工作区 |

### 正式版和开发版

[正式版 Cloudspire · 云阙](https://github.com/ZSeven-W/op-studio/releases/latest) 已支持原生 3D 舞台、自定义曲面、材质调节和 GLB 导出。部分安装包仍以 `OpenPencil-` 开头，请认准 **ZSeven-W/op-studio** 仓库，再按操作系统和处理器选择文件。

**`main` 新增** — 参考图建模技能、`op 3d` 命令、多层材质、骨骼动画、轻拍工具、跨页查找和可嵌入编辑器。要使用这些功能，请从源码构建。下文会标明适用版本。

## 安装

**macOS（Homebrew）：**

```bash
brew install --cask op-studio
```

[官方 Cask](https://formulae.brew.sh/cask/op-studio) 安装桌面应用。直接调用应用内的 CLI，就能把终端里的 `op` 命令留给 1Password。

```bash
"/Applications/OP Studio.app/Contents/MacOS/op" --version
```

**Windows（Scoop）：**

```powershell
scoop bucket add op-studio https://github.com/zseven-w/scoop-op-studio
scoop install op-studio/op-studio
```

**Linux / Windows 直接下载：** [GitHub Releases](https://github.com/ZSeven-W/op-studio/releases/latest) — `.exe`（Windows）、`.AppImage` / `.deb`（Linux）

Windows `.exe` 安装程序、两个 Scoop 包以及 `install-op.ps1` CLI 安装脚本，会在每次安装或升级时检查固定版本、由 Microsoft 签名的 Visual C++ v14 运行库，并在需要时修复。Windows 便携 `.zip` 归档和 Windows VSIX 包不会运行需要提权的系统安装程序；直接使用这些产物前，请先安装 Microsoft 的[最新受支持 Visual C++ Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170)。

> 如果收到安全警告，请先[验证安装包](./docs/security/antivirus-false-positives.md)。

<details>
<summary>单独安装 CLI</summary>

独立的 `op` 命令由项目自己的 Homebrew tap 提供。如果已使用 1Password CLI，建议直接调用上方应用内的程序，避免命令重名。

```bash
brew tap zseven-w/op-studio
brew trust --tap zseven-w/op-studio
brew install zseven-w/op-studio/op
```

或使用安装脚本（macOS / Linux）：

```bash
curl -fsSL https://raw.githubusercontent.com/ZSeven-W/op-studio/main/scripts/install-op.sh | bash
```

Windows PowerShell：

```powershell
irm https://raw.githubusercontent.com/ZSeven-W/op-studio/main/scripts/install-op.ps1 | iex
```

</details>

<details>
<summary>Nix · Linux x86_64</summary>

```bash
nix develop
nix run .                         # 启动桌面应用
nix build .#op-studio            # 原生 Web host + wgpu Web bundle
nix build .#op-cli                # `op` CLI
nix build .#prebuilt              # 使用匹配的 upstream 桌面归档
nix build .#prebuilt-cli          # 使用匹配的 upstream CLI 归档
nix build .#web-server            # 无需 GL 的原生 Web server + Web bundle
nix build .#runtime-prebuilt      # 预构建桌面端 + `op` CLI runtime
nix build .#web-sdk-packages      # Web SDK 的 npm tarball
nix build .#appimage              # 便携式桌面 AppImage
```

flake 使用 `rust-toolchain.toml` 中固定的 Rust toolchain，目前发布于
`x86_64-linux`。flake 尚未生成 Debian 软件包；需要 `.deb` 时请使用
upstream release artifact。`prebuilt` output 使用
`nix/release-manifest.json` 中固定的 release 版本和 hash，与 workspace
源码版本相互独立。release 发布后，release workflow 会创建 PR 来更新此
manifest。在 PR 合并前，预构建 output 会继续使用上一个已发布的 release；
源码构建 output 则始终使用当前 checkout 的源码。

</details>

## 在 OP Studio 里建模

<p align="center">
  <a href="./docs/3d-stage.md">
    <img src="./screenshot/stage-zh.png" alt="OP Studio · 3D 舞台" width="100%" />
  </a>
</p>

可以先改一座现成的小亭子，熟悉选中部件和切换视角的区别。

1. 打开[金顶小亭示例](./docs/examples/native-3d.op)，在 GitHub 上点 **Download raw file**。用 OP Studio 打开文件，选中模型，进入 3D 舞台。想从零开始，可以点工具栏里的立方体。
2. 在图层中展开「金顶小亭 → 屋顶」，选中「金顶」。切换到旋转工具，拖动绿色的 Y 轴圆环，只有屋顶会转。拖动舞台空白处，可以绕着整座亭子观察。
3. 隐藏屋顶，检查下方的结构，再把屋顶显示出来。锁定已完成的部件，调整粗糙度，移动光源观察反光。
4. 保存可编辑的 `.op` 源文件，再点「导出 GLB」。可见部件各自保留名称、变换和材质，放进其他场景后还能单独选中屋顶。舞台网格、轴柄和环绕视角留在编辑器里。

[舞台操作指南](./docs/3d-stage.md#从舞台开始) · [几何、单位和导出细节](./docs/NATIVE_3D.md) · [自研 Rust 渲染框架 Jian](https://github.com/ZSeven-W/jian)

### 让摆臂动起来（`main`）

打开[摆臂示例 swing.op](./docs/examples/swing.op)，进入舞台。橙色摆臂绕着蓝色支架顶端的关节转动，两秒一个来回。

1. 点击时间轴中点，让摆臂停在最高点附近。打开「骨架」，选中 `Hinge` 关节。
2. 选择 **Z** 轴，点一次 **+5°** 写入旋转关键帧。点「播放」，摆臂会抬得更高，支架保持不动。
3. 点「编辑绑定」预览部件如何跟随关节，确认后应用，也可以取消预览。保存 `.op` 源文件，再导出 GLB，骨骼、蒙皮权重和动作片段都会保留。

[用 CLI 创建同一套骨架](./docs/NATIVE_3D.md#native-skeletal-animation)

### 用 GPT 和参考图建模（`main`）

给支持看图的智能体附上同一物体的正面、侧面和背面图，注明一处已知尺寸，再说清楚哪些部件以后需要单独修改。只有一张正面图时，物体厚度和背面细节需要额外确认。

> 请根据这组参考图，在 OP Studio 里做一盏台灯。把底座、灯臂、转轴和灯罩分别命名并保留为独立部件。先对齐正面轮廓，再用侧视图确定灯罩深度。灯罩用绸缎材质，转轴用玄铁材质。渲染正面和侧面，对照参考图列出差异，只修改有偏差的部件。保留可编辑的源文件，再导出 GLB。

内置的 [image-to-3d 技能](./crates/op-ai-skills/skills/knowledge/image-to-3d.md) 会指导智能体测量比例、拆分部件并对照多视图。可以用多段截面塑造灯罩，用沿路径扫出的曲面制作滚边，用浮雕增加细节。`main` 提供石材、鎏金、木纹、釉面、丝绸、绒毛、珍珠等 12 种材质，还可以调整清漆、光泽、各向异性反射、纹理尺寸和镂空度。用「轻拍」可以在舞台上预览局部形变，这项交互只在编辑器里生效。

## AI 原生设计

在「智能体设置」里选择模型服务。桌面端还可以连接本机的 Claude Code、Codex、OpenCode 和 Copilot。浏览器编辑器使用内置的 API 服务。第一次尝试可以新建页面，输入这段提示词。

> 设计一个桌面端订单后台，包含筛选栏、可排序的表格和订单详情抽屉。把状态标签做成可复用组件，颜色提取为共享变量。把一行订单连到详情页。文案保留为可编辑文本，完成后列出图层名称。

选中抽屉，继续说「只把选中的抽屉缩窄，表格位置保持不动」。大型页面可以交给多个智能体分区制作，再通过同一份风格指南和组件库统一视觉细节。

<a id="automation"></a>

## CLI — `op`

CLI 通过 HTTP MCP 控制编辑器。`op start` 打开桌面画布，`op start --web` 启动浏览器编辑器，`op start --headless --file study.op` 直接操作本地文件。写入前可先用 `op status` 检查连接。[查看全部命令与参数](./crates/op-cli/src/usage.txt)

### 在终端创建、修改并导出吊坠（`main`）

在 macOS 或 Linux 上，从[源码仓库](#development)根目录构建同一版本的 CLI 和桌面宿主。下面的示例使用独立的本地端口和新文件，请选用空闲端口和未使用的文件名。函数直接调用本地编译的程序，不影响电脑上已有的 `op` 命令。

```sh
cargo build --locked -p op-cli -p op-host-desktop
studio_cli() {
  OPENPENCIL_DESKTOP_BIN="$PWD/target/debug/openpencil-desktop" ./target/debug/op --port 43121 "$@"
}
studio_cli start --headless --file study.op
studio_cli status
studio_cli tools
studio_cli 3d create @docs/examples/pendant.json
```

把下面的 `n1` 换成创建命令返回的 `nodeId`。[吊坠示例](./docs/examples/pendant.json)里，珠体和吊环有各自的部件 ID。下面只修改珠体的清漆效果和相机角度。

```sh
NODE_ID=n1
studio_cli 3d get "$NODE_ID" --part drop
studio_cli 3d update "$NODE_ID" '{"part":{"id":"drop","clearcoat":0.65,"coat_roughness":0.18},"view":{"yaw":45,"spin":false}}'
studio_cli 3d export "$NODE_ID" --output pendant.glb
studio_cli stop
```

重新打开 `study.op` 可以继续编辑。把 `pendant.glb` 放进 glTF 查看器，可以分别找到 `drop` 和 `loop` 两个网格节点。

### 自动化 2D 工作流

- 用 `op import:figma dashboard.fig --out dashboard.op` 导入 Figma 文件。
- 打开目标文档后，用 `op design @page.json` 批量编辑，再用 `op design:lint` 检查结果。
- 用 `op codegen:export --framework react-tailwind --out ./ui` 从设计稿生成代码。
- 用 `op export-deck --output slides.pptx` 把当前页面的画板导出为演示文稿。

### 连接 MCP 客户端

建模时请选择**完整工具集**，精简模式会隐藏 3D 工具。先核对当前文档和 `op tools` 返回的工具。桌面程序也支持通过 `--mcp <path>` 使用 stdio 传输。

| 任务 | MCP 工具 |
| --- | --- |
| 获取设计规范与风格 | `get_guidelines`、`get_style_guide_tags`、`get_style_guide` |
| 分阶段构建页面 | `design_skeleton`、`design_content`、`design_refine` |
| 创建、检查或修改模型 | `create_3d_scene`、`get_3d_scene`、`update_3d_scene` |
| 单个或批量导出 | `export_item`、`export_nodes` |

在 `main` 中，可以向 `get_guidelines` 传入 `{"topic":"image-to-3d"}`，也可以执行 `./target/debug/op skill:export image-to-3d --out ./skills` 导出技能。智能体把参考图转成结构化的几何参数后，再交给建模工具。[MCP 示例](./docs/NATIVE_3D.md#from-references-to-a-native-model) · [智能体技能](https://github.com/ZSeven-W/openpencil-skill)

## 功能特性

| 工作流 | 可以完成什么 |
| --- | --- |
| 矢量绘制与排版 | 用钢笔和布尔运算绘制图形，通过画板、约束、对齐参考线、吸附和自动布局组织多页文档。支持图片、SVG 和 Iconify 图标。 |
| 大文件导航 | 在 `main` 中，按住 **Cmd/Ctrl 再单击** 可直接选中嵌套图层。用 **Cmd/Ctrl + F** 跨页搜索文案、页面、画板和图层名，点「返回原位置」恢复之前的视图。 |
| 设计系统 | 为颜色、数字和字符串绑定变量，切换多组主题，覆写组件实例，复用 UI 组件库，导出 CSS 自定义属性。 |
| 导入与网页采集 | 导入 Figma `.fig`、HTML 或浏览器快照。可以从模板开始，导入 DESIGN.md 风格指南，或使用 [Chrome 网页采集扩展](./packages/op-chrome-extension/README.md)。 |
| 交互原型 | 绘制和调整页面连线、标注流程、在预览中查看热点。`main` 支持按指定时间采样导出的 HTML 动画，方便重复录制同一帧。 |
| 3D 建模 | 组合六种基本形体与自定义曲面，按部件命名、分组、隐藏或锁定。调整变换、浮雕、材质、灯光和相机，把可见部件导出为 GLB。 |
| 动效与声音 | 在时间线上预览片段，渲染 MP4、GIF、APNG、PNG 序列，或将支持的动效导出为 Lottie。[音频指南](./crates/op-audio/README.md)介绍了声音导入、混音和生成。 |
| 演示文稿 | 从幻灯片模板开始，在侧栏检查顺序，在编辑器中放映。支持导出 PDF、独立 HTML、可编辑的 PPTX 和视频。 |
| 图片与代码 | 导出 PNG、JPEG、WebP、SVG 和 PDF。生成 React + Tailwind、HTML + CSS、Vue、Svelte、Flutter、SwiftUI、Jetpack Compose 或 React Native。[查看导出参数](./crates/op-cli/src/usage.txt) |
| 多人协作 | 配对连接、查看远端光标、逐项处理冲突。局域网会话、加入审批和中继机制详见[协作说明](./docs/security/p2p-collaboration-threat-model.md)。 |
| Git 版本管理 | 在编辑器里克隆仓库、切换分支、拉取和推送。文件夹模式支持三路合并，可以按节点处理冲突。 |

<a id="embed"></a>

### 选择接入方式

| 用途 | 包或指南 |
| --- | --- |
| 在网站中只读显示设计稿 | [JavaScript 查看器](./packages/op-studio-web-sdk/README.md) · [React](./packages/op-studio-web-sdk-react/README.md) · [Vue](./packages/op-studio-web-sdk-vue/README.md) |
| 在宿主应用中编辑文件 | [`main` 的可嵌入编辑器](./packages/op-embedded-canvas/README.md)支持独立 HTML、千问办公和 WorkBuddy。请主动打开和保存本地文件。 |
| 在 IDE 或智能体里工作 | [VS Code](./packages/op-vscode/README.md) · [Codex](./packages/op-codex/README.md) · [DeepSeek Harness](./packages/op-dsh/README.md) · [Qoder](./packages/op-qoder/README.md) · [豆包](./packages/op-doubao/README.md) |
| 部署完整的浏览器编辑器 | 可以[从源码启动 Web 宿主](#development)，也可以用 [Docker 镜像](#docker)。浏览器编辑器使用内置模型服务，本地 CLI 和 ACP 智能体需要桌面端。 |

### `main` 的大文件与 3D 交互优化

在原生编辑器里拖动图层时，没有变化的画板可以直接复用。缩小时会缓存新露出的边缘，停稳后按最终比例精确重绘。旋转 3D 模型时，舞台和属性面板同步显示当前姿态，松手时统一写入文档，一次撤销就能回到拖动前。对于独立模型，编辑器只需更新对应的 3D 数据，就能保留其余画板的布局。

可以在自己的机器上运行[大画布测试](./crates/op-host-native/tests/large_doc_frame_probe.rs)和 [3D 旋转测试](./crates/op-host-native/tests/model3d_frame_probe.rs)。两者都使用原生 wgpu 渲染器，计时包含像素读回。画布测试自动创建 100 个画板，共 10,100 个节点。3D 测试需要可编辑的 `.op` 模型，当前部件需可见且未锁定。

```sh
cargo test --release -p op-host-native --features desktop-host --test large_doc_frame_probe dense_board_ -- --ignored --nocapture --test-threads=1
OP_PERF_3D=docs/examples/native-3d.op cargo test --release -p op-host-native --features desktop-host --test model3d_frame_probe -- --ignored --nocapture
```

## 键盘快捷键

在 `main` 中，按 **Cmd+F**（macOS）或 **Ctrl+F**（Windows 和 Linux）跨页查找文案、页面、画板和图层名。输入时画布保持不动，用上下键选择结果，按 Enter 或点击结果定位。Esc 留在当前位置，点「返回原位置」恢复原页面、选区和视图。

| 按键        | 操作         |     | 按键          | 操作                    |
| ----------- | ------------ | --- | ------------- | ----------------------- |
| `M`         | 动效时间线     |     | `Esc`         | 退出 3D 舞台       |
| `V`         | 选择         |     | `Cmd+S`       | 保存                    |
| `R`         | 矩形         |     | `Cmd+Z`       | 撤销                    |
| `O`         | 椭圆         |     | `Cmd+Shift+Z` | 重做                    |
| `L`         | 直线         |     | `Cmd+C/X/V/D` | 复制/剪切/粘贴/重复     |
| `T`         | 文本         |     | `Cmd+G`       | 编组                    |
| `F`         | Frame        |     | `Cmd+Shift+G` | 取消编组                |
| `P`         | 钢笔工具     |     | `Cmd+Shift+P` | 导出 (PNG/JPG/WEBP/PDF) |
| `H`         | 手形（平移） |     | `Cmd+Shift+C` | 代码面板                |
| `Del`       | 删除         |     | `Cmd+Shift+V` | 变量面板                |
| `[ / ]`     | 调整层级顺序 |     | `Cmd+J`       | AI 聊天                 |
| 方向键      | 微移 1px     |     | `Cmd+,`       | 智能体设置              |
| `Cmd+Alt+U` | 布尔联合     |     | `Cmd+Alt+S`   | 布尔减去                |
| `Cmd+Alt+I` | 布尔交集     |     | `Cmd+Shift+S` | 另存为                  |

<a id="development"></a>

## 克隆（包含子模块）

**Windows 源码编译：** 参见 [BUILD_WINDOWS.zh.md](./docs/build_windows/BUILD_WINDOWS.zh.md)

```bash
git clone --recurse-submodules https://github.com/ZSeven-W/op-studio.git
cd op-studio
# 如果已经克隆，请先同步，让旧的子模块 URL 获取 .gitmodules 中的更改：
git submodule sync --recursive && git submodule update --init --recursive
```

`vendor/` 下有三个子模块，均为公开仓库并通过 HTTPS 获取（无需 SSH 密钥）：`jian`（wgpu UI framework — widget/render/event）、`casement`（winit fork）和 `agent`（`agent-rs` — OP 与 Zode 共用的跨产品 Rust agent runtime）。`vendor/anthropic-agent-sdk` 直接纳入版本控制，并非子模块。

## 快速开始

```bash
# Web dev server (builds the wgpu wasm bundle, then runs the headless web host)
bash scripts/start-web-rust.sh
```

浏览器中输入的内置提供商、图像生成和 Openverse 凭据默认保存在同源 `localStorage`（`openpencil-rust-web-credentials`）中，与普通 Web 偏好设置分开。AI 请求所需的凭据会随该请求一起发送，但守护进程不会把浏览器快照写入 `settings.json`。

私有部署可以通过 `OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER=true` 启用服务器端持久化。该设置作用于整个部署；每个被接受的浏览器快照都会替换共享的浏览器所有副本。仅应在位于 HTTPS 之后、受访问控制且只有一个活跃管理员配置文件的可信部署中启用。关闭该设置后，下次启动时会删除此前持久化的浏览器所有凭据，同时保留运维方自有的配置。与所有 `localStorage` 一样，同源脚本可以读取这些值，因此必须保护 Web 源免受不可信脚本和 XSS 的影响。降级到早于此开关的版本之前，请先关闭它，并用当前版本启动一次，以清除浏览器所有的副本。

Web 宿主仅支持使用 API Key 的内置智能体。CLI 和 ACP 智能体仍仅限原生端：它们不会显示在 Web 模型选择器中，不会存入浏览器凭据快照，不会同步到服务器，也不会通过 Web 连接路由暴露。本地 Web 守护进程只响应来自其自身源（位于 loopback 主机或 IP 地址上）的浏览器请求，凭据和 AI 端点默认还额外要求 loopback/localhost 源。公共反向代理必须将 `OPENPENCIL_WEB_ALLOWED_ORIGINS` 设置为以逗号分隔的精确源列表，例如 `https://studio.example.com`。

服务器端持久化不允许浏览器控制的请求访问 loopback、私有、链路本地、元数据或保留的提供商端点。有意使用内部提供商的可信私有部署，必须另行将 `OPENPENCIL_WEB_AI_ENDPOINT_ALLOWLIST` 设置为以逗号分隔的精确 URL 源列表，例如 `http://127.0.0.1:11434,https://llm.internal.example`。

或以桌面应用形式运行：

```bash
cargo run --locked -p op-host-desktop --bin openpencil-desktop
```

> Rust 工具链由 [rust-toolchain.toml](./rust-toolchain.toml) 固定。构建 SDK 和插件时，请参阅对应包的依赖说明。

### Docker

带标签的 Rust release 会发布单一 web-host 镜像。带内置 AI CLI 的旧 TypeScript 镜像不再发布。

| 镜像 | 包含 |
| --- | --- |
| `ghcr.io/zseven-w/op-studio-web:vX.Y.Z` | Rust web host、wasm bundle 和 wgpu 资源 (`linux/amd64`, `linux/arm64`) |

Web UI 只暴露内置 agent profiles；Docker 镜像不再内置 Claude/Codex/OpenCode/Copilot CLI 工具。

**运行：**

```bash
VERSION="$(scripts/workspace-version.sh)"
docker run -d -p 127.0.0.1:3100:3100 "ghcr.io/zseven-w/op-studio-web:v${VERSION}"
```

然后打开 `http://localhost:3100/`。

**从另一台设备访问（局域网 / Tailscale）：**

改为在主机的内网地址上发布端口，然后在另一台设备上打开 `http://<内网 IP>:3100/`。Agent 可通过 `http://<内网 IP>:3100/mcp` 操作同一份文档。

```bash
docker run -d -p <内网 IP>:3100:3100 "ghcr.io/zseven-w/op-studio-web:v${VERSION}"
```

如果 Docker 报 `cannot assign requested address`（macOS 上的 OrbStack 无法绑定 Mac 自身的 IP），请改用 `-p 3100:3100`，它会监听所有网络接口。

此模式没有登录：能访问该端口的人都可以读取和编辑文档，请只在可信网络中使用。如需用主机名（例如 Tailscale MagicDNS 名称）而不是 IP 打开，请加上 `-e OPENPENCIL_WEB_ALLOWED_ORIGINS=http://<主机名>:3100`。

**本地构建：**

```bash
docker build -f Dockerfile.web-rust -t op-studio-web .
docker run -p 127.0.0.1:3100:3100 op-studio-web
```

## 技术栈

|              |                                                                                  |
| ------------ | -------------------------------------------------------------------------------- |
| **核心**     | Rust workspace（`crates/`）— 编辑器状态、组件、宿主、MCP、AI、代码生成           |
| **渲染**     | Jian · wgpu (Rust / WebAssembly) |
| **UI 框架** | jian — 内置的纯 Rust wgpu UI 框架：组件、布局、事件、热重载（`vendor/jian`） |
| **窗口管理** | winit（内置 `casement` fork）                                                    |
| **桌面端**   | 原生二进制文件 `openpencil-desktop` — 无浏览器引擎                              |
| **Web SDK**  | `@zseven-w/op-studio-web-sdk` + React 19 / Vue 3 适配器 — 只读 `.op` 查看器（TypeScript）         |
| **CLI**      | `op` — 终端控制、批量设计 DSL                                                    |
| **AI**       | 内置 Rust Agent 运行时 · Anthropic SDK · Claude Agent SDK · OpenCode SDK · Copilot SDK |
| **代码检查** | clippy · rustfmt（Rust）· oxlint · oxfmt（web SDK）                              |
| **文件格式** | `.op` — 基于 JSON，人类可读，对 Git 友好                                         |

## 生态

OP Studio 是 **[ZSeven-W](https://github.com/ZSeven-W)** 出品的一系列纯 Rust、AI 原生工具家族中的一员。它们彼此协作：`jian` 渲染 OP Studio，`agent-rs` 运行它的智能体，`noema` 负责记忆，`zode` 则从终端进行设计。

| 项目 | 简介 |
| ---- | ---- |
| <img src="./screenshot/logo-dsh-openpencil.png" alt="DSH OP Studio" width="40" /> **[DSH OP Studio](./packages/op-dsh)** | OP Studio 的 DeepSeek Harness 插件 — 在对话中提供精确的多画板 `.op` 预览、可交互画布，以及带智能体原生设计工具的托管编辑器。 |
| **[Codex OP Studio](./packages/op-codex)** | OP Studio 的 Codex 插件 — 提供可交互的 Rust/WASM 画布，支持一句话安装、选中元素精修与可靠的 `.op` 保存回读。 |
| <img src="./screenshot/logo-zode.png" alt="Zode logo" width="40" /> **[Zode](https://github.com/ZSeven-W/zode)** | 面向终端的开源、AI 原生编程助手 — 一个快速的 Rust TUI（`ratatui`），可读取你的代码、运行命令、搜索文件并管理 git。通过 MCP 驱动 OP Studio。 |
| **[agent-rs](https://github.com/ZSeven-W/agent-rs)** | 用于交付 LLM 智能体的纯 Rust 异步运行时 — 多提供商、端到端工具能力、结构化权限、真正的 MCP、零 `unsafe`。为 OP Studio 内置的智能体运行时（`vendor/agent`）和 Zode 提供动力。 |
| <img src="./screenshot/logo-jian-rounded.png" alt="jian logo" width="40" /> **[jian](https://github.com/ZSeven-W/jian)** | 纯 Rust、wgpu UI 框架 — 组件、布局、事件和热重载集于一栈。将声明式的 `.op` 文档变为原生、AI 可控的应用，无需 JS 运行时、无 DOM、无 Electron。OP Studio 的 UI 框架（`vendor/jian`）。 |
| <img src="./screenshot/logo-noema-rounded.png" alt="noema logo" width="84" /> **[noema](https://github.com/ZSeven-W/noema)** | 面向编程智能体的本地优先、非向量记忆系统。以可检视的文件形式提供持久记忆、为新条目提供审阅队列，以及词法式（无需嵌入）召回 — 适用于 Zode、Codex、Claude Code 和 MCP 运行时。 |

## 项目结构

桌面和浏览器编辑器共用 Rust 文档模型。[Jian](./vendor/jian) 提供控件和 GPU 渲染，[编辑器核心](./crates/op-editor-core) 负责文档编辑与撤销，[宿主层](./crates/op-editor-host-core) 负责连接不同平台。

<details>
<summary>查看工作区目录</summary>

```text
op-studio/
├── crates/                   Rust workspace — 产品本体
│   ├── op-editor-core/       规范的 `.op`（PenDocument）编辑器状态 + EditorCommand + 设计变量
│   ├── op-editor-ui/         平台无关组件 + RenderBackend 门面（wasm32 兼容）
│   ├── op-editor-host-core/  所有宿主共用、与传输层无关的宿主状态机
│   ├── op-collab/            开放的协同 wire 类型、规范哈希与精确文档应用
│   ├── op-collab-transport/  原生 Noise/TCP 传输、有界准入与可选的局域网发现
│   ├── op-collab-smoke/      双进程认证协同恢复矩阵
│   ├── op-host-native/       原生宿主库 — winit + wgpu（桌面端 + 移动端）
│   ├── op-engine-ffi/        Player C ABI — 将画布嵌入 iOS / Android 外壳
│   ├── op-engine-jni/        op-engine-ffi 的 Android JNI 封送层
│   ├── op-host-web/          浏览器构建产物 — wasm32 cdylib，wgpu 渲染器
│   ├── op-host-desktop/      桌面应用二进制 `openpencil-desktop`；同时也是 `--serve-web` 守护进程
│   ├── op-host-services/     无头 serve-web / MCP 守护进程库
│   ├── op-host-web-server/   无 GL 依赖的轻量级 Web 服务器二进制
│   ├── op-cli/               CLI 工具 — `op` 命令
│   ├── op-mcp/               MCP 服务器 — 工具、批量设计、分层工作流
│   ├── op-ai/                AI 提供商、聊天运行时、流式处理
│   ├── op-ai-skills/         AI 提示词技能引擎（分阶段 prompt 加载）
│   ├── op-orchestrator/      并发 Agent 团队编排
│   ├── op-codegen/           代码生成器（React、HTML、Vue、Flutter 等）
│   ├── op-figma/             Figma .fig 文件解析器与转换器
│   ├── op-git/               Git 集成 — 克隆、分支、推送/拉取、合并
│   └── ...                   op-opmerge / op-pen-loader / op-design-lint / op-i18n /
│                             op-config-store / op-process-io / op-acp / op-smoke / ...
├── packages/                 Web SDK 与编辑器/智能体集成
│   ├── op-embedded-canvas/    可编辑的 WebAssembly 画布
│   ├── op-studio-web-sdk/           只读 `.op` Web 查看器 SDK（封装 wasm 构建产物）
│   ├── op-studio-web-sdk-react/     React 19 适配器
│   ├── op-studio-web-sdk-vue/       Vue 3 适配器
│   ├── op-vscode/            用于编辑 `.op` 和 `.fig` 的 VS Code 扩展
│   ├── op-chrome-extension/  用于捕获渲染后网页的 Chrome 扩展
│   ├── op-dsh/               DeepSeek Harness 插件 (`@zseven-w/dsh-openpencil`)
│   └── op-codex/             Codex 插件 (`@zseven-w/codex-openpencil`)
├── vendor/                   内置子系统（git 子模块）
│   ├── jian/                 wgpu UI 框架 — 组件/渲染/事件
│   ├── casement/             winit fork
│   └── agent/                跨产品 Rust Agent 运行时（agent-rs）
└── .githooks/                预提交版本漂移检查
```

</details>

## 脚本命令

```bash
# Product (Rust — run from the repo root)
cargo build --workspace              # Build all crates (add --release for prod)
cargo test --workspace               # Run all tests
cargo check --workspace              # Type check
cargo clippy --workspace --all-targets -- -D warnings   # Lint
cargo fmt --all                      # Format
bash scripts/start-web-rust.sh       # Web dev server (wasm bundle + headless host)
cargo run -p op-host-desktop         # Desktop app (binary: openpencil-desktop)
cargo run -p op-cli -- help          # CLI (binary: op)

# Web SDK / JS tooling (run from packages/)
(cd packages && bun run lint)          # Lint the web SDK (oxlint); also: bun run format
(cd packages && bun run generate-iconify-catalog)   # Regenerate the Rust icon catalog assets

# 版本同步（从仓库根目录运行）
scripts/sync-version.sh                            # Sync all managed versions from root Cargo.toml
tools/check-version-sync.sh                        # Verify all managed versions match root Cargo.toml
```

### Rust workspace 详情

工作区通过 [rust-toolchain.toml](./rust-toolchain.toml) 固定 Rust 工具链。测试原生输入和绘制时请启用 `desktop-host`。

```bash
# Install Rust toolchain (rust-toolchain.toml auto-pins 1.94)
rustup toolchain install 1.94
rustup target add wasm32-unknown-unknown

# build / test / lint
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo check --target wasm32-unknown-unknown -p op-collab --no-default-features
cargo check --target wasm32-unknown-unknown -p op-host-web --no-default-features --features web  # §1.2 wasm32 invariant
cargo deny check && cargo deny --target wasm32-unknown-unknown check bans        # cargo-deny (native + wasm32 bans; CI uses cargo-deny-action@v2)
```

**入口 crate（`crates/` — 构建目标）：**

| Crate | 类别 | wasm32 |
| --- | --- | --- |
| op-host-web | 浏览器构建入口 — wasm32 cdylib，通过 wgpu 渲染 | ✅ |
| op-host-native | 原生宿主库 — WidgetHostNative + wgpu 后端（桌面端 + 移动端） | ❌（仅原生） |
| op-engine-ffi | Player C ABI — 一个引擎，三种外壳（iOS Metal / Android EGL / 宿主光栅） | ❌（仅原生） |
| op-engine-jni | op-engine-ffi 的 Android JNI 封送层（引擎线程、注册表、回调） | ❌（仅原生） |
| op-host-desktop | 桌面应用二进制 `openpencil-desktop`（winit + wgpu）— 同时也是托管 Web 构建产物的 `--serve-web` 守护进程 | ❌（仅原生） |
| op-cli | `op` 命令行工具 | ❌（仅原生） |

**共享库 crate：** `op-editor-core`（规范的 `.op` 状态）、`op-editor-ui`（平台无关组件 + `RenderBackend`）、`op-editor-host-core`（与传输层无关的宿主状态机）、`op-collab`（开放、与传输层无关的协同协议/哈希/精确应用）、`op-collab-transport`（原生 Noise/TCP、有界准入与可选的局域网发现）、`op-mcp`、`op-ai`、`op-ai-skills`、`op-codegen`、`op-orchestrator`、`op-figma`、`op-git`、`op-opmerge`、`op-pen-loader`、`op-design-lint`、`op-config-store`、`op-process-io`、`op-acp`、`op-i18n`、`op-rpc-transport` — 另有 `op-collab-smoke`（经过认证的双进程协同/恢复矩阵）和 `op-smoke`（无头设计轮次测试运行器）。移动端播放器位于 `packaging/`（基于 `op-engine-ffi` / `op-engine-jni` 的 `ios` + `android` 外壳）。

**子模块：** `vendor/agent` → `github.com/ZSeven-W/agent-rs`（跨产品 Rust 智能体运行时）。

## 参与贡献

欢迎贡献！请查阅 [CLAUDE.md](./CLAUDE.md) 了解架构细节和代码风格。

1. Fork 并克隆仓库
2. 启用版本漂移检查：`git config core.hooksPath .githooks`
3. 创建分支：`git checkout -b feat/my-feature`
4. 运行检查：`cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
5. 使用 [Conventional Commits](https://www.conventionalcommits.org/) 提交：`feat(canvas): add rotation snapping`
6. 向 `main` 分支发起 PR

## 路线图

已勾选的功能在 `main` 上可用，安装包实际包含的功能请看[发布说明](https://github.com/ZSeven-W/op-studio/releases/latest)。

- [x] 2D 设计、变量、组件、Figma 导入与交互原型
- [x] 原生 3D 舞台、按部件编辑和 GLB 导出
- [x] 参考图建模技能、MCP 和 CLI 建模工具
- [x] 动效时间线、演示文稿、音视频导出
- [x] 实时协作、Git 集成和多语言界面
- [x] 只读 Web SDK 与可编辑的便携画布
- [ ] 插件系统

## 贡献者

<a href="https://github.com/ZSeven-W/op-studio/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=ZSeven-W/op-studio" alt="Contributors" />
</a>

## 赞助者

OP Studio 免费开源,开发完全由觉得它好用的人们资助 —— 感谢你让这块画布一直保持开放。

<a href="https://github.com/mrqyun" title="MrQyun">
  <img src="https://wsrv.nl/?url=github.com/mrqyun.png&w=128&h=128&mask=circle&maxage=7d" width="64" height="64" alt="MrQyun" />
</a>

感谢 **[MrQyun](https://github.com/mrqyun)** —— 想把自己的名字也放在这里?**[成为赞助者 →](https://github.com/sponsors/ZSeven-W)**

## 社区

<a href="https://discord.gg/h9Fmyy6pVh">
  <img src="./screenshot/logo-discord.svg" alt="Discord" width="16" />
  <strong> 加入我们的 Discord</strong>
</a>
— 提问、分享设计、提出功能建议。

**飞书交流群**

<img src="./screenshot/557517811-62010928-d91a-4223-bc10-9ee7a4fbf043.jpg" alt="飞书交流群" width="240" />

**认可社区：[LINUX DO](https://linux.do/)**

## 第三方 Fork 与致谢

感谢上游维护者的工作，OP Studio 得以在此基础上构建。以下副本仅为满足 OP Studio 特定的集成需求而维护：

- **[casement](https://github.com/ZSeven-W/casement)** — fork 自 **[winit](https://github.com/rust-windowing/winit)**。
- **[anthropic-agent-sdk](./vendor/anthropic-agent-sdk)** — 从 **[bartolli/anthropic-agent-sdk](https://github.com/bartolli/anthropic-agent-sdk)** 引入仓库，并作为本地 fork 维护。

各项目仍适用其各自的上游许可证。

## 安全评估

[![MseeP.ai Security Assessment Badge](https://mseep.net/pr/zseven-w-openpencil-badge.png)](https://mseep.ai/app/zseven-w-openpencil)

## 许可证

[MIT](./LICENSE) — Copyright (c) 2026 ZSeven-W
