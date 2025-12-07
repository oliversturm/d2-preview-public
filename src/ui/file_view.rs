use crate::app::App;
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

pub fn render_file_view(frame: &mut Frame, app: &App, render_status: Option<&str>) {
    let area = frame.area();

    let file_name = app
        .active_file
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("Unknown");

    // Layout: main content area + settings bar + error area (only for errors) + help bar
    let has_error = render_status
        .map(|s| s.starts_with("Error:") || s.starts_with("Render error:"))
        .unwrap_or(false);
    let error_height = if has_error { 6 } else { 0 };

    let chunks = Layout::vertical([
        Constraint::Min(3),               // Main content area
        Constraint::Length(1),            // Settings bar
        Constraint::Length(error_height), // Error area (only when there's an error)
        Constraint::Length(1),            // Help bar
    ])
    .split(area);

    let main_area = chunks[0];
    let settings_area = chunks[1];
    let error_area = chunks[2];
    let help_area = chunks[3];

    // Build title with optional status indicator
    let is_rendering = render_status.map(|s| s == "Rendering...").unwrap_or(false);
    let title = if is_rendering {
        format!(" {} [Rendering...] ", file_name)
    } else {
        format!(" {} ", file_name)
    };

    // Main content block (the image will be rendered into this by the terminal protocol)
    let mut main_block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .title_style(Style::default().add_modifier(Modifier::BOLD));

    // Highlight title when rendering
    if is_rendering {
        main_block = main_block.border_style(Style::default().fg(Color::Yellow));
    }

    frame.render_widget(main_block, main_area);

    // Settings bar - show current profile, sketch, pad, scale, and save status
    let profile_name = app.profile_display_name();
    let sketch_status = if app.d2_config.sketch { "ON" } else { "OFF" };
    let scale = app.config.preview.scale.unwrap_or(1.0);

    let mut spans = vec![
        Span::styled("Profile:", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(&profile_name, Style::default().fg(Color::White)),
        Span::raw("  "),
        Span::styled("Sketch:", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(
            sketch_status,
            if app.d2_config.sketch {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::White)
            },
        ),
        Span::raw("  "),
        Span::styled("Pad:", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(
            format!("{}", app.d2_config.pad),
            Style::default().fg(Color::White),
        ),
        Span::raw("  "),
        Span::styled("Scale:", Style::default().fg(Color::DarkGray)),
        Span::raw(" "),
        Span::styled(format!("{:.1}", scale), Style::default().fg(Color::White)),
    ];

    // Add save status if present
    if let Some(ref status) = app.save_status {
        spans.push(Span::raw("  "));
        let is_error = status.starts_with("Save failed") || status.starts_with("No ");
        spans.push(Span::styled(
            format!("[{}]", status),
            if is_error {
                Style::default().fg(Color::Red)
            } else {
                Style::default().fg(Color::Green)
            },
        ));
    }

    let settings_text = Line::from(spans);
    frame.render_widget(settings_text, settings_area);

    // Error area (only shown when there's an error)
    if has_error {
        if let Some(status) = render_status {
            // Format error for multi-line display
            let error_lines = wrap_text(status, error_area.width.saturating_sub(4) as usize);
            let error_text: Vec<Line> = error_lines
                .into_iter()
                .take(5) // Max 5 lines of error
                .map(|s| Line::from(Span::styled(s, Style::default().fg(Color::Red))))
                .collect();

            let error_paragraph = Paragraph::new(error_text)
                .block(
                    Block::default()
                        .borders(Borders::TOP)
                        .border_style(Style::default().fg(Color::Red)),
                )
                .wrap(Wrap { trim: false });

            frame.render_widget(error_paragraph, error_area);
        }
    }

    // Help bar with settings hotkeys
    let help_text = Line::from(vec![
        Span::styled("←/→", Style::default().fg(Color::Cyan)),
        Span::raw(" Nav  "),
        Span::styled("Space", Style::default().fg(Color::Cyan)),
        Span::raw(" Profile  "),
        Span::styled("s", Style::default().fg(Color::Cyan)),
        Span::raw(" Sketch  "),
        Span::styled("p/P", Style::default().fg(Color::Cyan)),
        Span::raw(" Pad  "),
        Span::styled("$", Style::default().fg(Color::Cyan)),
        Span::raw(" Scale  "),
        Span::styled("S", Style::default().fg(Color::Cyan)),
        Span::raw(" Save  "),
        Span::styled("c", Style::default().fg(Color::Cyan)),
        Span::raw(" Vec  "),
        Span::styled("C", Style::default().fg(Color::Cyan)),
        Span::raw(" PNG  "),
        Span::styled("o", Style::default().fg(Color::Cyan)),
        Span::raw(" Edit  "),
        Span::styled("r", Style::default().fg(Color::Cyan)),
        Span::raw(" Reset  "),
        Span::styled("q", Style::default().fg(Color::Cyan)),
        Span::raw(" Back"),
    ]);

    frame.render_widget(help_text, help_area);

    // Render profile selection modal if open
    if let Some(ref modal) = app.profile_modal {
        render_profile_modal(frame, modal, area);
    }
}

/// Render the profile selection modal
fn render_profile_modal(frame: &mut Frame, modal: &crate::app::ProfileModal, area: Rect) {
    // Calculate modal size and position (centered)
    let modal_width = 30.min(area.width.saturating_sub(4));
    let modal_height = (modal.profiles.len() as u16 + 2).min(area.height.saturating_sub(4));
    let modal_x = (area.width.saturating_sub(modal_width)) / 2;
    let modal_y = (area.height.saturating_sub(modal_height)) / 2;

    let modal_area = Rect {
        x: modal_x,
        y: modal_y,
        width: modal_width,
        height: modal_height,
    };

    // Clear the area behind the modal
    frame.render_widget(Clear, modal_area);

    // Build list items
    let items: Vec<ListItem> = modal
        .profiles
        .iter()
        .map(|name| ListItem::new(name.as_str()))
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(" Select Profile ")
                .title_style(Style::default().add_modifier(Modifier::BOLD))
                .border_style(Style::default().fg(Color::Cyan)),
        )
        .highlight_style(
            Style::default()
                .bg(Color::Cyan)
                .fg(Color::Black)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = ListState::default();
    state.select(Some(modal.selected_index));

    frame.render_stateful_widget(list, modal_area, &mut state);
}

/// Wrap text to fit within the given width
fn wrap_text(text: &str, max_width: usize) -> Vec<String> {
    if max_width == 0 {
        return vec![text.to_string()];
    }

    let mut lines = Vec::new();
    let mut current_line = String::new();

    for word in text.split_whitespace() {
        if current_line.is_empty() {
            current_line = word.to_string();
        } else if current_line.len() + 1 + word.len() <= max_width {
            current_line.push(' ');
            current_line.push_str(word);
        } else {
            lines.push(current_line);
            current_line = word.to_string();
        }
    }

    if !current_line.is_empty() {
        lines.push(current_line);
    }

    if lines.is_empty() {
        lines.push(String::new());
    }

    lines
}
