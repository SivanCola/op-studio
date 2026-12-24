<p align="center">
  <img src="./crates/op-host-desktop/assets/icon.png" alt="OP Studio" width="120" />
</p>

<h1 align="center">OP Studio</h1>

<p align="center"><a href="https://github.com/ZSeven-W/op-studio/releases/latest">Download Cloudspire · 云阙</a> &nbsp;·&nbsp; <a href="#install">Install</a> &nbsp;·&nbsp; <a href="#automation">CLI / MCP</a></p>

<p align="center">
  <strong>Design interfaces, prototype interactions and build 3D models you can edit part by part.</strong><br />
  <sub>Rust · Jian · Native desktop and WebAssembly · Built-in MCP server</sub>
</p>

<p align="center">
  <a href="./README.md"><b>English</b></a> · <a href="./README.zh.md">简体中文</a> · <a href="./README.zh-TW.md">繁體中文</a> · <a href="./README.ja.md">日本語</a> · <a href="./README.ko.md">한국어</a> · <a href="./README.fr.md">Français</a> · <a href="./README.es.md">Español</a> · <a href="./README.de.md">Deutsch</a> · <a href="./README.pt.md">Português</a> · <a href="./README.ru.md">Русский</a> · <a href="./README.hi.md">हिन्दी</a> · <a href="./README.tr.md">Türkçe</a> · <a href="./README.th.md">ไทย</a> · <a href="./README.vi.md">Tiếng Việt</a> · <a href="./README.id.md">Bahasa Indonesia</a>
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
<p align="center"><a href="./docs/3d-stage.md">3D Stage</a> · <a href="./docs/examples/native-3d.op">native-3d.op</a> · <a href="./docs/NATIVE_3D.md">MCP</a></p>

**OP Studio is the new name for OpenPencil.** Your existing `.op` files still open. A document can hold interface layouts, screen transitions, slides and editable 3D parts together. Save the source once and choose a different export for each use.

[Install](#install) · [Try a model](#build-a-model-in-op-studio) · [Work with an agent](#ai-native-design) · [CLI and MCP](#automation) · [Embed the editor](#embed) · [Build from source](#development)

## Why OP Studio

| What you want to make | Start here | What you can hand off |
| --- | --- | --- |
| An interface from a sketch or screenshot | Attach the reference to an agent, then edit layers, components and variables | An `.op` file, assets or [frontend code](#features) |
| A clickable prototype | Connect a button to a destination screen, enter Preview and follow the flow | A working prototype or an HTML export |
| A 3D asset | Open the [golden pavilion](./docs/examples/native-3d.op), select the roof and rotate it | A GLB with a named mesh node for each visible part |
| A dimensioned drawing | Open the [four-hole panel](./docs/examples/linked-panel.op), enter [CAD](./docs/CAD_2D.md) and change its width | A scaled PDF, DXF or a linked flat part with STL export |
| A motion study | Open [3d-motion.op](./docs/examples/3d-motion.op) and press `M` to scrub the timeline | [Rendered motion](./docs/MOTION_GRAPHICS.md) or a still at the playhead |
| A presentation | Arrange one slide per screen and present it in the editor | PDF, HTML, PowerPoint or video |
| An editor in your product | Choose the [viewer SDK or portable editor](#embed) | An embedded `.op` viewer or an editable workspace |

### What ships in Cloudspire

[Cloudspire · 云阙](https://github.com/ZSeven-W/op-studio/releases/latest) includes the native 3D stage, custom surfaces, material controls and GLB export. Some release filenames still start with `OpenPencil-`. Choose the asset for your OS and CPU from **ZSeven-W/op-studio**.

**On `main` since Cloudspire** — Build from source for the reference-image modeling skill, `op 3d` commands, layered finishes, skeletal animation, the Pat tool, cross-page search and the portable editor. The examples below mark these additions explicitly.

## Install

**macOS (Homebrew):**

```bash
brew install --cask op-studio
```

The [official cask](https://formulae.brew.sh/cask/op-studio) installs the desktop app. Run the bundled CLI directly to keep the `op` command available for 1Password.

```bash
"/Applications/OP Studio.app/Contents/MacOS/op" --version
```

**Windows (Scoop):**

```powershell
scoop bucket add op-studio https://github.com/zseven-w/scoop-op-studio
scoop install op-studio/op-studio
```

**Linux / Windows direct download:** [GitHub Releases](https://github.com/ZSeven-W/op-studio/releases/latest) — `.exe` (Windows), `.AppImage` / `.deb` (Linux)

The Windows `.exe` installer, both Scoop packages, and the `install-op.ps1`
CLI installer check and, when needed, service the pinned, Microsoft-signed
Visual C++ v14 runtime during every install or upgrade. The portable Windows
`.zip` archives and Windows VSIX packages do not run an elevated system
installer; install Microsoft's
[latest supported Visual C++ Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170)
before using those artifacts directly.

> If Windows flags a download, [verify the installer](./docs/security/antivirus-false-positives.md) before running it.

<details>
<summary>Install the standalone CLI</summary>

The standalone `op` formula comes from the project tap. If you already use the 1Password CLI, use the bundled executable above to avoid a name conflict.

```bash
brew tap zseven-w/op-studio
brew trust --tap zseven-w/op-studio
brew install zseven-w/op-studio/op
```

Or use the install script (macOS / Linux):

```bash
curl -fsSL https://raw.githubusercontent.com/ZSeven-W/op-studio/main/scripts/install-op.sh | bash
```

Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/ZSeven-W/op-studio/main/scripts/install-op.ps1 | iex
```

</details>

<details>
<summary>Nix · Linux x86_64</summary>

```bash
nix develop
nix run .                         # launch the desktop app
nix build .#op-studio            # native web host + wgpu web bundle
nix build .#op-cli                # the `op` CLI
nix build .#prebuilt              # use the matching upstream desktop archive
nix build .#prebuilt-cli          # use the matching upstream CLI archive
nix build .#web-server            # native GL-free web server + web bundle
nix build .#runtime-prebuilt      # prebuilt desktop + `op` CLI runtime
nix build .#web-sdk-packages      # npm tarballs for the web SDKs
nix build .#appimage              # portable desktop AppImage
```

The flake uses the pinned Rust toolchain from `rust-toolchain.toml` and is
currently published for `x86_64-linux`. A Debian package is not produced by
the flake yet; use the upstream release artifacts when a `.deb` is required.
The `prebuilt` outputs use the release version and hashes pinned in
`nix/release-manifest.json`, independently of the workspace source version.
After a release is published, the release workflow opens a PR to refresh that
manifest. Until it is merged, the prebuilt outputs continue to use the prior
published release; the source-built outputs always build the checked-out source.

</details>

## Build a model in OP Studio

<p align="center">
  <a href="./docs/3d-stage.md">
    <img src="./screenshot/stage.png" alt="OP Studio · 3D Stage" width="100%" />
  </a>
</p>

Try one edit before starting a new scene.

1. Download [native-3d.op](./docs/examples/native-3d.op) using **Download raw file** on GitHub. Open it in OP Studio and enter the 3D stage. For a blank model, click the cube on the toolbar.
2. In **Layers**, expand `金顶小亭` → `屋顶` and select `金顶`. Drag the green Y ring with **Rotate**. Drag empty space to orbit the camera. The base and walls stay in place.
3. Hide the roof to inspect the structure, then show it again. Lock finished parts, adjust roughness and move the light to check reflections.
4. Save the `.op` source. Choose **Export GLB** for another scene. Each visible part keeps a name, transform and material. The receiving tool can select the roof separately. The editing grid, axis handles and camera orbit stay in OP Studio.

[Stage controls](./docs/3d-stage.md) · [Geometry, units and export details](./docs/NATIVE_3D.md) · [Jian, our Rust rendering framework](https://github.com/ZSeven-W/jian)

### Animate a hinge (`main`)

Open [swing.op](./docs/examples/swing.op) and enter the stage. The orange arm pivots around the top of the blue stand in a two-second loop.

1. Click halfway along the timeline to pause near the highest point. Turn on **Bones** and select `Hinge`.
2. Choose **Z** and click **+5°** to write a rotation key. Press **Play** to see the arm swing higher while the stand stays still.
3. Use **Edit binding** to preview how a part follows a joint. Apply the change or cancel the preview. Save the `.op` file and export a GLB to keep the joints, skin weights and animation clip.

[Build the same rig with the CLI](./docs/NATIVE_3D.md#native-skeletal-animation)

### Model from reference images with GPT (`main`)

Attach consistent front, side and back views to a vision-capable agent. Give it a scale reference and name the parts you want to edit later. A single view leaves the depth and hidden surfaces open to interpretation.

> Use the attached views to model a desk lamp in OP Studio. Name the parts base, arm, hinge and shade. Match the front silhouette first. Set the shade depth from the side view and keep the hinge separate. Use Satin on the shade and Iron on the hinge. Render front and side checks, list any mismatches and change only the affected parts. Keep the editable source and export a GLB.

The built-in [image-to-3d skill](./crates/op-ai-skills/skills/knowledge/image-to-3d.md) guides the agent from measurements to editable geometry. Use lofts for changing cross sections, sweeps for curved trim and relief for surface detail. On `main`, choose from 12 finishes including stone, gold, timber, glaze, silk, fur and pearl. Tune clearcoat, sheen, anisotropy, texture scale and openwork. Try **Pat** to preview a local deformation. This interaction stays in the editor.

## AI-Native Design

Choose a provider in **Agent Settings**. The desktop app can also connect to local clients such as Claude Code, Codex, OpenCode and Copilot. The browser editor uses built-in API providers. For a first UI task, try this prompt on a new page.

> Design a desktop orders dashboard with a filter bar, a sortable table and a detail drawer. Create reusable status badges and shared color variables. Link a row to the detail screen. Keep labels editable and show me the layer names.

Select a single result and ask for a focused change, such as “Make the selected drawer narrower and keep the table fixed.” For larger projects, agent teams can divide a page into sections. Use the style guide and a shared component kit to keep the results consistent.

<a id="automation"></a>

## CLI — `op`

The CLI drives OP Studio through HTTP MCP. Use `op start` to control the desktop canvas, `op start --web` for the browser editor, or `op start --headless --file study.op` for a local file. Check `op status` before writing. [CLI commands and flags](./crates/op-cli/src/usage.txt)

### Create, inspect, edit and export a pendant (`main`)

From the root of a [source checkout](#development) on macOS or Linux, build the CLI and desktop host together. This example uses a dedicated local port and a new file. Choose an unused port and filename. The shell function calls the local build directly, so any existing `op` command keeps working.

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

Use the returned `nodeId` in place of `n1` below. The [pendant recipe](./docs/examples/pendant.json) gives the pearl and loop separate part IDs. This edit changes the pearl's finish and the camera angle.

```sh
NODE_ID=n1
studio_cli 3d get "$NODE_ID" --part drop
studio_cli 3d update "$NODE_ID" '{"part":{"id":"drop","clearcoat":0.65,"coat_roughness":0.18},"view":{"yaw":45,"spin":false}}'
studio_cli 3d export "$NODE_ID" --output pendant.glb
studio_cli stop
```

Open `study.op` to continue editing. Inspect `pendant.glb` in a glTF viewer and look for the `drop` and `loop` mesh nodes.

### Automate a 2D workflow

- Import a Figma file with `op import:figma dashboard.fig --out dashboard.op`.
- With the target document open, use `op design @page.json` for a batch of edits and `op design:lint` to inspect the result.
- Run `op codegen:export --framework react-tailwind --out ./ui` to generate source from the design.
- Use `op export-deck --output slides.pptx` to export the boards on the active page.

### Connect an MCP client

Use the **full** tool catalog for modeling. The lean catalog omits the 3D tools. Check the connected document and the tools returned by `op tools`. The desktop binary also supports stdio with `--mcp <path>`.

| Task | MCP tools |
| --- | --- |
| Plan the design | `get_guidelines`, `get_style_guide_tags`, `get_style_guide` |
| Build a page in passes | `design_skeleton`, `design_content`, `design_refine` |
| Create or revise a model | `create_3d_scene`, `get_3d_scene`, `update_3d_scene` |
| Export one item or a batch | `export_item`, `export_nodes` |

On `main`, request `get_guidelines` with `{"topic":"image-to-3d"}` or run `./target/debug/op skill:export image-to-3d --out ./skills` for a local copy. The modeling tools take structured geometry. [MCP examples](./docs/NATIVE_3D.md#from-references-to-a-native-model) · [Agent skill](https://github.com/ZSeven-W/openpencil-skill)

## Features

| Workflow | What you can edit or export |
| --- | --- |
| Drawing and layout | Draw vectors with the pen and boolean tools. Use frames, constraints, alignment guides, snapping, auto layout and multiple pages. Import images, SVGs and Iconify icons. |
| Navigation | On `main`, use **Cmd/Ctrl + click** to select a nested layer. **Cmd/Ctrl + F** searches page names, boards, layer names and text across the document. Use **Return to origin** to restore your previous view. |
| Design systems | Bind colors, numbers and strings to variables, switch theme axes and override component instances. Reuse UI kits and export CSS custom properties. |
| Import and capture | Import Figma `.fig`, HTML or browser snapshots. Start from a template, import a DESIGN.md style guide or use the [Chrome capture extension](./packages/op-chrome-extension/README.md). |
| Prototyping | Draw and adjust screen connections, label flows and inspect hotspots in Preview. On `main`, exported animated HTML supports a deterministic frame clock for repeatable captures. |
| 3D modeling | Combine six solid types and custom surfaces. Group, name, hide and lock parts. Edit transforms, surface relief, materials, lighting and camera settings. Export visible parts to GLB. |
| Motion and sound | Scrub clips on the timeline. Render MP4, GIF, APNG or PNG sequences, or export supported motion as Lottie. See the [audio workflow](./crates/op-audio/README.md) for importing, mixing and generating sound. |
| Presentations | Start from a slide template, review the slide order in the rail and present in the editor. Export PDF, standalone HTML, editable PPTX or video. |
| Assets and code | Export PNG, JPEG, WebP, SVG and PDF. Generate React + Tailwind, HTML + CSS, Vue, Svelte, Flutter, SwiftUI, Jetpack Compose or React Native. See [CLI export options](./crates/op-cli/src/usage.txt). |
| Team editing | Pair peers, see remote cursors and review individual conflicts. [Collaboration boundaries](./docs/security/p2p-collaboration-threat-model.md) describe LAN sessions, admission and relay behavior. |
| Git | Clone a repository, switch branches, pull and push from the editor. Folder mode includes a three-way merge and per-node conflict resolution. |

<a id="embed"></a>

### Choose an integration

| Need | Package or guide |
| --- | --- |
| Display a read-only design in a website | [JavaScript viewer](./packages/op-studio-web-sdk/README.md) · [React](./packages/op-studio-web-sdk-react/README.md) · [Vue](./packages/op-studio-web-sdk-vue/README.md) |
| Edit documents inside a host app | [Portable editor on `main`](./packages/op-embedded-canvas/README.md) for standalone HTML, Qwen Work and WorkBuddy. Open and save local files explicitly. |
| Work inside an IDE or agent | [VS Code](./packages/op-vscode/README.md) · [Codex](./packages/op-codex/README.md) · [DeepSeek Harness](./packages/op-dsh/README.md) · [Qoder](./packages/op-qoder/README.md) · [Doubao](./packages/op-doubao/README.md) |
| Run a full browser editor | [Start the web host](#development) locally or use the [Docker image](#docker). The browser editor uses built-in providers. Local CLI and ACP agent integrations run on desktop. |

### Large documents and 3D interaction on `main`

The native editor retains unchanged boards while you drag a layer, reuses edge pixels during zoom and draws a final sharp frame when the gesture ends. Moving a model in the 3D stage updates the live pose and inspector together. Releasing the pointer writes the pose to the document as one undo step. For an independent model, the editor can update its 3D data without laying out the other boards again.

To measure on your hardware, run the [dense canvas probe](./crates/op-host-native/tests/large_doc_frame_probe.rs) or the [3D rotation probe](./crates/op-host-native/tests/model3d_frame_probe.rs). Both use the native wgpu renderer and include pixel readback. The canvas probe generates 100 boards with 10,100 nodes in total. The 3D probe needs an editable `.op` model with an unlocked visible part.

```sh
cargo test --release -p op-host-native --features desktop-host --test large_doc_frame_probe dense_board_ -- --ignored --nocapture --test-threads=1
OP_PERF_3D=docs/examples/native-3d.op cargo test --release -p op-host-native --features desktop-host --test model3d_frame_probe -- --ignored --nocapture
```

## Keyboard Shortcuts

On `main`, use **Cmd+F** on macOS or **Ctrl+F** on Windows and Linux to search text, pages, boards and layers in this file. Type to filter, use ↑ or ↓ to choose a result and press Enter to jump. Esc keeps the new location. **Return to origin** restores the previous page, selection and viewport.

| Key         | Action            |     | Key           | Action                    |
| ----------- | ----------------- | --- | ------------- | ------------------------- |
| `M`         | Motion timeline |     | `Esc`         | Exit the 3D stage       |
| `V`         | Select            |     | `Cmd+S`       | Save                      |
| `R`         | Rectangle         |     | `Cmd+Z`       | Undo                      |
| `O`         | Ellipse           |     | `Cmd+Shift+Z` | Redo                      |
| `L`         | Line              |     | `Cmd+C/X/V/D` | Copy/Cut/Paste/Duplicate  |
| `T`         | Text              |     | `Cmd+G`       | Group                     |
| `F`         | Frame             |     | `Cmd+Shift+G` | Ungroup                   |
| `P`         | Pen tool          |     | `Cmd+Shift+P` | Export (PNG/JPG/WEBP/PDF) |
| `H`         | Hand (pan)        |     | `Cmd+Shift+C` | Code panel                |
| `Del`       | Delete            |     | `Cmd+Shift+V` | Variables panel           |
| `[ / ]`     | Reorder           |     | `Cmd+J`       | AI chat                   |
| Arrows      | Nudge 1px         |     | `Cmd+,`       | Agent settings            |
| `Cmd+Alt+U` | Boolean union     |     | `Cmd+Alt+S`   | Boolean subtract          |
| `Cmd+Alt+I` | Boolean intersect |     | `Cmd+Shift+S` | Save As                   |

<a id="development"></a>

## Cloning (with submodules)

For Windows prerequisites, see the [Windows build guide](./docs/build_windows/BUILD_WINDOWS.md).

```bash
git clone --recurse-submodules https://github.com/ZSeven-W/op-studio.git
cd op-studio
# Or already cloned — sync first so stale submodule URLs pick up .gitmodules changes:
git submodule sync --recursive && git submodule update --init --recursive
```

Three submodules live under `vendor/`, all public and fetched over HTTPS (no SSH key needed): `jian` (wgpu UI framework — widgets/render/events), `casement` (winit fork), and `agent` (`agent-rs` — cross-product Rust agent runtime, shared by OP + Zode). `vendor/anthropic-agent-sdk` is tracked in-tree, not a submodule.

## Quick Start (Development)

```bash
# Web dev server (builds the wgpu wasm bundle, then runs the headless web host)
bash scripts/start-web-rust.sh
```

Browser-entered built-in provider, image-generation, and Openverse credentials
are kept in same-origin `localStorage`
(`openpencil-rust-web-credentials`) by default,
separate from ordinary web preferences. A credential needed by an AI request is
sent with that request, but the daemon does not write the browser snapshot to
`settings.json`.

Private deployments can opt into server persistence with
`OPENPENCIL_PERSIST_WEB_CREDENTIALS_SERVER=true`. This setting is
deployment-wide; each accepted browser snapshot replaces the shared
browser-owned copy. Enable it only for a trusted, access-controlled deployment
with one active administrator profile, behind HTTPS. Turning the setting off
removes previously persisted browser-owned credentials at the next startup
while preserving operator-owned configuration. As with all `localStorage`,
same-origin scripts can read these values, so the web origin must be protected
from untrusted scripts and XSS. Before downgrading to a release that predates
this switch, turn it off and start the current release once to scrub the
browser-owned copy.

The web host supports built-in API-key agents only. CLI and ACP agents remain
native-only: they are not shown in the web model picker, stored in browser
credential snapshots, synchronized to the server, or exposed through web
connect routes. The local web daemon answers browser requests only from its own
origin on a loopback host or an IP address, and credential and AI endpoints
additionally require a loopback/localhost origin by default. A public reverse
proxy must set `OPENPENCIL_WEB_ALLOWED_ORIGINS` to a comma-separated list of
exact origins, for example `https://studio.example.com`.

Server persistence does not permit browser-controlled requests to loopback,
private, link-local, metadata, or reserved provider endpoints. A trusted private
deployment that intentionally uses an internal provider must separately set
`OPENPENCIL_WEB_AI_ENDPOINT_ALLOWLIST` to a comma-separated list of exact URL
origins, for example `http://127.0.0.1:11434,https://llm.internal.example`.

Or run as a desktop app:

```bash
cargo run --locked -p op-host-desktop --bin openpencil-desktop
```

> Use the [pinned Rust toolchain](./rust-toolchain.toml). The SDKs and plugins list their JavaScript build dependencies in their package guides.

### Docker

Tagged Rust releases publish a single web-host image. The retired TypeScript images with bundled AI CLIs are no longer published.

| Image | Includes |
| --- | --- |
| `ghcr.io/zseven-w/op-studio-web:vX.Y.Z` | Rust web host, wasm bundle, and wgpu assets (`linux/amd64`, `linux/arm64`) |

The web UI exposes built-in agent profiles only; Claude/Codex/OpenCode/Copilot CLI tooling is not bundled into Docker images.

**Run:**

```bash
VERSION="$(scripts/workspace-version.sh)"
docker run -d -p 127.0.0.1:3100:3100 "ghcr.io/zseven-w/op-studio-web:v${VERSION}"
```

Then open `http://localhost:3100/`.

**Use it from another device (LAN / Tailscale):**

Publish the port on the host's private address instead, then open `http://<private-ip>:3100/` on the other device. Agents can use the same document at `http://<private-ip>:3100/mcp`.

```bash
docker run -d -p <private-ip>:3100:3100 "ghcr.io/zseven-w/op-studio-web:v${VERSION}"
```

If Docker reports `cannot assign requested address` (OrbStack on macOS cannot bind the Mac's own IP), use `-p 3100:3100`, which listens on every interface.

There is no login in this mode: anyone who can reach the port can read and edit the document, so keep it on a network you trust. To open it by host name (for example a Tailscale MagicDNS name) rather than IP address, add `-e OPENPENCIL_WEB_ALLOWED_ORIGINS=http://<host-name>:3100`.

**Build locally:**

```bash
docker build -f Dockerfile.web-rust -t op-studio-web .
docker run -p 127.0.0.1:3100:3100 op-studio-web
```

## Tech Stack

|                 |                                                                                            |
| --------------- | ------------------------------------------------------------------------------------------ |
| **Core**        | Rust workspace (`crates/`) — editor state, widgets, hosts, MCP, AI, codegen                 |
| **Rendering**   | Jian · wgpu (Rust / WebAssembly) |
| **UI framework** | jian — vendored pure-Rust wgpu UI framework: widgets, layout, events, hot reload (`vendor/jian`) |
| **Windowing**   | winit (vendored `casement` fork)                                                            |
| **Desktop**     | Native binary `openpencil-desktop` — no browser engine                                      |
| **Web SDK**     | `@zseven-w/op-studio-web-sdk` + React 19 / Vue 3 adapters — read-only `.op` viewer (TypeScript)              |
| **CLI**         | `op` — terminal control, batch design DSL                                                   |
| **AI**          | Built-in Rust agent runtime · Anthropic SDK · Claude Agent SDK · OpenCode SDK · Copilot SDK |
| **Lint**        | clippy · rustfmt (Rust) · oxlint · oxfmt (web SDK)                                          |
| **File format** | `.op` — JSON-based, human-readable, Git-friendly                                            |

## Ecosystem

OP Studio is part of a family of pure-Rust, AI-native tools from **[ZSeven-W](https://github.com/ZSeven-W)**. They compose: `jian` renders OP Studio, `agent-rs` runs its agents, `noema` remembers, and `zode` designs from the terminal.

| Project | What it is |
| ------- | ---------- |
| <img src="./screenshot/logo-dsh-openpencil.png" alt="DSH OP Studio" width="40" /> **[DSH OP Studio](./packages/op-dsh)** | DeepSeek Harness plugin for OP Studio — exact multi-frame `.op` previews, an interactive canvas, and a managed editor with agent-native design tools, right inside a conversation. |
| **[Codex OP Studio](./packages/op-codex)** | Codex plugin for OP Studio — an interactive Rust/WASM canvas for AI-assisted UI design with one-prompt setup, selection refinement, and `.op` round-trip saves. |
| <img src="./screenshot/logo-zode.png" alt="Zode logo" width="40" /> **[Zode](https://github.com/ZSeven-W/zode)** | Open-source, AI-native coding assistant for your terminal — a fast Rust TUI (`ratatui`) that reads your code, runs commands, searches files, and manages git. Drives OP Studio over MCP. |
| **[agent-rs](https://github.com/ZSeven-W/agent-rs)** | A pure-Rust async runtime for shipping LLM agents — multi-provider, tool-capable end-to-end, structured permissions, real MCP, zero `unsafe`. Powers OP Studio's built-in agent runtime (`vendor/agent`) and Zode. |
| <img src="./screenshot/logo-jian-rounded.png" alt="jian logo" width="40" /> **[jian](https://github.com/ZSeven-W/jian)** | Pure-Rust, wgpu UI framework — widgets, layout, events, and hot reload in one stack. Turns a declarative `.op` document into a native, AI-controllable app with no JS runtime, no DOM, no Electron. OP Studio's UI framework (`vendor/jian`). |
| <img src="./screenshot/logo-noema-rounded.png" alt="noema logo" width="84" /> **[noema](https://github.com/ZSeven-W/noema)** | Local-first, non-vector memory system for coding agents. Durable memory as inspectable files, a review queue for new entries, and lexical (embedding-free) recall — works across Zode, Codex, Claude Code, and MCP runtimes. |

## Project Structure

The desktop and browser editors share a Rust document model. [Jian](./vendor/jian) provides widgets and GPU rendering. [The editor core](./crates/op-editor-core) owns document edits and undo, while [the host layer](./crates/op-editor-host-core) connects them to each platform.

<details>
<summary>Browse the workspace</summary>

```text
op-studio/
├── crates/                   Rust workspace — the product
│   ├── op-editor-core/       Canonical `.op` (PenDocument) editor state + EditorCommand + design variables
│   ├── op-editor-ui/         Platform-free widgets + RenderBackend facade (wasm32-clean)
│   ├── op-editor-host-core/  Transport-free host state machines shared by all hosts
│   ├── op-collab/            Open collaboration wire types, canonical hashes, and exact document apply
│   ├── op-collab-transport/  Native Noise/TCP transport, bounded admission, and optional LAN discovery
│   ├── op-collab-smoke/      Two-process authenticated collaboration recovery matrix
│   ├── op-host-native/       Native host lib — winit + wgpu (desktop + mobile)
│   ├── op-engine-ffi/        Player C ABI — embed the canvas in iOS / Android shells
│   ├── op-engine-jni/        Android JNI marshalling layer for op-engine-ffi
│   ├── op-host-web/          Browser bundle — wasm32 cdylib, wgpu renderer
│   ├── op-host-desktop/      Desktop binary `openpencil-desktop`; also the `--serve-web` daemon
│   ├── op-host-services/     Headless serve-web / MCP daemon lib
│   ├── op-host-web-server/   Thin GL-free web-server binary
│   ├── op-cli/               CLI tool — `op` command
│   ├── op-mcp/               MCP server — tools, batch design, layered workflow
│   ├── op-ai/                AI providers, chat runtime, streaming
│   ├── op-ai-skills/         AI prompt skill engine (phase-driven prompt loading)
│   ├── op-orchestrator/      Concurrent agent-team orchestration
│   ├── op-codegen/           Code generators (React, HTML, Vue, Flutter, ...)
│   ├── op-figma/             Figma .fig file parser and converter
│   ├── op-git/               Git integration — clone, branch, push/pull, merge
│   └── ...                   op-opmerge / op-pen-loader / op-design-lint / op-i18n /
│                             op-config-store / op-process-io / op-acp / op-smoke / ...
├── packages/                 Web SDK & editor/agent integrations
│   ├── op-embedded-canvas/    Portable WebAssembly editor
│   ├── op-studio-web-sdk/           Read-only `.op` web viewer SDK (wraps the wasm bundle)
│   ├── op-studio-web-sdk-react/     React 19 adapter
│   ├── op-studio-web-sdk-vue/       Vue 3 adapter
│   ├── op-vscode/            VS Code extension for `.op` and `.fig` editing
│   ├── op-chrome-extension/  Chrome extension for capturing rendered web pages
│   ├── op-dsh/               DeepSeek Harness plugin (`@zseven-w/dsh-openpencil`)
│   └── op-codex/             Codex plugin (`@zseven-w/codex-openpencil`)
├── vendor/                   Vendored subsystems (git submodules)
│   ├── jian/                 wgpu UI framework — widgets/render/events
│   ├── casement/             winit fork
│   └── agent/                Cross-product Rust agent runtime (agent-rs)
└── .githooks/                Pre-commit version drift check
```

</details>

## Scripts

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

# Version synchronization (run from repository root)
scripts/sync-version.sh                            # Sync all managed versions from root Cargo.toml
tools/check-version-sync.sh                        # Verify all managed versions match root Cargo.toml
```

### Rust workspace details

The workspace pins Rust in [rust-toolchain.toml](./rust-toolchain.toml). Use the desktop-host feature when testing native input or paint changes.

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

**Entry crates (`crates/` — build targets):**

| Crate           | Category                                                                          | wasm32           |
| --------------- | -------------------------------------------------------------------------------- | ---------------- |
| op-host-web     | Browser bundle entry — wasm32 cdylib, renders via wgpu                       | ✅               |
| op-host-native  | Native host lib — WidgetHostNative + wgpu backend (desktop + mobile)      | ❌ (native only) |
| op-engine-ffi   | Player C ABI — one engine, three shells (iOS Metal / Android EGL / host raster)     | ❌ (native only) |
| op-engine-jni   | Android JNI marshalling layer for op-engine-ffi (engine thread, registry, callbacks) | ❌ (native only) |
| op-host-desktop | Desktop binary `openpencil-desktop` (winit + wgpu) — also the `--serve-web` daemon that hosts the web bundle | ❌ (native only) |
| op-cli          | `op` command-line tool                                                           | ❌ (native only) |

**Shared library crates:** `op-editor-core` (canonical `.op` state), `op-editor-ui` (platform-free widgets + `RenderBackend`), `op-editor-host-core` (transport-free host state machines), `op-collab` (open, transport-free collaboration protocol/hash/exact apply), `op-collab-transport` (native Noise/TCP, bounded admission, and optional LAN discovery), `op-mcp`, `op-ai`, `op-ai-skills`, `op-codegen`, `op-orchestrator`, `op-figma`, `op-git`, `op-opmerge`, `op-pen-loader`, `op-design-lint`, `op-config-store`, `op-process-io`, `op-acp`, `op-i18n`, `op-rpc-transport` — plus `op-collab-smoke` (authenticated two-process collaboration/recovery matrix) and `op-smoke` (headless design-turn test runner). The mobile players live in `packaging/` (`ios` + `android` shells over `op-engine-ffi` / `op-engine-jni`).

**Submodule:** `vendor/agent` → `github.com/ZSeven-W/agent-rs` (cross-product Rust agent runtime).

## Contributing

Contributions are welcome! See [CLAUDE.md](./CLAUDE.md) for architecture details and code style.

1. Fork and clone
2. Enable the version drift check: `git config core.hooksPath .githooks`
3. Create a branch: `git checkout -b feat/my-feature`
4. Run checks: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
5. Commit with [Conventional Commits](https://www.conventionalcommits.org/): `feat(canvas): add rotation snapping`
6. Open a PR against `main`

## Roadmap

Checked items are available on `main`. See the [release notes](https://github.com/ZSeven-W/op-studio/releases/latest) for the packaged build.

- [x] 2D design, variables, components, Figma import and interactive prototypes
- [x] Native 3D stage, part-level editing and GLB export
- [x] Image-to-3D skill and structured modeling with MCP and the CLI
- [x] Motion timeline, presentation decks and audiovisual export
- [x] Live collaboration, Git integration and a localized interface
- [x] Read-only web SDKs and the portable editor
- [ ] Plugin system

## Contributors

<a href="https://github.com/ZSeven-W/op-studio/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=ZSeven-W/op-studio" alt="Contributors" />
</a>

## Sponsors

OP Studio is free and open-source. Development is funded by people who find it useful — thank you for keeping the canvas open.

<a href="https://github.com/mrqyun" title="MrQyun">
  <img src="https://wsrv.nl/?url=github.com/mrqyun.png&w=128&h=128&mask=circle&maxage=7d" width="64" height="64" alt="MrQyun" />
</a>

Thanks to **[MrQyun](https://github.com/mrqyun)** — want your name here too? **[Become a sponsor →](https://github.com/sponsors/ZSeven-W)**

## Community

<a href="https://discord.gg/h9Fmyy6pVh">
  <img src="./screenshot/logo-discord.svg" alt="Discord" width="16" />
  <strong> Join our Discord</strong>
</a>
— Ask questions, share designs, suggest features.

**Recognized community: [LINUX DO](https://linux.do/)**

## Forked Third-Party Libraries

We are grateful to the upstream maintainers whose work OP Studio builds on. These copies are maintained only for OP Studio-specific integration needs:

- **[casement](https://github.com/ZSeven-W/casement)** — forked from **[winit](https://github.com/rust-windowing/winit)**.
- **[anthropic-agent-sdk](./vendor/anthropic-agent-sdk)** — vendored from **[bartolli/anthropic-agent-sdk](https://github.com/bartolli/anthropic-agent-sdk)** and maintained as a local fork.

Each project remains subject to its respective upstream license.

## Assessments

[![MseeP.ai Security Assessment Badge](https://mseep.net/pr/zseven-w-openpencil-badge.png)](https://mseep.ai/app/zseven-w-openpencil)

## License

[MIT](./LICENSE) — Copyright (c) 2026 ZSeven-W
