# WinDown

**WinDown** is a blazingly fast, featherlight, **100% pure-Rust** cross-platform Markdown editor ported from [MacDown](https://macdown.uranusjr.com/) for **Windows**, **Linux**, and **macOS**.

Zero Electron, zero Node.js, and zero WebView runtime bloat — compiled down to a single native GPU-accelerated executable.

---

## Installation

### Windows (Recommended Installer)
Download **`WinDown-1.0.0-x64-Setup.exe`** from the [Releases](https://github.com/gsrajeni/windown/releases) page and run the setup wizard:
- Installs WinDown cleanly (supports both per-user without admin rights and all-users installation)
- Registers **WinDown** in **Windows Settings → Apps → Installed Apps** (with a clean uninstaller)
- Adds **Start Menu** and optional **Desktop** shortcuts
- Registers `.md`, `.markdown`, `.mdown`, and `.mkd` **Open With / Default Apps** file associations
- Optionally adds `windown` to your `PATH` for terminal usage

A standalone portable archive (`WinDown-1.0.0-x64-portable.zip`) is also available on the Releases page, along with prebuilt archives for **Linux** and **macOS**.

---

## Features Ported from MacDown

### Live Two-Pane Split Editor & Native Preview
- **Real-Time Live Preview** (or manual `Ctrl+R` / `Cmd+R` render mode) with synchronized header-interpolated scrolling (`syncScrollers`).
- **Flexible Layout Controls**: Draggable split divider (double-click to reset `1:1`), `Left 3:1 Right`, `Left 1:1 Right`, `Left 1:3 Right`, `Hide Editor Pane`, `Hide Preview Pane`, and `Put Editor on Right`.
- **Multi-Tab & Drag-and-Drop**: Edit multiple Markdown documents simultaneously, open files via OS drag-and-drop, track dirty states, and `Revert to Saved`.
- **Word Count Widget**: Live bottom status selector switching between **Words**, **Characters**, and **Characters (no spaces)**, plus quick CSS Style & Editor Theme switchers and Document Outline jumper.

### Complete Hoedown & Extended Markdown Support
All 11 configurable Markdown extensions from MacDown's **Markdown** preference pane:
- **Tables** (GFM pipe tables with Left, Center, and Right alignment)
- **Fenced Code Blocks** (`` ``` `` and `~~~` with 100+ language `syntect` syntax highlighting, language alias mapping, line numbers, and `None` / `Language name` / `Custom lang:info` accessory badges)
- **Intra-word Emphasis** toggle (`A*maz*ing`)
- **Strikethrough** (`~~text~~`)
- **Underline** (`_text_` → `<u>` vs `<em>`)
- **Highlight** (`==text==` → `<mark>`)
- **Superscript** (`hoge^(fuga)` and `x^2`)
- **Quote** (`"text"` → `<q>`) & **Smartypants** typographic punctuation
- **Autolink** & **Footnotes** (`[^id]` auto-numbered in reference order)

### Advanced Rendering Extensions
- **Jekyll YAML Front-Matter**: Nested table rendering (`--- ... ---`).
- **Interactive GFM Task Lists**: Ordered & unordered `- [x]` / `- [ ]` checkboxes (clickable directly in the live preview to toggle source Markdown!).
- **Table of Contents**: `[TOC]` directive rendering hierarchical clickable document outlines.
- **TeX / LaTeX Math**: Inline `\(...\)` & optional `$...$` plus block `$$...$$` & `\[...\]` rendered offline in native Unicode math typography and exported with MathJax support in HTML.
- **Mermaid & Graphviz Diagrams**: Pure-Rust layout & SVG rendering for `mermaid` flowcharts, sequence diagrams, and `graphviz` / `dot` graphs — rendered live on the GPU and embedded offline as `<svg>` in exported HTML.

### Authentic Themes, Styles & Customization
- **All 15 Official MacDown / Mou `.style` Editor Themes**: `Mou Fresh Air(+)`, `Mou Night(+)`, `Mou Paper(+)`, `Solarized (Dark)(+)`, `Solarized (Light)(+)`, `Tomorrow(+)`, `Tomorrow Blue`, and `Writer(+)`.
- **All 6 Official MacDown `.css` Preview Stylesheets**: `Clearness`, `Clearness Dark`, `GitHub`, `GitHub2`, `Solarized (Dark)`, and `Solarized (Light)`.
- **User Custom Styles, Themes & Plug-ins**: Automatically provisioned in your OS config folder (`%APPDATA%\WinDown`, `~/.config/windown`, or `~/Library/Application Support/WinDown`) with 1-click **Reveal** and **Reload** buttons.

### Smart Programmer-Friendly Editing
- Auto-pairing and selection wrapping for 15 bracket/quote pairs (`()`, `[]`, `{}`, `<>`, `""`, `''`, CJK & guillemet quotes) and Markdown delimiters (`*`, `_`, `` ` ``, `=`, `~`).
- Smart pair Backspace deletion & 4-space soft-tab Backspace unindent.
- Auto-continuation and auto-incrementing of ordered lists, unordered lists, task lists, blockquotes, and indentation on `Enter` (pressing `Enter` on an empty list item exits the list).
- Smart `Home` key, Find & Replace bar (`Ctrl+F` / `Ctrl+H`), Case Transformations, and built-in + external script **Plug-ins** (`Format & Align Markdown Tables`, `Sort Lines`, `[TOC]`, front-matter, diagram templates, and custom scripts in `PlugIns/`).

### HTML & Vector PDF Export + CLI Utility
- **HTML Export** using MacDown's Handlebars template (`Default.handlebars`) with `Include CSS stylesheet` & `Include code syntax highlighting` options, plus `Copy HTML` and live **HTML Source Inspector**.
- **Pure-Rust Multi-Page Vector PDF Export** (`File → Export → PDF…` or `--export-pdf`).
- **Command-Line Tool (`windown`)**: Open files, pipe `stdin`, open `x-windown://` / `x-macdown://` URLs, or batch-convert documents headlessly:

```bash
windown README.md
cat notes.md | windown -
windown --export-html README.md README.html
windown --export-pdf  README.md README.pdf
```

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

## Building from Source (Windows, Linux, macOS)

Requires **Rust 1.85+** (`edition = "2024"`).

### Linux System Dependencies (Ubuntu / Debian)
```bash
sudo apt-get install -y libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libgtk-3-dev
```

### Build & Run
```bash
git clone https://github.com/gsrajeni/windown.git
cd windown
cargo test
cargo run --release
```

---

## License & Credits

Released under the **MIT License**. Original MacDown design, bundled `.style` editor themes, `.css` preview stylesheets, and `help.md` tutorial are Copyright © 2014 Tzu-ping Chung and contributors.
