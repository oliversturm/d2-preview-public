use clap::Parser;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "d2preview")]
#[command(about = "A TUI tool for previewing D2 diagrams in the terminal")]
#[command(version)]
pub struct Cli {
    /// Path to a folder or file. Defaults to current directory.
    #[arg(default_value = ".")]
    pub path: PathBuf,

    /// Regex pattern to filter files in folder view
    #[arg(short, long, default_value = r"\.d2$")]
    pub filter: String,

    /// Path to configuration file
    #[arg(short, long)]
    pub config: Option<PathBuf>,

    /// Scale factor for preview images (e.g., 2.0 for HiDPI)
    #[arg(short = 's', long = "preview.scale")]
    pub scale: Option<f32>,

    /// Columns to display in folder view (comma-separated: name,modified,size)
    #[arg(long)]
    pub columns: Option<String>,

    /// Sort column and direction (e.g., "name asc" or "modified desc")
    #[arg(long, value_parser = parse_sort)]
    pub sort: Option<(String, String)>,

    /// Profile to use
    #[arg(short, long)]
    pub profile: Option<String>,

    /// Path to d2 command
    #[arg(long = "d2.command")]
    pub d2_command: Option<String>,

    /// Enable/disable sketch mode
    #[arg(long = "d2.sketch")]
    pub d2_sketch: Option<bool>,

    /// Padding around diagram
    #[arg(long = "d2.pad")]
    pub d2_pad: Option<u32>,

    /// Extra arguments for d2 command
    #[arg(long = "d2.extra_args")]
    pub d2_extra_args: Option<String>,

    /// Auto-save SVG next to source file
    #[arg(long = "export.savesvg")]
    pub export_savesvg: Option<bool>,

    /// Whether 'c' copies vector first (true) or PNG first (false)
    #[arg(long = "export.copyvectorfirst", visible_alias = "export.copyvector")]
    pub export_copyvectorfirst: Option<bool>,

    /// Vector format for clipboard copy (svg or pdf)
    #[arg(long = "export.vectorformat", value_parser = parse_vector_format)]
    pub export_vectorformat: Option<crate::config::VectorFormat>,

    /// Print debug info about terminal detection and exit
    #[arg(long)]
    pub debug: bool,
}

/// Parse vector format argument
fn parse_vector_format(s: &str) -> Result<crate::config::VectorFormat, String> {
    match s.to_lowercase().as_str() {
        "svg" => Ok(crate::config::VectorFormat::Svg),
        "pdf" => Ok(crate::config::VectorFormat::Pdf),
        _ => Err(format!("Invalid vector format '{}'. Use: svg, pdf", s)),
    }
}

/// Parse sort argument in format "column direction"
fn parse_sort(s: &str) -> Result<(String, String), String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 2 {
        return Err("Sort must be in format 'column direction' (e.g., 'name asc')".to_string());
    }

    let column = parts[0].to_lowercase();
    let direction = parts[1].to_lowercase();

    if !["name", "size", "modified"].contains(&column.as_str()) {
        return Err(format!(
            "Invalid column '{}'. Use: name, size, modified",
            column
        ));
    }

    if !["asc", "desc"].contains(&direction.as_str()) {
        return Err(format!("Invalid direction '{}'. Use: asc, desc", direction));
    }

    Ok((column, direction))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMode {
    Folder,
    File,
}

impl Cli {
    /// Determine whether to start in folder or file view mode
    pub fn start_mode(&self) -> StartMode {
        if self.path.is_file() {
            StartMode::File
        } else {
            StartMode::Folder
        }
    }

    /// Get the folder path (either the given path or parent of given file)
    pub fn folder_path(&self) -> PathBuf {
        if self.path.is_file() {
            self.path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            self.path.clone()
        }
    }

    /// Get the initial file path if started with a file
    pub fn initial_file(&self) -> Option<PathBuf> {
        if self.path.is_file() {
            Some(self.path.clone())
        } else {
            None
        }
    }
}
