use crate::config::D2Config;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Renderer {
    config: D2Config,
    output_dir: PathBuf,
}

impl Renderer {
    pub fn new(config: D2Config) -> Result<Self> {
        // Use system temp directory for output
        let output_dir = std::env::temp_dir().join("d2preview");
        std::fs::create_dir_all(&output_dir)?;

        Ok(Self { config, output_dir })
    }

    /// Render a D2 file to SVG, returning the path to the output file
    /// SVG output is fast (skips d2's Playwright-based PNG conversion)
    pub fn render(&self, input: &Path) -> Result<PathBuf> {
        let input_stem = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("output");

        // Use unique filename with timestamp to avoid overwriting while displaying
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let output_path = self
            .output_dir
            .join(format!("{}_{}.svg", input_stem, timestamp));

        let mut cmd = Command::new(&self.config.command);

        // Set working directory to the input file's directory
        // This allows relative paths in extra_args (e.g., font files) to work
        if let Some(input_dir) = input.parent() {
            cmd.current_dir(input_dir);
        }

        // Add sketch mode if configured
        if self.config.sketch {
            cmd.arg("--sketch");
        }

        // Add padding
        cmd.arg(format!("--pad={}", self.config.pad));

        // Add extra args from config
        for arg in &self.config.extra_args {
            cmd.arg(arg);
        }

        // Input and output files (extension tells d2 the output format)
        // Use absolute paths since we changed the working directory
        let abs_input = input.canonicalize().unwrap_or_else(|_| input.to_path_buf());
        cmd.arg(&abs_input);
        cmd.arg(&output_path);

        let output = cmd
            .output()
            .with_context(|| format!("Failed to execute d2: {}", self.config.command))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("d2 rendering failed: {}", stderr);
        }

        Ok(output_path)
    }

    /// Render a D2 file to ASCII art, returning the text
    /// ascii_mode: "extended" for Unicode box-drawing, "standard" for basic ASCII
    pub fn render_ascii(&self, input: &Path, ascii_mode: &str) -> Result<String> {
        let mut cmd = Command::new(&self.config.command);

        // Set working directory to the input file's directory
        if let Some(input_dir) = input.parent() {
            cmd.current_dir(input_dir);
        }

        // Add sketch mode if configured (may not affect ASCII output much)
        if self.config.sketch {
            cmd.arg("--sketch");
        }

        // Add padding
        cmd.arg(format!("--pad={}", self.config.pad));

        // Add extra args from config
        for arg in &self.config.extra_args {
            cmd.arg(arg);
        }

        // ASCII-specific args
        cmd.arg("--stdout-format=ascii");
        cmd.arg(format!("--ascii-mode={}", ascii_mode));

        // Input file and "-" for stdout output
        let abs_input = input.canonicalize().unwrap_or_else(|_| input.to_path_buf());
        cmd.arg(&abs_input);
        cmd.arg("-");

        let output = cmd
            .output()
            .with_context(|| format!("Failed to execute d2: {}", self.config.command))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("d2 rendering failed: {}", stderr);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        // d2 outputs a success message at the end, strip it
        let ascii_art = stdout
            .lines()
            .filter(|line| !line.starts_with("success:"))
            .collect::<Vec<_>>()
            .join("\n");

        Ok(ascii_art)
    }
}

/// Clean up the temp directory used for rendered images
/// Call this when the application exits
pub fn cleanup_temp_dir() {
    let output_dir = std::env::temp_dir().join("d2preview");
    let _ = std::fs::remove_dir_all(&output_dir);
}
