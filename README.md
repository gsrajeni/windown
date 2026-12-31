<div align="center">

# WinDown

**A blazingly fast, featherlight, 100% pure-Rust cross-platform Markdown editor ported from [MacDown](https://macdown.uranusjr.com/).**

Zero Electron · Zero Node.js · Zero WebView bloat · Single native GPU-accelerated executable

[![Release](https://img.shields.io/github/v/release/gsrajeni/windown?style=flat-square&color=2563eb)](https://github.com/gsrajeni/windown/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/gsrajeni/windown/ci.yml?style=flat-square&label=build)](https://github.com/gsrajeni/windown/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-22c55e?style=flat-square)](LICENSE)
[![Rust](https://img.shields.io/badge/100%25-Pure%20Rust-f97316?style=flat-square&logo=rust&logoColor=white)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-64748b?style=flat-square)](#download--installation)

[Download](#download--installation) · [Screenshots](#screenshots) · [Usage](#usage-guide) · [Features](#features) · [Shortcuts](#keyboard-shortcuts) · [Build from Source](#building-from-source)

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/hero-dark.png">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.png">
  <img alt="WinDown Live Split-Pane Editor and Preview" src="docs/screenshots/hero-light.png" width="100%">
</picture>

</div>

---

## Download & Installation

Grab the latest prebuilt release from the **[Releases page](https://github.com/gsrajeni/windown/releases/latest)**:

| Platform | Download | Notes |
|:---|:---|:---|
| **Windows (Installer)** | [**`WinDown-1.0.1-x64-Setup.exe`**](https://github.com/gsrajeni/windown/releases/download/v1.0.1/WinDown-1.0.1-x64-Setup.exe) | Recommended · Guided wizard, Installed Apps entry, Start Menu, `.md` associations, optional `PATH` |
| **Windows (Portable)** | [**`WinDown-1.0.1-x64-portable.zip`**](https://github.com/gsrajeni/windown/releases/download/v1.0.1/WinDown-1.0.1-x64-portable.zip) | Standalone executable, no installation required |
| **macOS (Universal)** | [**`WinDown-1.0.1-macos-universal.dmg`**](https://github.com/gsrajeni/windown/releases/download/v1.0.1/WinDown-1.0.1-macos-universal.dmg) | Apple Silicon (`arm64`) + Intel (`x86_64`) `WinDown.app` — drag to `Applications` |
| **Linux (`x86_64`)** | [**`WinDown-1.0.1-x86_64-linux.tar.gz`**](https://github.com/gsrajeni/windown/releases/download/v1.0.1/WinDown-1.0.1-x86_64-linux.tar.gz) | Standalone native binary |

### Quick Setup

<details>
<summary><b>Windows</b></summary>

1. Run **`WinDown-1.0.1-x64-Setup.exe`** and follow the setup wizard (supports both per-user without admin rights and all-users in `Program Files`).
2. WinDown automatically enlists in **Settings → Apps → Installed Apps** (with a clean uninstaller), adds **Start Menu** & optional **Desktop** shortcuts, registers `.md` / `.markdown` / `.mdown` / `.mkd` **Open With** file associations, and optionally adds `windown` to your `PATH`.

</details>

<details>
<summary><b>macOS (Apple Silicon & Intel)</b></summary>

1. Open **`WinDown-1.0.1-macos-universal.dmg`** and drag **`WinDown.app`** into your **`Applications`** folder.
2. Launch **WinDown** from Applications, Spotlight, or right-click any `.md` file → **Open With → WinDown**.

</details>

<details>
<summary><b>Linux (x86_64)</b></summary>

```bash
tar -xzf WinDown-1.0.1-x86_64-linux.tar.gz
chmod +x windown
./windown
```

</details>

---

## Screenshots

### Light Mode (`Mou Fresh Air+` + `GitHub2`)
YAML front-matter cards, 2D coordinate-aligned GFM tables, inline code pills, and live syntax highlighting:

![WinDown Light Mode](docs/screenshots/hero-light.png)

### Dark Mode (`Tomorrow+` + `Clearness Dark`)
One-click Light/Dark toggle in the toolbar, with all 15 Mou `.style` editor themes and 6 MacDown `.css` preview stylesheets:

![WinDown Dark Mode](docs/screenshots/hero-dark.png)

### Native Mermaid Diagrams & Offline TeX Math
Flowcharts, sequence diagrams, Graphviz DOT graphs, and TeX/LaTeX equations rendered natively on the GPU with zero external CDNs:

![WinDown Diagrams and TeX Math](docs/screenshots/diagrams-and-math.png)

---

## Usage Guide

### 1. Editing & Live Preview
- **Split-Pane Editing**: Write Markdown in the left editor and see instant GPU-rendered output on the right. Drag the center divider to resize, double-click it to reset `1:1`, or use **Layout** (`3:1`, `1:1`, `1:3`, Editor-only, Preview-only, or Editor on Right).
- **Document Outline**: Click **Outline** in the toolbar to jump directly to any heading in large technical specs.
- **Interactive Task Lists**: Click checkboxes (`- [ ]` / `- [x]`) right inside the live preview to toggle them in your source Markdown.
- **Multi-Tab & Drag-and-Drop**: Open multiple `.md` files in tabs or drag files directly onto the window.
- **Theme & Style Switchers**: Click the **Editor** or **Preview** pill in the bottom status bar to switch themes/stylesheets on the fly, or toggle **Light / Dark** in the top-right toolbar.

### 2. Exporting HTML & Vector PDF
- **From the Toolbar / Menu**:
  - Click **HTML** (`File → Export → HTML…`) to export a self-contained HTML page using MacDown's `Default.handlebars` template (with optional embedded CSS and `syntect` syntax highlighting).
  - Click **PDF** (`File → Export → PDF…`) to export a publication-grade multi-page vector PDF with native TrueType fonts, styled tables, shaded syntax-highlighted code blocks, vector diagrams, and clickable links.
- **HTML Source & Clipboard**: Copy rendered HTML via `Ctrl+Alt+C` / `⌥⌘C` or inspect it live via `View → HTML Source`.

### 3. Command-Line Interface (`windown`)
Use `windown` from your terminal to open files, pipe stdin, open `x-windown://` / `x-macdown://` URLs, or batch-export headlessly:

```bash
# Open one or more Markdown files in WinDown
windown README.md docs/spec.md

# Pipe Markdown directly from stdin
cat notes.md | windown -

# Headless batch export to standalone HTML or Vector PDF
windown --export-html README.md README.html
windown --export-pdf  README.md README.pdf

# Check version or all CLI flags
windown --version
windown --help
```

### 4. Custom Styles, Themes & Plug-ins
WinDown automatically provisions user customization directories on first launch (accessible via **Preferences → Reveal** and **Reload**):

| OS | Config Directory |
|:---|:---|
| **Windows** | `%APPDATA%\WinDown\` (`Styles/`, `Themes/`, `PlugIns/`) |
| **macOS** | `~/Library/Application Support/WinDown/` |
| **Linux** | `~/.config/windown/` |

Drop any custom `.css` preview stylesheet into `Styles/`, any Mou `.style` theme into `Themes/`, or executable text-transform scripts into `PlugIns/`.

---

## Features

### Live Split Editor & Native Preview
- **Real-Time Live Preview** (or manual `Ctrl+R` / `⌘R` render mode) with synchronized header-interpolated scrolling (`syncScrollers`).
- **Word Count Widget**: Live bottom status selector switching between **Words**, **Characters**, and **Characters (no spaces)**.

### Complete Hoedown & Extended Markdown Support
All 11 configurable Markdown extensions from MacDown's **Markdown** preference pane:
- **Tables**: 2D coordinate-aligned GFM pipe tables with Left, Center, and Right alignment and automatic horizontal scroll for wide tables.
- **Fenced Code Blocks**: `` ``` `` and `~~~` with 100+ language `syntect` syntax highlighting, language alias mapping, line numbers, and `None` / `Language name` / `Custom lang:info` accessory badges.
- **Typography & Inline Extensions**: Intra-word emphasis toggle (`A*maz*ing`), Strikethrough (`~~text~~`), Underline (`_text_`), Highlight (`==text==`), Superscript (`x^2`, `hoge^(fuga)`), Quote (`"text"`), Smartypants, context-aware Autolink, and auto-numbered Footnotes (`[^id]`).

### Advanced Rendering Extensions
- **Jekyll YAML Front-Matter**: Styled key/value card & tag pills (`--- ... ---`).
- **Interactive GFM Task Lists** & **`[TOC]`** clickable table of contents.
- **TeX / LaTeX Math**: Inline `\(...\)` & optional `$...$` plus block `$$...$$` & `\[...\]` rendered offline in native Unicode math typography and exported with MathJax support in HTML.
- **Mermaid & Graphviz Diagrams**: Pure-Rust layout & vector rendering for `mermaid` flowcharts, sequence diagrams, and `graphviz` / `dot` graphs — live on the GPU and embedded offline as `<svg>` in HTML and vector paths in PDF.

### Smart Programmer-Friendly Editing
- Auto-pairing and selection wrapping for 15 bracket/quote pairs (`()`, `[]`, `{}`, `<>`, `""`, `''`, CJK & guillemet quotes) and Markdown delimiters (`*`, `_`, `` ` ``, `=`, `~`).
- Smart pair Backspace deletion & 4-space soft-tab Backspace unindent.
- Auto-continuation and auto-incrementing of ordered lists, unordered lists, task lists, and blockquotes on `Enter`.
- Smart `Home` key, Find & Replace bar (`Ctrl+F` / `Ctrl+H`), Case Transformations, and built-in **Plug-ins** (`Format & Align Markdown Tables`, `Sort Lines`, `[TOC]`, front-matter, diagram templates).

---

## Keyboard Shortcuts

| Action | Windows / Linux | macOS |
|:---|:---|:---|
| New / Open / Save / Save As | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` | `⌘N` / `⌘O` / `⌘S` / `⇧⌘S` |
| Preferences | `Ctrl+,` | `⌘,` |
| Strong / Emphasize / Underline | `Ctrl+B` / `Ctrl+I` / `Ctrl+U` | `⌘B` / `⌘I` / `⌘U` |
| Inline Code / Comment | `Ctrl+K` / `Ctrl+/` | `⌘K` / `⌘/` |
| Strikethrough / Highlight | `Ctrl+Shift+X` / `Ctrl+Shift+H` | `⇧⌘X` / `⇧⌘H` |
| Heading 1–6 / Paragraph | `Ctrl+1`..`6` / `Ctrl+0` | `⌘1`..`6` / `⌘0` |
| Ordered / Unordered / Blockquote | `Ctrl+Shift+O` / `Ctrl+Shift+U` / `Ctrl+Shift+Q` | `⇧⌘O` / `⇧⌘U` / `⇧⌘Q` |
| Shift Right / Shift Left | `Ctrl+]` / `Ctrl+[` | `⌘]` / `⌘[` |
| Insert Link / Image | `Ctrl+L` / `Ctrl+Shift+I` | `⌘L` / `⇧⌘I` |
| Copy Rendered HTML | `Ctrl+Alt+C` | `⌥⌘C` |
| Toggle Editor / Preview Pane | `Ctrl+Shift+E` / `Ctrl+Shift+P` | `⇧⌘E` / `⇧⌘P` |
| Render Markdown Now | `Ctrl+R` | `⌘R` |
| Find / Find & Replace | `Ctrl+F` / `Ctrl+H` | `⌘F` / `⌘H` |

---

## Building from Source

Requires **Rust 1.85+** (`edition = "2024"`).

### Linux System Dependencies (Ubuntu / Debian)
```bash
sudo apt-get install -y libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libgtk-3-dev
```

### Build & Run
```bash
git clone https://github.com/gsrajeni/windown.git
cd windown
cargo test --all-targets
cargo run --release
```

---

## License & Credits

Released under the **MIT License** ([LICENSE](LICENSE)). Original MacDown design, bundled `.style` editor themes, `.css` preview stylesheets, and `help.md` tutorial are Copyright © 2014 Tzu-ping Chung and contributors.
