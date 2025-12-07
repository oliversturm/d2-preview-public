mod app;
mod cli;
mod clipboard;
mod config;
mod renderer;
mod terminal_image;
mod ui;
mod watcher;

use anyhow::Result;
use app::{App, ViewMode};
use clap::Parser;
use cli::Cli;
use config::Config;
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{
        self, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
    },
};
use ratatui::prelude::*;
use renderer::Renderer;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use terminal_image::TerminalImage;
use watcher::FileWatcher;

fn main() -> Result<()> {
    let cli = Cli::parse();

    // Handle --debug flag: print diagnostic info and exit
    if cli.debug {
        print_debug_info();
        return Ok(());
    }

    // Load configuration
    let mut config = match &cli.config {
        Some(path) => Config::load_from(path)?,
        None => Config::load()?,
    };

    // Merge CLI "run option" arguments into config
    let sort_args = cli.sort.as_ref().map(|(c, d)| (c.as_str(), d.as_str()));
    config.merge_cli(
        Some(&cli.filter),
        cli.scale,
        cli.columns.as_deref(),
        sort_args,
    );

    // Create terminal image handler and print protocol info
    let term_image = TerminalImage::new();
    eprintln!("{}", term_image.protocol_info());

    // Create file watcher
    let mut file_watcher = FileWatcher::new()?;

    // Create application state
    let folder_path = cli.folder_path();
    let start_mode = cli.start_mode();
    let initial_file = cli.initial_file();

    let mut app = App::new(
        folder_path,
        start_mode,
        initial_file,
        config.clone(),
        cli.profile.as_deref(),
    );

    // Apply CLI overrides to d2 and export config
    if let Some(cmd) = &cli.d2_command {
        app.d2_config.command = cmd.clone();
        app.profile_modified = true;
    }
    if let Some(sketch) = cli.d2_sketch {
        app.d2_config.sketch = sketch;
        app.profile_modified = true;
    }
    if let Some(pad) = cli.d2_pad {
        app.d2_config.pad = pad;
        app.profile_modified = true;
    }
    if let Some(extra) = &cli.d2_extra_args {
        app.d2_config.extra_args = extra.split_whitespace().map(String::from).collect();
        app.profile_modified = true;
    }
    if let Some(savesvg) = cli.export_savesvg {
        app.export_config.savesvg = savesvg;
        app.profile_modified = true;
    }
    if let Some(copyvectorfirst) = cli.export_copyvectorfirst {
        app.export_config.copyvectorfirst = copyvectorfirst;
        app.profile_modified = true;
    }
    if let Some(vectorformat) = cli.export_vectorformat {
        app.export_config.vectorformat = vectorformat;
        app.profile_modified = true;
    }

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Run the application
    let result = run_app(&mut terminal, &mut app, &term_image, &mut file_watcher);

    // Clear any images before exiting
    let clear_cmd = term_image.clear();
    if !clear_cmd.is_empty() {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(clear_cmd.as_bytes());
        let _ = stdout.flush();
    }

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    // Clean up temp files
    renderer::cleanup_temp_dir();

    result
}

/// Print debug information about terminal detection and environment
fn print_debug_info() {
    let term_image = TerminalImage::new();

    println!("=== d2preview Debug Info ===\n");

    // Protocol detection result
    println!("## Protocol Detection");
    println!("{}", term_image.protocol_info());
    println!();

    // Relevant environment variables
    println!("## Environment Variables (terminal-related)");
    let env_vars = [
        "TERM",
        "TERM_PROGRAM",
        "TERM_PROGRAM_VERSION",
        "COLORTERM",
        "KITTY_WINDOW_ID",
        "KITTY_PID",
        "WEZTERM_PANE",
        "WEZTERM_UNIX_SOCKET",
        "ITERM_SESSION_ID",
        "ITERM_PROFILE",
        "MLTERM",
        "CONTOUR_VERSION",
        "CTX_VERSION",
        "WT_SESSION",
        "WT_PROFILE_ID",
        "XTERM_VERSION",
        "ALACRITTY_SOCKET",
        "ALACRITTY_LOG",
        "VSCODE_INJECTION",
        "VSCODE_GIT_IPC_HANDLE",
        "TERMINAL_EMULATOR",
        "D2PREVIEW_PROTOCOL",
    ];

    for var in env_vars {
        match std::env::var(var) {
            Ok(val) => println!("  {} = {:?}", var, val),
            Err(_) => println!("  {} = (not set)", var),
        }
    }
    println!();

    // Terminal size info
    println!("## Terminal Size");
    if let Ok((cols, rows)) = crossterm::terminal::size() {
        println!("  Columns: {}", cols);
        println!("  Rows: {}", rows);
    } else {
        println!("  (could not detect)");
    }
    println!();

    // D2 availability
    println!("## D2 Command");
    match std::process::Command::new("d2").arg("--version").output() {
        Ok(output) => {
            let version = String::from_utf8_lossy(&output.stdout);
            println!("  d2 version: {}", version.trim());
        }
        Err(e) => {
            println!("  d2 not found: {}", e);
        }
    }
    println!();

    // Config file location
    println!("## Configuration");
    if let Some(path) = Config::default_config_path() {
        println!("  Config path: {}", path.display());
        println!("  Config exists: {}", path.exists());
    } else {
        println!("  Config path: (could not determine)");
    }
    println!();

    println!("=== End Debug Info ===");
}

/// Message from render thread to main thread
enum RenderMessage {
    Started,
    Completed(PathBuf),
    CompletedAscii(String),
    Failed(String),
}

struct RenderState {
    /// Whether a render is currently in progress
    is_rendering: bool,
    /// Status message to display
    status: Option<String>,
    /// Path to the currently rendered image (SVG/PNG mode)
    rendered_image_path: Option<PathBuf>,
    /// Cached image output (escape sequences) to avoid re-processing every frame
    cached_image_output: Option<String>,
    /// Rendered ASCII art (ASCII mode)
    rendered_ascii: Option<String>,
    /// The file we're currently rendering (to detect if it changed)
    rendering_file: Option<PathBuf>,
    /// Receiver for render completion messages
    render_rx: Option<Receiver<RenderMessage>>,
    /// Last time we received a file change event (for debouncing)
    last_file_change: Option<Instant>,
    /// Last time we received a resize event (for debouncing)
    last_resize: Option<Instant>,
    /// Whether auto-save should be triggered after render completes
    pending_auto_save: bool,
}

impl RenderState {
    fn new() -> Self {
        Self {
            is_rendering: false,
            status: None,
            rendered_image_path: None,
            cached_image_output: None,
            rendered_ascii: None,
            rendering_file: None,
            render_rx: None,
            last_file_change: None,
            last_resize: None,
            pending_auto_save: false,
        }
    }

    fn reset(&mut self) {
        self.is_rendering = false;
        self.status = None;
        self.rendered_image_path = None;
        self.cached_image_output = None;
        self.rendered_ascii = None;
        self.rendering_file = None;
        self.render_rx = None;
        self.last_file_change = None;
        self.last_resize = None;
        self.pending_auto_save = false;
    }
}

fn run_app<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    term_image: &TerminalImage,
    file_watcher: &mut FileWatcher,
) -> Result<()> {
    let mut render_state = RenderState::new();
    let file_debounce = Duration::from_millis(300);
    let folder_debounce = Duration::from_millis(500);
    let resize_debounce = Duration::from_millis(100);
    let mut needs_redraw = true; // Start with initial draw

    // Create separate watcher for folder
    let mut folder_watcher = FileWatcher::new()?;
    let _ = folder_watcher.watch(&app.folder_path);
    let mut last_folder_change: Option<Instant> = None;

    // If starting in file mode, set up watching and trigger render
    if app.mode == ViewMode::File {
        if let Some(ref path) = app.active_file {
            let _ = file_watcher.watch(path);
            let auto_save = app.export_config.savesvg;
            start_render(
                path.clone(),
                &app.d2_config,
                &mut render_state,
                auto_save,
                term_image.ascii_mode_arg(),
            );
        }
    }

    loop {
        // Track state before checking for changes
        let prev_status = render_state.status.clone();
        let prev_image_path = render_state.rendered_image_path.clone();

        // Check for render completion (non-blocking)
        let render_just_completed = check_render_completion(&mut render_state);

        // Handle auto-save after render completes
        if render_just_completed && render_state.pending_auto_save {
            save_svg(app, &render_state);
            render_state.pending_auto_save = false;
        }

        // Clear old image when new render completes (needed for Sixel/iTerm2)
        if render_just_completed && app.mode == ViewMode::File {
            if clear_image(term_image) {
                let _ = terminal.clear();
            }
        }

        // Clear save status after timeout (3 seconds)
        let prev_save_status = app.save_status.clone();
        app.check_save_status_timeout(3);
        if prev_save_status.is_some() && app.save_status.is_none() {
            needs_redraw = true;
        }

        // Redraw when status or image changes
        if render_state.status != prev_status || render_state.rendered_image_path != prev_image_path
        {
            needs_redraw = true;
        }

        // File mode: check for file changes
        if app.mode == ViewMode::File {
            if file_watcher.has_changes() {
                file_watcher.drain_events();
                render_state.last_file_change = Some(Instant::now());
            }

            // Trigger render after debounce period
            if let Some(last_change) = render_state.last_file_change {
                if last_change.elapsed() >= file_debounce && !render_state.is_rendering {
                    if let Some(ref path) = app.active_file {
                        let auto_save = app.export_config.savesvg;
                        start_render(
                            path.clone(),
                            &app.d2_config,
                            &mut render_state,
                            auto_save,
                            term_image.ascii_mode_arg(),
                        );
                        needs_redraw = true; // Show "Rendering..." in title
                    }
                    render_state.last_file_change = None;
                }
            }
        }

        // Folder mode: check for folder changes
        if app.mode == ViewMode::Folder {
            if folder_watcher.has_changes() {
                folder_watcher.drain_events();
                last_folder_change = Some(Instant::now());
            }

            // Refresh file list after debounce period
            if let Some(last_change) = last_folder_change {
                if last_change.elapsed() >= folder_debounce {
                    app.refresh_files();
                    needs_redraw = true;
                    last_folder_change = None;
                }
            }
        }

        // Handle resize debounce - invalidate cache after resize settles
        if let Some(last_resize) = render_state.last_resize {
            if last_resize.elapsed() >= resize_debounce {
                render_state.cached_image_output = None;
                render_state.last_resize = None;
                needs_redraw = true;
            }
        }

        // Only redraw when something changed
        if needs_redraw {
            match app.mode {
                ViewMode::Folder => {
                    terminal.draw(|frame| ui::render_folder_view(frame, app))?;
                }
                ViewMode::File => {
                    draw_file_view(terminal, app, term_image, &mut render_state)?;
                }
            }
            needs_redraw = false;
        }

        // Poll timeout depends on what we're waiting for:
        // - Rendering/debounce in progress: 50ms to check completion
        // - Folder view with pending changes: 50ms to check debounce
        // - File view idle: 200ms to check file watcher
        // - Folder view idle: 200ms to check folder watcher
        let has_pending_debounce = render_state.is_rendering
            || render_state.last_file_change.is_some()
            || render_state.last_resize.is_some()
            || last_folder_change.is_some();

        let timeout = if has_pending_debounce {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(200) // Poll watchers
        };

        if event::poll(timeout)? {
            match event::read()? {
                Event::Key(key) => {
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }

                    let prev_mode = app.mode;
                    let prev_file = app.active_file.clone();

                    let file_input_result = match app.mode {
                        ViewMode::Folder => {
                            let folder_result = handle_folder_input(app, key.code, key.modifiers);
                            match folder_result {
                                FolderInputResult::Refresh => {
                                    app.refresh_files();
                                }
                                FolderInputResult::OpenInEditor => {
                                    if let Some(path) =
                                        app.files.get(app.selected_index).map(|e| e.path.clone())
                                    {
                                        open_in_editor(app, path, terminal);
                                    }
                                }
                                FolderInputResult::None => {}
                            }
                            FileInputResult::None
                        }
                        ViewMode::File => handle_file_input(app, key.code, key.modifiers),
                    };

                    needs_redraw = true;

                    // Handle mode/file changes
                    if prev_mode == ViewMode::File && app.mode == ViewMode::Folder {
                        if clear_image(term_image) {
                            // Screen was cleared - reset ratatui's buffer for full redraw
                            let _ = terminal.clear();
                        }
                        render_state.reset();
                    } else if app.mode == ViewMode::File {
                        // Handle save/copy/open requests
                        match file_input_result {
                            FileInputResult::SaveSvg => {
                                save_svg(app, &render_state);
                            }
                            FileInputResult::CopyDefault => {
                                let use_vector = app.export_config.copyvectorfirst;
                                copy_to_clipboard(app, &render_state, use_vector);
                            }
                            FileInputResult::CopyAlternate => {
                                let use_vector = !app.export_config.copyvectorfirst;
                                copy_to_clipboard(app, &render_state, use_vector);
                            }
                            FileInputResult::OpenInEditor => {
                                if let Some(path) = app.active_file.clone() {
                                    if open_in_editor(app, path, terminal) {
                                        // Terminal was taken over, need to re-render image
                                        render_state.cached_image_output = None;
                                    }
                                }
                            }
                            _ => {}
                        }

                        // Re-render if file changed OR if settings changed
                        let settings_changed =
                            matches!(file_input_result, FileInputResult::NeedsRender);
                        if prev_mode != ViewMode::File
                            || prev_file != app.active_file
                            || settings_changed
                        {
                            if let Some(ref path) = app.active_file {
                                if prev_file != app.active_file || prev_mode != ViewMode::File {
                                    let _ = file_watcher.watch(path);
                                }
                                if clear_image(term_image) {
                                    // Screen was cleared - reset ratatui's buffer for full redraw
                                    let _ = terminal.clear();
                                }
                                render_state.rendered_image_path = None;
                                render_state.rendered_ascii = None;
                                render_state.cached_image_output = None;
                                let auto_save = app.export_config.savesvg;
                                start_render(
                                    path.clone(),
                                    &app.d2_config,
                                    &mut render_state,
                                    auto_save,
                                    term_image.ascii_mode_arg(),
                                );
                            }
                        }
                    }
                }
                Event::Resize(_, _) => {
                    // Window resized - debounce before redrawing
                    render_state.last_resize = Some(Instant::now());
                }
                _ => {} // Ignore other events (mouse, focus, etc.)
            }
        }

        if app.should_quit {
            break;
        }
    }

    Ok(())
}

fn start_render(
    path: PathBuf,
    d2_config: &config::D2Config,
    render_state: &mut RenderState,
    auto_save: bool,
    ascii_mode: Option<&str>,
) {
    let (tx, rx): (Sender<RenderMessage>, Receiver<RenderMessage>) = mpsc::channel();
    render_state.render_rx = Some(rx);
    render_state.is_rendering = true;
    render_state.rendering_file = Some(path.clone());
    render_state.status = Some("Rendering...".to_string());
    render_state.pending_auto_save = auto_save;
    // Keep old image visible while rendering - unique timestamps prevent file conflicts

    let d2_config = d2_config.clone();
    let ascii_mode = ascii_mode.map(|s| s.to_string());

    thread::spawn(move || {
        let _ = tx.send(RenderMessage::Started);

        match Renderer::new(d2_config) {
            Ok(renderer) => {
                if let Some(ref mode) = ascii_mode {
                    // ASCII mode
                    match renderer.render_ascii(&path, mode) {
                        Ok(ascii_art) => {
                            let _ = tx.send(RenderMessage::CompletedAscii(ascii_art));
                        }
                        Err(e) => {
                            let _ = tx.send(RenderMessage::Failed(format!("{}", e)));
                        }
                    }
                } else {
                    // Image mode (SVG)
                    match renderer.render(&path) {
                        Ok(output_path) => {
                            let _ = tx.send(RenderMessage::Completed(output_path));
                        }
                        Err(e) => {
                            let _ = tx.send(RenderMessage::Failed(format!("{}", e)));
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(RenderMessage::Failed(format!(
                    "Renderer init failed: {}",
                    e
                )));
            }
        }
    });
}

/// Check for render completion and return true if render just completed successfully
fn check_render_completion(render_state: &mut RenderState) -> bool {
    let mut just_completed = false;

    if let Some(ref rx) = render_state.render_rx {
        // Non-blocking receive
        while let Ok(msg) = rx.try_recv() {
            match msg {
                RenderMessage::Started => {
                    render_state.status = Some("Rendering...".to_string());
                }
                RenderMessage::Completed(path) => {
                    render_state.rendered_image_path = Some(path);
                    render_state.rendered_ascii = None;
                    render_state.cached_image_output = None; // Invalidate cache for new image
                    render_state.status = None;
                    render_state.is_rendering = false;
                    just_completed = true;
                }
                RenderMessage::CompletedAscii(ascii_art) => {
                    render_state.rendered_ascii = Some(ascii_art);
                    render_state.rendered_image_path = None;
                    render_state.cached_image_output = None;
                    render_state.status = None;
                    render_state.is_rendering = false;
                    just_completed = true;
                }
                RenderMessage::Failed(error) => {
                    // Truncate long error messages for display
                    let short_error = if error.len() > 200 {
                        format!("{}...", &error[..200])
                    } else {
                        error
                    };
                    render_state.status = Some(format!("Error: {}", short_error));
                    render_state.is_rendering = false;
                }
            }
        }
    }

    just_completed
}

/// Clear any displayed images from terminal
/// Returns true if a full screen clear was performed (caller should call terminal.clear())
fn clear_image(term_image: &TerminalImage) -> bool {
    let clear_cmd = term_image.clear();
    if !clear_cmd.is_empty() {
        let mut stdout = io::stdout();
        let _ = stdout.write_all(clear_cmd.as_bytes());
        let _ = stdout.flush();
    }
    // For iTerm2 and terminals without native image clear, force terminal redraw
    // by outputting a clear-screen sequence. This ensures old image pixels don't persist.
    if term_image.needs_screen_clear() {
        let mut stdout = io::stdout();
        // CSI 2 J - clear entire screen
        // CSI H - move cursor to home
        let _ = stdout.write_all(b"\x1b[2J\x1b[H");
        let _ = stdout.flush();
        return true;
    }
    false
}

/// Open file in external editor (config.editor, $EDITOR, or fallback)
/// Returns true if the terminal was taken over (and needs full redraw including image)
fn open_in_editor<B: Backend>(app: &mut App, path: PathBuf, terminal: &mut Terminal<B>) -> bool {
    // Get editor command, args, and wait flag from config or environment
    let (cmd, args, wait): (String, Vec<String>, bool) =
        if let Some(ref editor_config) = app.config.editor {
            // Use structured config: editor.command, editor.args, editor.wait
            (
                editor_config.command.clone(),
                editor_config.args.clone(),
                editor_config.wait,
            )
        } else {
            // Fall back to $EDITOR or $VISUAL environment variables
            let editor = std::env::var("EDITOR")
                .or_else(|_| std::env::var("VISUAL"))
                .unwrap_or_else(|_| "vi".to_string());

            // Split editor string into command and arguments
            // e.g., "emacsclient -c -nw" -> ["emacsclient", "-c", "-nw"]
            let parts: Vec<&str> = editor.split_whitespace().collect();
            match parts.split_first() {
                Some((cmd, args)) => (
                    cmd.to_string(),
                    args.iter().map(|s| s.to_string()).collect(),
                    true, // Always wait for $EDITOR
                ),
                None => {
                    app.set_save_status("EDITOR is empty".to_string());
                    return false;
                }
            }
        };

    if wait {
        // Leave alternate screen to show editor
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);

        // Run editor and wait for it to exit
        let status = std::process::Command::new(&cmd)
            .args(&args)
            .arg(&path)
            .status();

        // Re-enter alternate screen
        let _ = enable_raw_mode();
        let _ = execute!(stdout, EnterAlternateScreen);
        let _ = terminal.clear();

        // Show status
        match status {
            Ok(exit_status) if exit_status.success() => {
                // No message needed on success
            }
            Ok(exit_status) => {
                app.set_save_status(format!("Editor exited with: {}", exit_status));
            }
            Err(e) => {
                app.set_save_status(format!("Failed to launch {}: {}", cmd, e));
            }
        }

        true // Terminal was taken over, needs full redraw
    } else {
        // Spawn editor in background without taking over terminal
        match std::process::Command::new(&cmd)
            .args(&args)
            .arg(&path)
            .spawn()
        {
            Ok(_) => {
                app.set_save_status(format!("Opened in {}", cmd));
            }
            Err(e) => {
                app.set_save_status(format!("Failed to launch {}: {}", cmd, e));
            }
        }

        false // Terminal not taken over, no special redraw needed
    }
}

/// Copy to clipboard as vector image (PDF/SVG), PNG (raster), or ASCII text
fn copy_to_clipboard(app: &mut App, render_state: &RenderState, use_vector: bool) {
    use config::VectorFormat;

    // ASCII mode: copy text to clipboard (ignore use_vector flag)
    if let Some(ref ascii_art) = render_state.rendered_ascii {
        match arboard::Clipboard::new() {
            Ok(mut clipboard) => match clipboard.set_text(ascii_art) {
                Ok(_) => {
                    app.set_save_status("Copied ASCII to clipboard".to_string());
                }
                Err(e) => {
                    app.set_save_status(format!("Copy failed: {}", e));
                }
            },
            Err(e) => {
                app.set_save_status(format!("Clipboard error: {}", e));
            }
        }
        return;
    }

    // Image mode: Check if we have a rendered SVG
    let source_svg = match &render_state.rendered_image_path {
        Some(path) => path,
        None => {
            app.set_save_status("No rendered image to copy".to_string());
            return;
        }
    };

    if use_vector {
        // Copy as vector image using configured format (PDF or SVG)
        let vector_format = app.export_config.vectorformat;

        // Generate PDF data if needed
        let pdf_data = if vector_format == VectorFormat::Pdf {
            terminal_image::svg_to_pdf(source_svg).ok()
        } else {
            None
        };

        match clipboard::copy_vector_image(source_svg, pdf_data.as_deref(), vector_format) {
            Ok(()) => {
                let format_name = match vector_format {
                    VectorFormat::Pdf => "PDF",
                    VectorFormat::Svg => "SVG",
                };
                app.set_save_status(format!("Copied {} to clipboard", format_name));
            }
            Err(e) => {
                app.set_save_status(format!("Copy failed: {}", e));
            }
        }
    } else {
        // Copy as PNG using arboard (works cross-platform)
        match terminal_image::svg_to_png_data(source_svg) {
            Ok((data, width, height)) => match arboard::Clipboard::new() {
                Ok(mut clipboard) => {
                    let image_data = arboard::ImageData {
                        width,
                        height,
                        bytes: std::borrow::Cow::Owned(data),
                    };
                    match clipboard.set_image(image_data) {
                        Ok(_) => {
                            app.set_save_status("Copied PNG to clipboard".to_string());
                        }
                        Err(e) => {
                            app.set_save_status(format!("Copy failed: {}", e));
                        }
                    }
                }
                Err(e) => {
                    app.set_save_status(format!("Clipboard error: {}", e));
                }
            },
            Err(e) => {
                app.set_save_status(format!("PNG conversion failed: {}", e));
            }
        }
    }
}

/// Save the rendered output to a file next to the source (SVG or ASCII .txt)
fn save_svg(app: &mut App, render_state: &RenderState) {
    // ASCII mode: save to .txt file
    if let Some(ref ascii_art) = render_state.rendered_ascii {
        let target_path = match app.active_file.as_ref() {
            Some(path) => path.with_extension("txt"),
            None => {
                app.set_save_status("No active file".to_string());
                return;
            }
        };

        match std::fs::write(&target_path, ascii_art) {
            Ok(_) => {
                let filename = target_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file");
                app.set_save_status(format!("Saved: {}", filename));
            }
            Err(e) => {
                app.set_save_status(format!("Save failed: {}", e));
            }
        }
        return;
    }

    // Image mode: Check if we have a rendered SVG
    let source_svg = match &render_state.rendered_image_path {
        Some(path) => path,
        None => {
            app.set_save_status("No rendered image to save".to_string());
            return;
        }
    };

    // Get target path
    let target_path = match app.target_svg_path() {
        Some(path) => path,
        None => {
            app.set_save_status("No active file".to_string());
            return;
        }
    };

    // Copy the SVG file
    match std::fs::copy(source_svg, &target_path) {
        Ok(_) => {
            let filename = target_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            app.set_save_status(format!("Saved: {}", filename));
        }
        Err(e) => {
            app.set_save_status(format!("Save failed: {}", e));
        }
    }
}

fn draw_file_view<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &App,
    term_image: &TerminalImage,
    render_state: &mut RenderState,
) -> Result<()> {
    let size = terminal::size()?;

    // Prepare status for display
    let status = render_state.status.as_deref();

    // Draw the UI frame
    terminal.draw(|frame| {
        ui::render_file_view(frame, app, status);
    })?;

    // ASCII mode: display text directly
    if let Some(ref ascii_art) = render_state.rendered_ascii {
        let mut stdout = io::stdout();
        // Calculate available space
        let max_rows = size.1.saturating_sub(4) as usize; // top border + title, bottom border + help bar
        let max_cols = size.0.saturating_sub(4) as usize; // 2 chars border on each side

        // Display ASCII art, truncating to fit
        for (i, line) in ascii_art.lines().take(max_rows).enumerate() {
            execute!(stdout, cursor::MoveTo(2, 2 + i as u16))?;
            // Truncate long lines
            let display_line: String = line.chars().take(max_cols).collect();
            stdout.write_all(display_line.as_bytes())?;
        }
        stdout.flush()?;
        return Ok(());
    }

    // Image mode: display the image using cached output to avoid reprocessing
    // rendered_image_path now points to an SVG file from d2
    if let Some(ref svg_path) = render_state.rendered_image_path {
        if term_image.is_supported() {
            // Calculate available space in terminal cells (inside borders, above help bar)
            let cols = size.0.saturating_sub(4); // 2 chars border on each side
            let rows = size.1.saturating_sub(4); // top border + title, bottom border + help bar

            // Generate and cache image output if needed
            // display_svg renders SVG to PNG at the right size using resvg
            if render_state.cached_image_output.is_none() {
                let output_dir = std::env::temp_dir().join("d2preview");
                let scale = app.config.preview.scale.unwrap_or(1.0);
                if let Ok(output) = term_image.display_svg(svg_path, cols, rows, scale, &output_dir)
                {
                    render_state.cached_image_output = Some(output);
                }
            }

            // Output the cached image data
            if let Some(ref output) = render_state.cached_image_output {
                let mut stdout = io::stdout();
                execute!(stdout, cursor::MoveTo(2, 2))?;
                stdout.write_all(output.as_bytes())?;
                stdout.flush()?;
            }
        }
    }

    Ok(())
}

/// Result of folder input handling
enum FolderInputResult {
    None,
    Refresh,
    OpenInEditor,
}

fn handle_folder_input(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> FolderInputResult {
    use config::Column;

    let page_size = 10;

    match code {
        // Quit
        KeyCode::Esc => {
            app.should_quit = true;
            FolderInputResult::None
        }
        KeyCode::Char('q') => {
            app.should_quit = true;
            FolderInputResult::None
        }
        KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
            app.should_quit = true;
            FolderInputResult::None
        }

        // Navigation
        KeyCode::Up | KeyCode::Char('k') => {
            app.select_previous();
            FolderInputResult::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            app.select_next();
            FolderInputResult::None
        }
        KeyCode::Char('g') => {
            app.select_first();
            FolderInputResult::None
        }
        KeyCode::Char('G') => {
            app.select_last();
            FolderInputResult::None
        }
        KeyCode::PageUp => {
            app.page_up(page_size);
            FolderInputResult::None
        }
        KeyCode::PageDown => {
            app.page_down(page_size);
            FolderInputResult::None
        }
        KeyCode::Home => {
            app.select_first();
            FolderInputResult::None
        }
        KeyCode::End => {
            app.select_last();
            FolderInputResult::None
        }

        // Selection
        KeyCode::Enter | KeyCode::Char(' ') => {
            app.select_file();
            FolderInputResult::None
        }

        // Sort
        KeyCode::Char('n') => {
            app.set_sort_column(Column::Name);
            FolderInputResult::None
        }
        KeyCode::Char('m') => {
            app.set_sort_column(Column::Modified);
            FolderInputResult::None
        }
        KeyCode::Char('s') => {
            app.set_sort_column(Column::Size);
            FolderInputResult::None
        }

        // Refresh
        KeyCode::Char('r') => FolderInputResult::Refresh,

        // Open in editor
        KeyCode::Char('o') => FolderInputResult::OpenInEditor,

        _ => FolderInputResult::None,
    }
}

/// Result of file input handling - what action is needed
enum FileInputResult {
    None,
    NeedsRender,
    SaveSvg,
    CopyDefault,   // Copy using default format from config
    CopyAlternate, // Copy using alternate format
    OpenInEditor,  // Open file in external editor
}

fn handle_file_input(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> FileInputResult {
    // Handle profile modal if open
    if app.is_profile_modal_open() {
        match code {
            KeyCode::Esc | KeyCode::Char('q') => {
                app.close_profile_modal();
                FileInputResult::None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.profile_modal_up();
                FileInputResult::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.profile_modal_down();
                FileInputResult::None
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if app.profile_modal_select() {
                    FileInputResult::NeedsRender
                } else {
                    FileInputResult::None
                }
            }
            _ => FileInputResult::None,
        }
    } else {
        match code {
            // Back to folder view
            KeyCode::Esc | KeyCode::Char('q') => {
                app.back_to_folder();
                FileInputResult::None
            }

            // Quit from anywhere with Ctrl+C
            KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => {
                app.should_quit = true;
                FileInputResult::None
            }

            // Navigate to previous/next file
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Up | KeyCode::Char('k') => {
                app.select_previous();
                app.select_file();
                FileInputResult::NeedsRender
            }
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Down | KeyCode::Char('j') => {
                app.select_next();
                app.select_file();
                FileInputResult::NeedsRender
            }

            // Open profile selection modal
            KeyCode::Char(' ') => {
                app.open_profile_modal();
                FileInputResult::None
            }

            // Toggle sketch mode
            KeyCode::Char('s') => {
                app.toggle_sketch();
                FileInputResult::NeedsRender
            }

            // Adjust pad
            KeyCode::Char('p') => {
                app.increase_pad();
                FileInputResult::NeedsRender
            }
            KeyCode::Char('P') => {
                app.decrease_pad();
                FileInputResult::NeedsRender
            }

            // Toggle scale between profile value and 1.0
            KeyCode::Char('$') => {
                app.toggle_scale();
                FileInputResult::NeedsRender
            }

            // Reset to defaults
            KeyCode::Char('r') => {
                app.reset_settings();
                FileInputResult::NeedsRender
            }

            // Save SVG to file
            KeyCode::Char('S') => FileInputResult::SaveSvg,

            // Copy to clipboard (c = default format, C = alternate format)
            KeyCode::Char('c') => FileInputResult::CopyDefault,
            KeyCode::Char('C') => FileInputResult::CopyAlternate,

            // Open in editor
            KeyCode::Char('o') => FileInputResult::OpenInEditor,

            _ => FileInputResult::None,
        }
    }
}
