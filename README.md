# d2preview

A terminal-based preview tool for [D2](https://d2lang.com/) diagrams. Browse `.d2` files in a TUI file browser and see rendered previews directly in your terminal.

![d2preview screenshot](assets/screenshot.png)

## Features

- **File browser**: Navigate directories with vim-style keybindings (hjkl, g/G, PgUp/PgDn)
- **Live preview**: Renders D2 diagrams as images in the terminal
- **File watching**: Auto-refreshes when files change
- **Profiles**: Save different rendering presets (sketch mode, padding, fonts)
- **Clipboard**: Copy diagrams as vector (PDF/SVG) or PNG
- **Editor integration**: Open files in your editor with `o`

## Requirements

- [D2](https://d2lang.com/) must be installed and available in your PATH
- A terminal with graphics protocol support (see below)

## Installation

### Homebrew (macOS/Linux)

```bash
brew install oliversturm/d2preview/d2preview
```

### Shell script (macOS/Linux)

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/oliversturm/d2preview/releases/latest/download/d2preview-installer.sh | sh
```

### PowerShell (Windows)

```powershell
powershell -ExecutionPolicy Bypass -c "irm https://github.com/oliversturm/d2preview/releases/latest/download/d2preview-installer.ps1 | iex"
```

### npm

```bash
npm install -g d2preview
```

### Cargo

```bash
cargo install d2preview
```

### From source

```bash
git clone https://github.com/oliversturm/d2preview
cd d2preview
cargo build --release
```

### Pre-built binaries

Download pre-built binaries for your platform from the [releases page](https://github.com/oliversturm/d2preview/releases).

## Usage

```bash
d2preview              # Browse current directory
d2preview <folder>     # Browse specified folder
d2preview <file.d2>    # Preview specific file
```

## Terminal Compatibility

d2preview uses terminal graphics protocols to display images. Support varies by terminal:

| Terminal | Protocol | Status |
|----------|----------|--------|
| **Kitty** | Kitty Graphics | Fully supported |
| **WezTerm** | Kitty Graphics | Fully supported |
| **iTerm2** | Inline Images | Supported |
| **VS Code** | Sixel | Supported (requires setting)† |
| **Windows Terminal** | Sixel | Supported |
| **xterm** (with sixel) | Sixel | Supported |
| **mlterm** | Sixel | Supported |
| **foot** | Sixel | Supported |
| **contour** | Sixel | Supported |
| **Alacritty** | None | No image support* |

*Terminals without graphics support can still use d2preview for file browsing and editing. For diagram preview, use ASCII mode (see below).

†VS Code requires enabling terminal images in settings:
```json
"terminal.integrated.enableImages": true
```

### Protocol override

You can override the auto-detected protocol using the `D2PREVIEW_PROTOCOL` environment variable:

```bash
D2PREVIEW_PROTOCOL=sixel d2preview .        # Force Sixel
D2PREVIEW_PROTOCOL=kitty d2preview .        # Force Kitty Graphics
D2PREVIEW_PROTOCOL=iterm2 d2preview .       # Force iTerm2 Inline Images
D2PREVIEW_PROTOCOL=ascii d2preview .        # ASCII art (Unicode box-drawing)
D2PREVIEW_PROTOCOL=ascii-basic d2preview .  # ASCII art (basic characters only)
D2PREVIEW_PROTOCOL=none d2preview .         # Disable image display
```

This is useful for:
- Testing different protocols in terminals that support multiple (e.g., WezTerm supports both Kitty and Sixel)
- Terminals that aren't auto-detected but support a protocol
- Using ASCII mode over SSH or in terminals without graphics support
- Debugging display issues

### Checking your terminal

If images don't appear, your terminal may not support any graphics protocol. Consider:
- **macOS**: Kitty, WezTerm, or iTerm2
- **Linux**: Kitty, WezTerm, foot, or xterm with sixel
- **Windows**: Windows Terminal (with sixel support)
- **Cross-platform**: VS Code integrated terminal (with `terminal.integrated.enableImages` enabled)

## Keyboard Shortcuts

### Folder View

| Key | Action |
|-----|--------|
| `↑`/`k`, `↓`/`j` | Move selection |
| `g` / `G` | First / last item |
| `PgUp` / `PgDn` | Page up / down |
| `Enter` / `Space` | Open file preview |
| `n` / `m` / `s` | Sort by name / modified / size |
| `o` | Open in editor |
| `r` | Refresh file list |
| `q` / `Esc` | Quit |

### File View

| Key | Action |
|-----|--------|
| `←`/`h`, `→`/`l` | Previous / next file |
| `↑`/`k`, `↓`/`j` | Previous / next file |
| `Space` | Profile selection |
| `s` | Toggle sketch mode |
| `p` / `P` | Increase / decrease padding |
| `$` | Toggle scale (profile ↔ 1.0) |
| `S` | Save output (SVG or ASCII .txt) |
| `c` | Copy default format (vector or PNG) |
| `C` | Copy alternate format |
| `o` | Open in editor |
| `r` | Reset to defaults |
| `q` / `Esc` | Return to folder view |

## Configuration

See [config.md](config.md) for full configuration options including:
- File filtering and sorting
- Preview scale for HiDPI displays
- Editor configuration
- Rendering profiles with d2 options

Configuration file location:
- **macOS**: `~/Library/Application Support/d2preview/config.yaml`
- **Linux**: `~/.config/d2preview/config.yaml`
- **Windows**: `%APPDATA%\d2preview\config.yaml`

## License

MIT
