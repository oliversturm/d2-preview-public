use crate::cli::StartMode;
use crate::config::{Column, Config, D2Config, ExportConfig};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Folder,
    File,
}

#[derive(Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: std::time::SystemTime,
}

#[derive(Debug)]
pub struct App {
    /// Current view mode
    pub mode: ViewMode,

    /// Path to the folder being browsed
    pub folder_path: PathBuf,

    /// List of files matching the filter
    pub files: Vec<FileEntry>,

    /// Currently selected index in folder view
    pub selected_index: usize,

    /// Currently active file (in file view)
    pub active_file: Option<PathBuf>,

    /// Application configuration (base config with profiles)
    pub config: Config,

    /// Name of the currently active profile (None = using defaults or reset)
    pub active_profile_name: Option<String>,

    /// Current D2 rendering settings (can be modified at runtime)
    pub d2_config: D2Config,

    /// Current export settings (can be modified at runtime)
    pub export_config: ExportConfig,

    /// Whether current settings have been modified from profile values
    pub profile_modified: bool,

    /// Whether the application should quit
    pub should_quit: bool,

    /// Profile selection modal state
    pub profile_modal: Option<ProfileModal>,

    /// Status message for save/export operations (shown briefly)
    pub save_status: Option<String>,

    /// Timestamp when save_status was set (for auto-clearing)
    pub save_status_time: Option<Instant>,
}

/// State for profile selection modal
#[derive(Debug)]
pub struct ProfileModal {
    /// Available profile names
    pub profiles: Vec<String>,
    /// Currently highlighted index
    pub selected_index: usize,
}

impl App {
    pub fn new(
        folder_path: PathBuf,
        start_mode: StartMode,
        initial_file: Option<PathBuf>,
        config: Config,
        profile_override: Option<&str>,
    ) -> Self {
        let mode = match start_mode {
            StartMode::Folder => ViewMode::Folder,
            StartMode::File => ViewMode::File,
        };

        // Load initial profile (CLI override > config default > first profile)
        let active_profile_name = profile_override
            .map(|s| s.to_string())
            .or_else(|| config.profiles.default.clone())
            .or_else(|| config.profiles.profiles.keys().next().cloned());
        let profile = config.get_profile(active_profile_name.as_deref());

        let mut app = Self {
            mode,
            folder_path,
            files: Vec::new(),
            selected_index: 0,
            active_file: initial_file,
            config,
            active_profile_name,
            d2_config: profile.d2,
            export_config: profile.export,
            profile_modified: false,
            should_quit: false,
            profile_modal: None,
            save_status: None,
            save_status_time: None,
        };

        // Load initial file list
        app.refresh_files();

        // If starting in file mode, find the index of the active file
        if let Some(ref active) = app.active_file {
            if let Some(idx) = app.files.iter().position(|f| &f.path == active) {
                app.selected_index = idx;
            }
        }

        app
    }

    /// Refresh the list of files from the folder
    pub fn refresh_files(&mut self) {
        use regex::Regex;

        self.files.clear();

        let filter = match Regex::new(&self.config.filter) {
            Ok(r) => r,
            Err(_) => return, // Invalid regex, show no files
        };

        let entries = match std::fs::read_dir(&self.folder_path) {
            Ok(e) => e,
            Err(_) => return,
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }

            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();

            if !filter.is_match(&name) {
                continue;
            }

            let metadata = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };

            self.files.push(FileEntry {
                path,
                name,
                size: metadata.len(),
                modified: metadata.modified().unwrap_or(std::time::UNIX_EPOCH),
            });
        }

        // Sort files
        self.sort_files();

        // Ensure selected index is valid
        if !self.files.is_empty() && self.selected_index >= self.files.len() {
            self.selected_index = self.files.len() - 1;
        }
    }

    /// Sort files according to configuration
    fn sort_files(&mut self) {
        use crate::config::{Column, SortDirection};

        let direction = self.config.sort.direction;

        self.files.sort_by(|a, b| {
            let ord = match self.config.sort.column {
                Column::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                Column::Size => a.size.cmp(&b.size),
                Column::Modified => a.modified.cmp(&b.modified),
            };

            match direction {
                SortDirection::Asc => ord,
                SortDirection::Desc => ord.reverse(),
            }
        });
    }

    /// Move selection up
    pub fn select_previous(&mut self) {
        if self.selected_index > 0 {
            self.selected_index -= 1;
        }
    }

    /// Move selection down
    pub fn select_next(&mut self) {
        if !self.files.is_empty() && self.selected_index < self.files.len() - 1 {
            self.selected_index += 1;
        }
    }

    /// Move to first item
    pub fn select_first(&mut self) {
        self.selected_index = 0;
    }

    /// Move to last item
    pub fn select_last(&mut self) {
        if !self.files.is_empty() {
            self.selected_index = self.files.len() - 1;
        }
    }

    /// Page up
    pub fn page_up(&mut self, page_size: usize) {
        self.selected_index = self.selected_index.saturating_sub(page_size);
    }

    /// Page down
    pub fn page_down(&mut self, page_size: usize) {
        if !self.files.is_empty() {
            self.selected_index = (self.selected_index + page_size).min(self.files.len() - 1);
        }
    }

    /// Select the current file and switch to file view
    pub fn select_file(&mut self) {
        if let Some(entry) = self.files.get(self.selected_index) {
            self.active_file = Some(entry.path.clone());
            self.mode = ViewMode::File;
        }
    }

    /// Go back to folder view
    pub fn back_to_folder(&mut self) {
        self.mode = ViewMode::Folder;
    }

    /// Get the currently selected file entry
    #[allow(dead_code)]
    pub fn selected_file(&self) -> Option<&FileEntry> {
        self.files.get(self.selected_index)
    }

    /// Load a profile by name
    pub fn load_profile(&mut self, name: &str) {
        if let Some(profile) = self.config.profiles.profiles.get(name) {
            self.active_profile_name = Some(name.to_string());
            self.d2_config = profile.d2.clone();
            self.export_config = profile.export.clone();
            self.profile_modified = false;
        }
    }

    /// Reset settings to defaults (no profile)
    pub fn reset_settings(&mut self) {
        self.active_profile_name = None;
        self.d2_config = D2Config::default();
        self.export_config = ExportConfig::default();
        self.profile_modified = false;
    }

    /// Toggle sketch mode
    pub fn toggle_sketch(&mut self) {
        self.d2_config.sketch = !self.d2_config.sketch;
        self.profile_modified = true;
    }

    /// Increase pad
    pub fn increase_pad(&mut self) {
        self.d2_config.pad = self.d2_config.pad.saturating_add(1);
        self.profile_modified = true;
    }

    /// Decrease pad
    pub fn decrease_pad(&mut self) {
        self.d2_config.pad = self.d2_config.pad.saturating_sub(1);
        self.profile_modified = true;
    }

    /// Toggle scale between current value and 1.0
    pub fn toggle_scale(&mut self) {
        let current = self.config.preview.scale.unwrap_or(1.0);
        if (current - 1.0).abs() < 0.001 {
            // Currently at 1.0, restore to profile value or default 2.0
            if let Some(name) = &self.active_profile_name {
                if let Some(_profile) = self.config.profiles.profiles.get(name) {
                    // Profile doesn't store scale, so use 2.0 as HiDPI default
                    self.config.preview.scale = Some(2.0);
                }
            } else {
                self.config.preview.scale = Some(2.0);
            }
        } else {
            // Currently scaled, switch to 1.0
            self.config.preview.scale = Some(1.0);
        }
        self.profile_modified = true;
    }

    /// Get profile display name (with modification indicator)
    pub fn profile_display_name(&self) -> String {
        match &self.active_profile_name {
            Some(name) if self.profile_modified => format!("{} (modified)", name),
            Some(name) => name.clone(),
            None => "<none>".to_string(),
        }
    }

    /// Set sort column, toggling direction if already sorting by this column
    pub fn set_sort_column(&mut self, column: Column) {
        use crate::config::SortDirection;

        if self.config.sort.column == column {
            // Toggle direction
            self.config.sort.direction = match self.config.sort.direction {
                SortDirection::Asc => SortDirection::Desc,
                SortDirection::Desc => SortDirection::Asc,
            };
        } else {
            // New column, default to ascending
            self.config.sort.column = column;
            self.config.sort.direction = SortDirection::Asc;
        }

        // Re-sort the files
        self.sort_files();
    }

    /// Open the profile selection modal
    pub fn open_profile_modal(&mut self) {
        let profiles: Vec<String> = self
            .config
            .profile_names()
            .iter()
            .map(|s| s.to_string())
            .collect();
        if profiles.is_empty() {
            return; // No profiles to select from
        }

        // Find current profile's index, or default to 0
        let selected_index = self
            .active_profile_name
            .as_ref()
            .and_then(|name| profiles.iter().position(|p| p == name))
            .unwrap_or(0);

        self.profile_modal = Some(ProfileModal {
            profiles,
            selected_index,
        });
    }

    /// Close the profile selection modal without selecting
    pub fn close_profile_modal(&mut self) {
        self.profile_modal = None;
    }

    /// Move selection up in profile modal
    pub fn profile_modal_up(&mut self) {
        if let Some(ref mut modal) = self.profile_modal {
            if modal.selected_index > 0 {
                modal.selected_index -= 1;
            }
        }
    }

    /// Move selection down in profile modal
    pub fn profile_modal_down(&mut self) {
        if let Some(ref mut modal) = self.profile_modal {
            if modal.selected_index < modal.profiles.len().saturating_sub(1) {
                modal.selected_index += 1;
            }
        }
    }

    /// Select the current profile in modal and close it
    /// Returns true if a profile was selected (settings changed)
    pub fn profile_modal_select(&mut self) -> bool {
        if let Some(modal) = self.profile_modal.take() {
            if let Some(name) = modal.profiles.get(modal.selected_index) {
                self.load_profile(name);
                return true;
            }
        }
        false
    }

    /// Check if profile modal is open
    pub fn is_profile_modal_open(&self) -> bool {
        self.profile_modal.is_some()
    }

    /// Get the target SVG path for the active file (source.d2 -> source.svg)
    pub fn target_svg_path(&self) -> Option<PathBuf> {
        self.active_file
            .as_ref()
            .map(|path| path.with_extension("svg"))
    }

    /// Set save status message
    pub fn set_save_status(&mut self, message: String) {
        self.save_status = Some(message);
        self.save_status_time = Some(Instant::now());
    }

    /// Clear save status message
    pub fn clear_save_status(&mut self) {
        self.save_status = None;
        self.save_status_time = None;
    }

    /// Check if save status should be cleared (after timeout)
    pub fn check_save_status_timeout(&mut self, timeout_secs: u64) {
        if let Some(time) = self.save_status_time {
            if time.elapsed().as_secs() >= timeout_secs {
                self.clear_save_status();
            }
        }
    }
}
