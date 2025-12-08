use anyhow::{Context, Result};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Protocol {
    Kitty,
    Iterm2,
    Sixel,
    /// ASCII art with Unicode box-drawing characters
    Ascii,
    /// ASCII art with basic ASCII characters only
    AsciiBasic,
    None,
}

impl std::fmt::Display for Protocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Protocol::Kitty => write!(f, "Kitty"),
            Protocol::Iterm2 => write!(f, "iTerm2"),
            Protocol::Sixel => write!(f, "Sixel"),
            Protocol::Ascii => write!(f, "ASCII"),
            Protocol::AsciiBasic => write!(f, "ASCII (basic)"),
            Protocol::None => write!(f, "None"),
        }
    }
}

/// Result of protocol detection with explanation
pub struct DetectionResult {
    pub protocol: Protocol,
    pub reason: String,
}

impl Protocol {
    /// Detect protocol and return reason for the choice
    /// Can be overridden with D2PREVIEW_PROTOCOL environment variable
    pub fn detect_with_reason() -> DetectionResult {
        // Check for manual override first
        if let Ok(override_proto) = std::env::var("D2PREVIEW_PROTOCOL") {
            let protocol = match override_proto.to_lowercase().as_str() {
                "kitty" => Some(Protocol::Kitty),
                "iterm2" | "iterm" => Some(Protocol::Iterm2),
                "sixel" => Some(Protocol::Sixel),
                "ascii" => Some(Protocol::Ascii),
                "ascii-basic" | "asciibasic" | "ascii_basic" => Some(Protocol::AsciiBasic),
                "none" | "off" | "disabled" => Some(Protocol::None),
                _ => None,
            };
            if let Some(p) = protocol {
                return DetectionResult {
                    protocol: p,
                    reason: format!("D2PREVIEW_PROTOCOL={}", override_proto),
                };
            }
            eprintln!(
                "WARNING: Unknown D2PREVIEW_PROTOCOL '{}', using auto-detection",
                override_proto
            );
        }

        // Check TERM and TERM_PROGRAM environment variables
        let term = std::env::var("TERM").unwrap_or_default();
        let term_program = std::env::var("TERM_PROGRAM").unwrap_or_default();
        let kitty_window_id = std::env::var("KITTY_WINDOW_ID");
        let wezterm_pane = std::env::var("WEZTERM_PANE");

        // VS Code detection - MUST come before other terminals since VS Code may
        // inherit env vars from the parent terminal (e.g., WEZTERM_PANE)
        if std::env::var("VSCODE_INJECTION").is_ok()
            || std::env::var("VSCODE_GIT_IPC_HANDLE").is_ok()
            || term_program == "vscode"
        {
            // xterm.js (used by VS Code) claims Sixel support, but it may not work
            // in practice. Users can override with D2PREVIEW_PROTOCOL if needed.
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: "VS Code terminal detected (xterm.js may support Sixel)".to_string(),
            };
        }

        // Kitty detection
        if kitty_window_id.is_ok() {
            return DetectionResult {
                protocol: Protocol::Kitty,
                reason: "KITTY_WINDOW_ID is set".to_string(),
            };
        }
        if term.contains("kitty") {
            return DetectionResult {
                protocol: Protocol::Kitty,
                reason: format!("TERM contains 'kitty' (TERM={})", term),
            };
        }

        // WezTerm supports both Kitty and iTerm2 protocols
        if wezterm_pane.is_ok() {
            return DetectionResult {
                protocol: Protocol::Kitty,
                reason: "WEZTERM_PANE is set".to_string(),
            };
        }
        if term_program == "WezTerm" {
            return DetectionResult {
                protocol: Protocol::Kitty,
                reason: "TERM_PROGRAM=WezTerm".to_string(),
            };
        }

        // iTerm2 detection
        if term_program == "iTerm.app" {
            return DetectionResult {
                protocol: Protocol::Iterm2,
                reason: "TERM_PROGRAM=iTerm.app".to_string(),
            };
        }

        // Alacritty detection - check env vars since TERM is often xterm-256color
        // Falls back to ASCII since Alacritty doesn't support graphics protocols
        if std::env::var("ALACRITTY_SOCKET").is_ok()
            || std::env::var("ALACRITTY_LOG").is_ok()
            || term.contains("alacritty")
        {
            return DetectionResult {
                protocol: Protocol::Ascii,
                reason: "Alacritty detected, using ASCII fallback".to_string(),
            };
        }

        // Sixel detection - check for known Sixel-capable terminals
        if std::env::var("MLTERM").is_ok() {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: "MLTERM is set".to_string(),
            };
        }
        if term_program == "foot" || term == "foot" {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: if term_program == "foot" {
                    "TERM_PROGRAM=foot".to_string()
                } else {
                    "TERM=foot".to_string()
                },
            };
        }
        if std::env::var("KONSOLE_VERSION").is_ok() {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: "KONSOLE_VERSION is set".to_string(),
            };
        }
        if std::env::var("CONTOUR_VERSION").is_ok() || term.contains("contour") {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: if std::env::var("CONTOUR_VERSION").is_ok() {
                    "CONTOUR_VERSION is set".to_string()
                } else {
                    format!("TERM contains 'contour' (TERM={})", term)
                },
            };
        }
        if term.contains("yaft") {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: format!("TERM contains 'yaft' (TERM={})", term),
            };
        }
        if std::env::var("CTX_VERSION").is_ok() {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: "CTX_VERSION is set".to_string(),
            };
        }
        if std::env::var("WT_SESSION").is_ok() {
            return DetectionResult {
                protocol: Protocol::Sixel,
                reason: "WT_SESSION is set (Windows Terminal)".to_string(),
            };
        }

        // xterm - Sixel support requires xterm to be compiled with --enable-sixel-graphics
        // which is often not the case. Fall back to ASCII since it's unreliable.
        if std::env::var("XTERM_VERSION").is_ok() {
            return DetectionResult {
                protocol: Protocol::Ascii,
                reason: "xterm detected, using ASCII (Sixel support unreliable)".to_string(),
            };
        }

        // Unknown terminal - fall back to ASCII mode
        // Users can override with D2PREVIEW_PROTOCOL if their terminal supports graphics
        DetectionResult {
            protocol: Protocol::Ascii,
            reason: format!(
                "Unknown terminal, using ASCII fallback (TERM={}, TERM_PROGRAM={})",
                term, term_program
            ),
        }
    }
}

pub struct TerminalImage {
    protocol: Protocol,
    detection_reason: String,
    /// Pixels per terminal cell (width, height)
    cell_pixels: (u32, u32),
}

impl TerminalImage {
    pub fn new() -> Self {
        let cell_pixels = detect_cell_pixels().unwrap_or((10, 20));
        let detection = Protocol::detect_with_reason();

        Self {
            protocol: detection.protocol,
            detection_reason: detection.reason,
            cell_pixels,
        }
    }

    /// Check if display is supported (images or ASCII)
    pub fn is_supported(&self) -> bool {
        self.protocol != Protocol::None
    }

    /// Get the ASCII mode string for d2 command ("extended" or "standard")
    /// Returns None for non-ASCII protocols
    pub fn ascii_mode_arg(&self) -> Option<&'static str> {
        match self.protocol {
            Protocol::Ascii => Some("extended"),
            Protocol::AsciiBasic => Some("standard"),
            _ => None,
        }
    }

    /// Get a summary string for display at startup
    pub fn protocol_info(&self) -> String {
        format!(
            "Image protocol: {} ({})",
            self.protocol, self.detection_reason
        )
    }

    /// Clear any displayed images from the terminal
    pub fn clear(&self) -> String {
        match self.protocol {
            Protocol::Kitty => {
                // Kitty: delete image by ID (we use ID=1)
                // q=2 suppresses responses
                "\x1b_Ga=d,d=I,i=1,q=2\x1b\\".to_string()
            }
            Protocol::Iterm2 => {
                // iTerm2 doesn't have a clear command, images are just overwritten
                String::new()
            }
            // Sixel, ASCII modes, and None don't have special clear commands
            Protocol::Sixel | Protocol::Ascii | Protocol::AsciiBasic | Protocol::None => {
                String::new()
            }
        }
    }

    /// Check if this protocol needs a full screen clear to remove old content
    pub fn needs_screen_clear(&self) -> bool {
        // iTerm2 and Sixel images are inline in the terminal buffer and can only be
        // cleared by overwriting them with other content or clearing the screen.
        // ASCII modes also need clearing since smaller diagrams won't overwrite all
        // of the previous content.
        matches!(
            self.protocol,
            Protocol::Iterm2 | Protocol::Sixel | Protocol::Ascii | Protocol::AsciiBasic
        )
    }

    /// Display an SVG file in the terminal, rendered to PNG at the specified dimensions
    /// svg_path: path to the SVG file from d2
    /// max_cols/max_rows: maximum terminal cells available for display
    /// scale: scale factor for HiDPI displays (passed explicitly so it can be changed at runtime)
    /// output_dir: directory for temp PNG file
    pub fn display_svg(
        &self,
        svg_path: &Path,
        max_cols: u16,
        max_rows: u16,
        scale: f32,
        output_dir: &Path,
    ) -> Result<String> {
        // Calculate maximum pixel dimensions from terminal cells
        let max_width = max_cols as u32 * self.cell_pixels.0;
        let max_height = max_rows as u32 * self.cell_pixels.1;

        // Render SVG to PNG with scale factor for HiDPI, constrained to max dimensions
        let png_path = render_svg_to_png(svg_path, max_width, max_height, scale, output_dir)?;

        match self.protocol {
            Protocol::Kitty => self.display_kitty_file(&png_path),
            Protocol::Iterm2 => self.display_iterm2_file(&png_path),
            Protocol::Sixel => self.display_sixel_file(&png_path),
            // ASCII modes don't use this function - they render directly to text
            Protocol::Ascii | Protocol::AsciiBasic => {
                Ok("ASCII mode uses render_ascii instead".to_string())
            }
            Protocol::None => Ok("Image display not supported in this terminal".to_string()),
        }
    }

    fn display_kitty_file(&self, path: &Path) -> Result<String> {
        use base64::Engine;

        // Kitty graphics protocol with temp file transmission
        // t=t means read from temp file (file is deleted after reading)
        // f=100 means PNG format
        // i=1 is image ID for atomic replacement
        // q=2 suppresses responses

        let path_str = path
            .to_str()
            .with_context(|| format!("Invalid path: {:?}", path))?;

        // The payload (file path) must be base64 encoded
        let encoded_path = base64::engine::general_purpose::STANDARD.encode(path_str);

        // Don't use c/r for sizing - we've already rendered at the right size
        let output = format!("\x1b_Ga=T,t=t,f=100,q=2,i=1;{}\x1b\\", encoded_path);

        Ok(output)
    }

    fn display_iterm2_file(&self, path: &Path) -> Result<String> {
        use base64::Engine;

        // iTerm2 requires base64 data
        let data =
            std::fs::read(path).with_context(|| format!("Failed to read image: {:?}", path))?;
        let encoded = base64::engine::general_purpose::STANDARD.encode(&data);

        let output = format!("\x1b]1337;File=inline=1:{}\x07", encoded);

        Ok(output)
    }

    fn display_sixel_file(&self, path: &Path) -> Result<String> {
        use icy_sixel::{
            DiffusionMethod, MethodForLargest, MethodForRep, PixelFormat, Quality, sixel_string,
        };

        // Load PNG and decode to RGB pixels
        let img = image::open(path)
            .with_context(|| format!("Failed to open image: {:?}", path))?
            .into_rgb8();

        let width = img.width() as i32;
        let height = img.height() as i32;
        let pixels = img.into_raw();

        // Encode to Sixel
        let sixel = sixel_string(
            &pixels,
            width,
            height,
            PixelFormat::RGB888,
            DiffusionMethod::Stucki, // Good quality dithering
            MethodForLargest::Auto,
            MethodForRep::Auto,
            Quality::HIGH,
        )
        .map_err(|e| anyhow::anyhow!("Sixel encoding failed: {:?}", e))?;

        Ok(sixel)
    }
}

/// Extract embedded WOFF fonts from SVG and return modified SVG with corrected font properties
///
/// D2 embeds fonts as WOFF in @font-face rules like:
/// ```css
/// @font-face {
///     font-family: d2-xxxxx-font-bold;
///     src: url("data:application/font-woff;base64,...");
/// }
/// .text-bold { font-family: "d2-xxxxx-font-bold"; }
/// ```
///
/// D2 uses generated font-family names like "d2-xxxxx-font-bold" in CSS, but fontdb
/// indexes fonts by their internal metadata names. When multiple fonts share the same
/// family name (e.g., bold and italic variants of "Source Sans 3"), we need to add
/// font-weight and font-style properties so resvg can select the correct variant.
///
/// This function:
/// 1. Extracts the @font-face CSS name and WOFF data
/// 2. Decompresses WOFF to TTF and loads into fontdb
/// 3. Gets the actual font family name, weight, and style from fontdb
/// 4. Replaces CSS font-family references with family name + weight/style properties
///
/// NOTE: This approach relies on matching d2's current CSS output patterns. If d2 changes
/// its format significantly (e.g., CSS shorthand, WOFF2, presentation attributes), this
/// may need updating. An alternative would be to modify the TTF name table to use d2's
/// CSS names directly, but that requires complex binary manipulation.
fn load_embedded_fonts_and_fix_svg(svg_text: &str, fontdb: &mut fontdb::Database) -> String {
    use base64::Engine;
    use regex::Regex;

    let mut result = svg_text.to_string();

    // Collect font replacements: (css_name, family_name, weight, style)
    let mut replacements: Vec<(String, String, u16, fontdb::Style)> = Vec::new();

    // Match @font-face rules - capture both the font-family name and the base64 data
    // Pattern: @font-face { font-family: NAME; src: url("data:...base64,DATA"); }
    let font_face_re = Regex::new(
        r#"@font-face\s*\{[^}]*font-family:\s*([^;]+);[^}]*src:\s*url\("data:application/font-woff;base64,([^"]+)"\)"#,
    )
    .ok();

    if let Some(re) = font_face_re {
        for cap in re.captures_iter(svg_text) {
            let css_font_name = match cap.get(1) {
                Some(m) => m.as_str().trim().to_string(),
                None => continue,
            };
            let base64_data = match cap.get(2) {
                Some(m) => m.as_str(),
                None => continue,
            };

            // Decode base64
            let woff_data = match base64::engine::general_purpose::STANDARD.decode(base64_data) {
                Ok(data) => data,
                Err(_) => continue,
            };

            // Convert WOFF to TTF/OTF
            let ttf_data = match wuff::decompress_woff1(&woff_data) {
                Ok(data) => data,
                Err(_) => continue,
            };

            // Track faces before loading
            let faces_before: std::collections::HashSet<_> = fontdb.faces().map(|f| f.id).collect();

            // Load the font into fontdb
            fontdb.load_font_data(ttf_data);

            // Find the newly added face and get its properties
            for face in fontdb.faces() {
                if !faces_before.contains(&face.id) {
                    if let Some((family_name, _)) = face.families.first() {
                        replacements.push((
                            css_font_name.clone(),
                            family_name.clone(),
                            face.weight.0,
                            face.style,
                        ));
                    }
                    break;
                }
            }
        }
    }

    // Apply replacements with font-weight and font-style
    for (css_name, family_name, weight, style) in replacements {
        // Build the replacement CSS property value
        // Original: font-family: "d2-xxx-font-bold";
        // New: font-family: "Source Sans 3"; font-weight: 700; font-style: normal;
        let weight_str = weight.to_string();
        let style_str = match style {
            fontdb::Style::Normal => "normal",
            fontdb::Style::Italic => "italic",
            fontdb::Style::Oblique => "oblique",
        };

        // Replace quoted version: font-family: "d2-xxx-font-bold"
        // With: font-family: "Family Name"; font-weight: X; font-style: Y
        let quoted_pattern = format!("font-family: \"{}\"", css_name);
        let quoted_replacement = format!(
            "font-family: \"{}\"; font-weight: {}; font-style: {}",
            family_name, weight_str, style_str
        );
        result = result.replace(&quoted_pattern, &quoted_replacement);

        // Also replace unquoted version in @font-face: font-family: d2-xxx-font-bold;
        // With: font-family: Family Name; font-weight: X; font-style: Y;
        let unquoted_pattern = format!("font-family: {};", css_name);
        let unquoted_replacement = format!(
            "font-family: {}; font-weight: {}; font-style: {};",
            family_name, weight_str, style_str
        );
        result = result.replace(&unquoted_pattern, &unquoted_replacement);
    }

    result
}

/// Render SVG to PNG at appropriate size for display
/// - Base size: native SVG dimensions from d2
/// - Target size: base × scale_factor (for HiDPI displays)
/// - Final size: target constrained to max dimensions if needed
fn render_svg_to_png(
    svg_path: &Path,
    max_width: u32,
    max_height: u32,
    scale_factor: f32,
    output_dir: &Path,
) -> Result<std::path::PathBuf> {
    use std::time::{SystemTime, UNIX_EPOCH};

    // Load SVG
    let svg_data =
        std::fs::read(svg_path).with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;
    let svg_text = std::str::from_utf8(&svg_data).with_context(|| "SVG is not valid UTF-8")?;

    // Extract embedded WOFF fonts and fix font-family names in SVG
    let mut fontdb = fontdb::Database::new();
    let fixed_svg = load_embedded_fonts_and_fix_svg(svg_text, &mut fontdb);

    let opt = usvg::Options {
        fontdb: std::sync::Arc::new(fontdb),
        ..Default::default()
    };

    let tree = usvg::Tree::from_str(&fixed_svg, &opt).with_context(|| "Failed to parse SVG")?;

    let svg_size = tree.size();
    let base_width = svg_size.width();
    let base_height = svg_size.height();

    // Target size = base × scale_factor (for HiDPI support)
    let target_width = base_width * scale_factor;
    let target_height = base_height * scale_factor;

    // Constrain to max dimensions if target exceeds available space
    let constrain_x = max_width as f32 / target_width;
    let constrain_y = max_height as f32 / target_height;
    let constrain = constrain_x.min(constrain_y).min(1.0); // Only shrink, never grow beyond target

    let final_width = (target_width * constrain).round() as u32;
    let final_height = (target_height * constrain).round() as u32;

    // The render scale relative to the original SVG
    let render_scale = scale_factor * constrain;

    // Ensure minimum dimensions
    let final_width = final_width.max(1);
    let final_height = final_height.max(1);

    // Create pixmap for rendering
    let mut pixmap = tiny_skia::Pixmap::new(final_width, final_height)
        .with_context(|| "Failed to create pixmap")?;

    // Render SVG to pixmap
    let transform = tiny_skia::Transform::from_scale(render_scale, render_scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Generate unique output filename
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let png_path = output_dir.join(format!("render_{}.png", timestamp));

    // Save as PNG
    pixmap
        .save_png(&png_path)
        .with_context(|| format!("Failed to save PNG: {:?}", png_path))?;

    Ok(png_path)
}

/// Convert SVG to PNG data in RGBA format for clipboard
/// Returns (rgba_bytes, width, height)
pub fn svg_to_png_data(svg_path: &Path) -> Result<(Vec<u8>, usize, usize)> {
    // Load SVG
    let svg_data =
        std::fs::read(svg_path).with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;
    let svg_text = std::str::from_utf8(&svg_data).with_context(|| "SVG is not valid UTF-8")?;

    // Extract embedded WOFF fonts and fix font-family names in SVG
    let mut fontdb = fontdb::Database::new();
    let fixed_svg = load_embedded_fonts_and_fix_svg(svg_text, &mut fontdb);

    let opt = usvg::Options {
        fontdb: std::sync::Arc::new(fontdb),
        ..Default::default()
    };

    let tree = usvg::Tree::from_str(&fixed_svg, &opt).with_context(|| "Failed to parse SVG")?;

    let svg_size = tree.size();
    let width = svg_size.width().round() as u32;
    let height = svg_size.height().round() as u32;

    // Ensure minimum dimensions
    let width = width.max(1);
    let height = height.max(1);

    // Create pixmap for rendering
    let mut pixmap =
        tiny_skia::Pixmap::new(width, height).with_context(|| "Failed to create pixmap")?;

    // Fill with white background (for clipboard compatibility)
    pixmap.fill(tiny_skia::Color::WHITE);

    // Render SVG to pixmap
    let transform = tiny_skia::Transform::identity();
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // Convert to RGBA bytes
    // tiny_skia uses premultiplied alpha, need to unpremultiply for clipboard
    let mut rgba_data = Vec::with_capacity((width * height * 4) as usize);
    for pixel in pixmap.pixels() {
        let a = pixel.alpha();
        if a == 0 {
            rgba_data.extend_from_slice(&[255, 255, 255, 255]); // White for transparent
        } else {
            // Unpremultiply
            let r = ((pixel.red() as u32 * 255) / a as u32) as u8;
            let g = ((pixel.green() as u32 * 255) / a as u32) as u8;
            let b = ((pixel.blue() as u32 * 255) / a as u32) as u8;
            rgba_data.extend_from_slice(&[r, g, b, 255]);
        }
    }

    Ok((rgba_data, width as usize, height as usize))
}

/// Convert SVG to PDF data for clipboard
/// Uses svg2pdf to generate a properly-sized PDF without d2's Playwright artifacts
pub fn svg_to_pdf(svg_path: &Path) -> Result<Vec<u8>> {
    // Load SVG
    let svg_data =
        std::fs::read(svg_path).with_context(|| format!("Failed to read SVG: {:?}", svg_path))?;
    let svg_text = std::str::from_utf8(&svg_data).with_context(|| "SVG is not valid UTF-8")?;

    // Extract embedded WOFF fonts and fix font-family names in SVG
    let mut fontdb = fontdb::Database::new();
    let fixed_svg = load_embedded_fonts_and_fix_svg(svg_text, &mut fontdb);

    let opt = usvg::Options {
        fontdb: std::sync::Arc::new(fontdb),
        ..Default::default()
    };

    let tree = usvg::Tree::from_str(&fixed_svg, &opt).with_context(|| "Failed to parse SVG")?;

    // Convert to PDF using svg2pdf
    let pdf_data = svg2pdf::to_pdf(
        &tree,
        svg2pdf::ConversionOptions::default(),
        svg2pdf::PageOptions::default(),
    )
    .map_err(|e| anyhow::anyhow!("Failed to convert SVG to PDF: {:?}", e))?;

    Ok(pdf_data)
}

/// Attempt to detect actual cell pixel dimensions from the terminal
/// Returns (width, height) in pixels per cell, or None if detection fails
fn detect_cell_pixels() -> Option<(u32, u32)> {
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;

        // TIOCGWINSZ returns terminal size including pixel dimensions
        #[repr(C)]
        struct Winsize {
            ws_row: libc::c_ushort,
            ws_col: libc::c_ushort,
            ws_xpixel: libc::c_ushort,
            ws_ypixel: libc::c_ushort,
        }

        let mut ws: Winsize = unsafe { std::mem::zeroed() };
        let fd = std::io::stdout().as_raw_fd();

        // TIOCGWINSZ = 0x5413 on Linux, 0x40087468 on macOS
        // Use Ioctl type which varies by platform (c_ulong on glibc, c_int on musl)
        #[cfg(target_os = "macos")]
        const TIOCGWINSZ: libc::c_ulong = 0x40087468;
        #[cfg(target_os = "linux")]
        const TIOCGWINSZ: libc::Ioctl = 0x5413;

        let result = unsafe { libc::ioctl(fd, TIOCGWINSZ, &mut ws) };

        if result == 0 && ws.ws_xpixel > 0 && ws.ws_ypixel > 0 && ws.ws_col > 0 && ws.ws_row > 0 {
            let cell_width = ws.ws_xpixel as u32 / ws.ws_col as u32;
            let cell_height = ws.ws_ypixel as u32 / ws.ws_row as u32;
            if cell_width > 0 && cell_height > 0 {
                return Some((cell_width, cell_height));
            }
        }
    }

    None
}
