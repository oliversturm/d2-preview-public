# Configuration

d2preview uses a YAML configuration file located at:

- **macOS**: `~/Library/Application Support/d2preview/config.yaml`
- **Linux**: `~/.config/d2preview/config.yaml`
- **Windows**: `%APPDATA%\d2preview\config.yaml`

You can also specify a custom config file with `--config <path>`.

## Full Example

```yaml
# Regex pattern to filter files in folder view
filter: '\.d2$'

# Columns to display in folder view
columns:
  - name
  - modified
  - size

# Sorting configuration
sort:
  column: name      # name, size, or modified
  direction: asc    # asc or desc

# Preview display options
preview:
  scale: 2.0        # For HiDPI displays

# Editor configuration (optional, falls back to $EDITOR)
editor:
  command: emacsclient
  args:
    - -c
    - -nw
  wait: false    # Don't wait for editors that open in a separate window

# Profiles for different rendering presets
profiles:
  default: formal   # Default profile to use

  formal:
    d2:
      command: d2
      sketch: false
      pad: 4
      extra_args: []
    export:
      savesvg: false
      copyvectorfirst: true
      vectorformat: pdf

  sketch:
    d2:
      sketch: true
      pad: 8
    export:
      savesvg: true
```

## Options Reference

### `filter`

Regex pattern to filter which files are shown in folder view.

- **Type**: string (regex)
- **Default**: `\.d2$`

```yaml
filter: '\.d2$'           # Only .d2 files (default)
filter: '\.(d2|txt)$'     # .d2 and .txt files
filter: '.*'              # All files
```

### `columns`

Which columns to display in folder view, and in what order.

- **Type**: list of `name`, `size`, `modified`
- **Default**: `[name, modified, size]`

```yaml
columns:
  - name
  - modified
  - size
```

### `sort`

How to sort files in folder view.

- **Type**: object with `column` and `direction`
- **Default**: `column: name`, `direction: asc`

```yaml
sort:
  column: name        # name, size, or modified
  direction: asc      # asc or desc
```

### `preview.scale`

Scale factor for rendered images. Use `2.0` for HiDPI/Retina displays to get crisp, readable text.

- **Type**: float (optional)
- **Default**: `1.0`

The rendered image size is calculated as: `SVG native size × scale`, constrained to fit within the available terminal space.

```yaml
preview:
  scale: 2.0    # For HiDPI displays
  scale: 1.0    # For standard displays
```

### `editor`

External editor configuration for opening files with `o`. If not specified, falls back to `$EDITOR`, then `$VISUAL`, then `vi`.

This structured format allows complex editor commands with arguments that may contain spaces or require specific quoting.

- **Type**: object (optional)
- **Default**: none (uses `$EDITOR`)

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `editor.command` | string | (required) | Path to the editor executable |
| `editor.args` | list | `[]` | Arguments to pass before the file path |
| `editor.wait` | boolean | `true` | Wait for editor to exit. Set to `false` for editors that open in a separate window. |

```yaml
# Example: emacsclient opening in separate frame (don't wait)
editor:
  command: emacsclient
  args:
    - -c
    - -nw
  wait: false

# Example: VS Code (wait for close)
editor:
  command: code
  args:
    - --wait

# Example: terminal editor (default wait: true)
editor:
  command: nano
```

#### Advanced: Emacs with targeted frame

For Emacs users who want files to open in a specific frame (e.g., in a split terminal pane), you can use custom Elisp to target a named frame.

Add this to your `.emacs` or `init.el`:

```elisp
(defun my/open-in-d2-editor (&rest files)
  "Open the given files in a frame called 'd2-editor'"
  (let* ((target
          (car (seq-filter
                (lambda (f)
                  (string= (frame-parameter f 'name) "d2-editor"))
                (frame-list)))))
    (unless target
      (error "No frame named 'd2-editor'"))
    (with-selected-frame target
      (select-frame-set-input-focus target)
      (dolist (f files)
        (find-file f)))))

(defun my/set-frame-d2-editor ()
  "Configure the name of the current frame to be 'd2-editor'"
  (interactive)
  (set-frame-parameter nil 'name "d2-editor"))

(global-set-key (kbd "C-c 2") #'my/set-frame-d2-editor)
```

Then configure d2preview:

```yaml
editor:
  command: emacsclient
  args:
    - --eval
    - "(let ((files server-eval-args-left)) (setq server-eval-args-left nil) (apply #'my/open-in-d2-editor files))"
  wait: false
```

With this setup:
1. Open Emacs anywhere (e.g., in a split terminal pane alongside d2preview)
2. Press `C-c 2` to designate that frame as the d2-editor target
3. Now pressing `o` in d2preview opens files in that specific Emacs frame

## Profiles

Profiles allow you to save different rendering presets that can be switched at runtime. Each profile can contain `d2` and `export` settings.

### `profiles.default`

Name of the default profile to use on startup.

- **Type**: string (optional)
- **Default**: first profile defined, or none

### Profile D2 Settings

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `d2.command` | string | `d2` | Path to the d2 executable |
| `d2.sketch` | boolean | `false` | Enable sketch mode rendering |
| `d2.pad` | integer | `4` | Padding around the diagram |
| `d2.extra_args` | list | `[]` | Additional arguments to pass to d2 |

### Profile Export Settings

| Option | Type | Default | Description |
|--------|------|---------|-------------|
| `export.savesvg` | boolean | `false` | Auto-save SVG next to source file after render |
| `export.copyvectorfirst` | boolean | `true` | Default clipboard format is vector (false = PNG first) |
| `export.vectorformat` | string | `pdf` | Vector format for clipboard: `pdf` or `svg` |

**Clipboard behavior**:
- `c` copies using the default format (vector if `copyvectorfirst: true`, PNG otherwise)
- `C` copies using the alternate format
- In ASCII mode, both `c` and `C` copy text to the clipboard

**Vector format notes**:
- **macOS**: Both PDF and SVG are provided to the clipboard (multi-format), so applications can choose what they prefer. The `vectorformat` setting is not used on macOS.
- **Linux/Windows**: Only one format can be offered at a time, so `vectorformat` controls which format is used.

**Linux clipboard limitation**: Linux clipboard tools (`wl-copy`, `xclip`) can only offer a single MIME type. Unlike macOS, where multiple formats can be offered simultaneously, Linux applications receive only the configured format. PDF (`vectorformat: pdf`) is recommended as it works better with applications like LibreOffice and Inkscape. SVG may paste as text in some applications.

## CLI Arguments

Most configuration options can be overridden via command-line arguments:

```
d2preview [OPTIONS] [PATH]

Arguments:
  [PATH]  Path to a folder or file (default: current directory)

Options:
  -f, --filter <REGEX>             Regex pattern to filter files
  -s, --preview.scale <FLOAT>      Scale factor for preview images
  --columns <COLS>                 Columns to display (comma-separated: name,modified,size)
  --sort <COL DIR>                 Sort column and direction (e.g., "name asc")
  -p, --profile <NAME>             Profile to use
  --d2.command <PATH>              Path to d2 command
  --d2.sketch <BOOL>               Enable/disable sketch mode
  --d2.pad <INT>                   Padding around diagram
  --d2.extra_args <ARGS>           Extra arguments for d2 command
  --export.savesvg <BOOL>          Auto-save SVG next to source file
  --export.copyvectorfirst <BOOL>  Default clipboard format is vector
  --export.vectorformat <FORMAT>   Vector format: svg or pdf
  -c, --config <PATH>              Path to configuration file
  -h, --help                       Print help
  -V, --version                    Print version
```

## Keyboard Shortcuts

### Folder View

| Key | Action |
|-----|--------|
| `↑` / `k` | Move selection up |
| `↓` / `j` | Move selection down |
| `g` | Go to first item |
| `G` | Go to last item |
| `PgUp` / `PgDn` | Page up/down |
| `Enter` / `Space` | Select file (enter file view) |
| `n` | Sort by name |
| `m` | Sort by modified date |
| `s` | Sort by size |
| `o` | Open file in editor ($EDITOR) |
| `r` | Refresh file list |
| `q` / `Esc` | Quit |

### File View

| Key | Action |
|-----|--------|
| `←` / `→` / `h` / `l` | Navigate to previous/next file |
| `↑` / `k` / `↓` / `j` | Navigate to previous/next file |
| `Space` | Open profile selection |
| `s` | Toggle sketch mode |
| `p` | Increase padding |
| `P` | Decrease padding |
| `$` | Toggle scale (profile value ↔ 1.0) |
| `S` | Save SVG to file |
| `c` | Copy default format (vector if `copyvectorfirst`, else PNG) |
| `C` | Copy alternate format (PNG if `copyvectorfirst`, else vector) |
| `o` | Open file in editor ($EDITOR) |
| `r` | Reset settings to defaults |
| `q` / `Esc` | Return to folder view |

## Terminal Compatibility

See [README.md](README.md#terminal-compatibility) for supported terminals and graphics protocols.
