use anyhow::{Context, Result};
use directories::ProjectDirs;
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::PathBuf;

/// Main configuration structure
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Regex pattern to filter files
    pub filter: String,

    /// Columns to display in folder view
    pub columns: Vec<Column>,

    /// Sort configuration
    pub sort: SortConfig,

    /// Preview display configuration
    pub preview: PreviewConfig,

    /// Editor configuration (optional, falls back to $EDITOR)
    pub editor: Option<EditorConfig>,

    /// Profiles configuration
    pub profiles: ProfilesConfig,
}

/// Editor configuration for opening files
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorConfig {
    /// Path to the editor command
    pub command: String,

    /// Arguments to pass to the editor (before the file path)
    #[serde(default)]
    pub args: Vec<String>,

    /// Whether to wait for the editor to exit (default: true)
    /// Set to false for editors that open in a separate window (e.g., emacsclient -c)
    #[serde(default = "default_wait")]
    pub wait: bool,
}

fn default_wait() -> bool {
    true
}

/// Preview display settings
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct PreviewConfig {
    /// Scale factor for rendered images (e.g., 2.0 for HiDPI displays)
    pub scale: Option<f32>,
}

/// Column types for folder view
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Column {
    Name,
    Size,
    Modified,
}

/// Sort configuration for folder view
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SortConfig {
    /// Column to sort by
    pub column: Column,

    /// Sort direction
    pub direction: SortDirection,
}

/// Sort direction
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortDirection {
    Asc,
    Desc,
}

/// Profiles configuration section
/// Supports YAML format:
/// ```yaml
/// profiles:
///   default: formal
///   formal:
///     d2: { ... }
///     export: { ... }
///   sketch:
///     d2: { ... }
/// ```
#[derive(Debug, Clone, Serialize, Default)]
pub struct ProfilesConfig {
    /// Name of the default profile to use
    pub default: Option<String>,

    /// Named profiles (preserves order from config file)
    pub profiles: IndexMap<String, Profile>,
}

impl<'de> Deserialize<'de> for ProfilesConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::Error;
        use serde_yaml::Value;

        let value: Value = Value::deserialize(deserializer)?;

        let mapping = match value {
            Value::Mapping(m) => m,
            Value::Null => return Ok(ProfilesConfig::default()),
            _ => return Err(D::Error::custom("profiles must be a mapping")),
        };

        let mut default: Option<String> = None;
        let mut profiles = IndexMap::new();

        for (key, val) in mapping {
            let key_str = key
                .as_str()
                .ok_or_else(|| D::Error::custom("profile key must be a string"))?
                .to_string();

            if key_str == "default" {
                // "default" is a string naming the default profile
                default = val.as_str().map(|s| s.to_string());
            } else {
                // Other keys are profile definitions
                let profile: Profile = serde_yaml::from_value(val).map_err(|e| {
                    D::Error::custom(format!("invalid profile '{}': {}", key_str, e))
                })?;
                profiles.insert(key_str, profile);
            }
        }

        Ok(ProfilesConfig { default, profiles })
    }
}

/// A single profile with d2 and export settings
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Profile {
    /// D2 rendering configuration
    pub d2: D2Config,

    /// Export configuration
    pub export: ExportConfig,
}

/// D2 rendering configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct D2Config {
    /// Path to d2 command
    pub command: String,

    /// Use sketch mode
    pub sketch: bool,

    /// Padding around the diagram
    pub pad: u32,

    /// Additional arguments to pass to d2
    pub extra_args: Vec<String>,
}

/// Vector format for clipboard copy
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VectorFormat {
    Svg,
    #[default]
    Pdf,
}

/// Export configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportConfig {
    /// Automatically save SVG next to source file
    pub savesvg: bool,

    /// Whether 'c' copies vector first (true) or PNG first (false)
    /// When true: c=vector, C=PNG. When false: c=PNG, C=vector.
    #[serde(alias = "copyvector")]
    pub copyvectorfirst: bool,

    /// Vector format to use for clipboard copy (svg or pdf)
    pub vectorformat: VectorFormat,
}

// Default implementations

impl Default for Config {
    fn default() -> Self {
        Self {
            filter: r"\.d2$".to_string(),
            columns: vec![Column::Name, Column::Modified, Column::Size],
            sort: SortConfig::default(),
            preview: PreviewConfig::default(),
            editor: None,
            profiles: ProfilesConfig::default(),
        }
    }
}

impl Default for SortConfig {
    fn default() -> Self {
        Self {
            column: Column::Name,
            direction: SortDirection::Asc,
        }
    }
}

impl Default for D2Config {
    fn default() -> Self {
        Self {
            command: "d2".to_string(),
            sketch: false,
            pad: 4,
            extra_args: vec![],
        }
    }
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            savesvg: false,
            copyvectorfirst: true,
            vectorformat: VectorFormat::default(),
        }
    }
}

impl Config {
    /// Load configuration from the default location
    pub fn load() -> Result<Self> {
        let path = Self::default_config_path();
        if let Some(path) = path {
            if path.exists() {
                return Self::load_from(&path);
            }
        }
        Ok(Self::default())
    }

    /// Load configuration from a specific path
    pub fn load_from(path: &PathBuf) -> Result<Self> {
        let contents = std::fs::read_to_string(path)
            .with_context(|| format!("Failed to read config file: {}", path.display()))?;
        let config: Config = serde_yaml::from_str(&contents)
            .with_context(|| format!("Failed to parse config file: {}", path.display()))?;
        Ok(config)
    }

    /// Get the default configuration file path
    pub fn default_config_path() -> Option<PathBuf> {
        ProjectDirs::from("", "", "d2preview").map(|dirs| dirs.config_dir().join("config.yaml"))
    }

    /// Get the active profile based on config and optional override
    pub fn get_profile(&self, profile_name: Option<&str>) -> Profile {
        // Priority: explicit name > profiles.default > first profile > defaults
        let name = profile_name
            .map(|s| s.to_string())
            .or_else(|| self.profiles.default.clone())
            .or_else(|| self.profiles.profiles.keys().next().cloned());

        if let Some(name) = name {
            if let Some(profile) = self.profiles.profiles.get(&name) {
                return profile.clone();
            }
        }

        Profile::default()
    }

    /// Get list of available profile names
    pub fn profile_names(&self) -> Vec<&str> {
        self.profiles.profiles.keys().map(|s| s.as_str()).collect()
    }

    /// Merge CLI arguments into configuration
    pub fn merge_cli(
        &mut self,
        filter: Option<&str>,
        scale: Option<f32>,
        columns: Option<&str>,
        sort: Option<(&str, &str)>,
    ) {
        if let Some(f) = filter {
            self.filter = f.to_string();
        }

        if let Some(s) = scale {
            self.preview.scale = Some(s);
        }

        if let Some(cols) = columns {
            let parsed: Vec<Column> = cols
                .split(',')
                .filter_map(|c| match c.trim().to_lowercase().as_str() {
                    "name" => Some(Column::Name),
                    "size" => Some(Column::Size),
                    "modified" => Some(Column::Modified),
                    _ => None,
                })
                .collect();
            if !parsed.is_empty() {
                self.columns = parsed;
            }
        }

        if let Some((col, dir)) = sort {
            let column = match col.to_lowercase().as_str() {
                "name" => Some(Column::Name),
                "size" => Some(Column::Size),
                "modified" => Some(Column::Modified),
                _ => None,
            };
            let direction = match dir.to_lowercase().as_str() {
                "asc" => Some(SortDirection::Asc),
                "desc" => Some(SortDirection::Desc),
                _ => None,
            };
            if let (Some(col), Some(dir)) = (column, direction) {
                self.sort.column = col;
                self.sort.direction = dir;
            }
        }
    }
}
