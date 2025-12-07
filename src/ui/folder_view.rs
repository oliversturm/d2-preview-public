use crate::app::App;
use crate::config::{Column, SortDirection};
use ratatui::{
    Frame,
    layout::{Constraint, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Row, Table, TableState},
};

pub fn render_folder_view(frame: &mut Frame, app: &mut App) {
    let area = frame.area();

    // Build header based on configured columns, with sort indicators
    let sort_col = app.config.sort.column;
    let sort_dir = app.config.sort.direction;
    let sort_indicator = match sort_dir {
        SortDirection::Asc => " ▲",
        SortDirection::Desc => " ▼",
    };

    let header_cells: Vec<String> = app
        .config
        .columns
        .iter()
        .map(|col| {
            let name = match col {
                Column::Name => "Name",
                Column::Size => "Size",
                Column::Modified => "Modified",
            };
            if *col == sort_col {
                format!("{}{}", name, sort_indicator)
            } else {
                name.to_string()
            }
        })
        .collect();

    let header = Row::new(header_cells)
        .style(
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )
        .height(1);

    // Build rows
    let rows: Vec<Row> = app
        .files
        .iter()
        .map(|entry| {
            let cells: Vec<String> = app
                .config
                .columns
                .iter()
                .map(|col| match col {
                    Column::Name => entry.name.clone(),
                    Column::Size => format_size(entry.size),
                    Column::Modified => format_time(entry.modified),
                })
                .collect();
            Row::new(cells)
        })
        .collect();

    // Column widths
    let widths: Vec<Constraint> = app
        .config
        .columns
        .iter()
        .map(|col| match col {
            Column::Name => Constraint::Min(20),
            Column::Size => Constraint::Length(10),
            Column::Modified => Constraint::Length(19),
        })
        .collect();

    let table = Table::new(rows, widths)
        .header(header)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" {} ", app.folder_path.display())),
        )
        .row_highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    let mut state = TableState::default();
    state.select(Some(app.selected_index));

    frame.render_stateful_widget(table, area, &mut state);

    // Render help bar at bottom
    render_help_bar(frame, area);
}

fn render_help_bar(frame: &mut Frame, area: Rect) {
    let help_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };

    let help_text = Line::from(vec![
        Span::styled("↑/k", Style::default().fg(Color::Cyan)),
        Span::raw(" Up  "),
        Span::styled("↓/j", Style::default().fg(Color::Cyan)),
        Span::raw(" Down  "),
        Span::styled("Enter", Style::default().fg(Color::Cyan)),
        Span::raw(" Select  "),
        Span::styled("n", Style::default().fg(Color::Cyan)),
        Span::raw("/"),
        Span::styled("m", Style::default().fg(Color::Cyan)),
        Span::raw("/"),
        Span::styled("s", Style::default().fg(Color::Cyan)),
        Span::raw(" Sort  "),
        Span::styled("o", Style::default().fg(Color::Cyan)),
        Span::raw(" Edit  "),
        Span::styled("r", Style::default().fg(Color::Cyan)),
        Span::raw(" Refresh  "),
        Span::styled("q", Style::default().fg(Color::Cyan)),
        Span::raw(" Quit"),
    ]);

    frame.render_widget(help_text, help_area);
}

fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} B", bytes)
    }
}

fn format_time(time: std::time::SystemTime) -> String {
    use std::time::UNIX_EPOCH;

    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();

    // Simple formatting without external crate
    // Format: YYYY-MM-DD HH:MM:SS
    let days_since_epoch = secs / 86400;
    let time_of_day = secs % 86400;

    let hours = time_of_day / 3600;
    let minutes = (time_of_day % 3600) / 60;
    let seconds = time_of_day % 60;

    // Approximate date calculation (doesn't handle leap years perfectly but close enough)
    let mut year = 1970;
    let mut remaining_days = days_since_epoch;

    loop {
        let days_in_year = if is_leap_year(year) { 366 } else { 365 };
        if remaining_days < days_in_year {
            break;
        }
        remaining_days -= days_in_year;
        year += 1;
    }

    let days_in_months: [u64; 12] = if is_leap_year(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };

    let mut month = 1;
    for days in days_in_months {
        if remaining_days < days {
            break;
        }
        remaining_days -= days;
        month += 1;
    }

    let day = remaining_days + 1;

    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        year, month, day, hours, minutes, seconds
    )
}

fn is_leap_year(year: u64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}
