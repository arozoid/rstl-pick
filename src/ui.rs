use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, List, ListItem, ListState, Padding, Paragraph},
    Frame,
};

use crate::app::App;

/// The forest-green accent used throughout the UI (#6aa84f).
pub const ACCENT: Color = Color::Rgb(106, 168, 79);
/// Quiet foreground for secondary text.
const DIM: Color = Color::Rgb(140, 148, 132);
/// Panel background, slightly lifted from the page background.
const PANEL_BG: Color = Color::Rgb(24, 26, 22);
/// Page background (near-black with a green tint).
const PAGE_BG: Color = Color::Rgb(16, 18, 15);

/// The panel and its entry-list area, computed once so rendering and mouse
/// hit-testing always agree on the same coordinates.
struct Geometry {
    panel: Rect,
    inner: Rect,
    list: Rect,
}

/// The bordered panel widget, shared by `geometry` (for `Block::inner`) and
/// `draw` (for rendering).
fn panel_block() -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .style(Style::new().bg(PANEL_BG))
        .border_style(Style::new().fg(ACCENT))
        .title(" pick ")
        .title_alignment(Alignment::Center)
        .title_style(Style::new().fg(ACCENT).add_modifier(Modifier::BOLD))
        .padding(Padding::uniform(1))
}

fn geometry(area: Rect, display: usize) -> Option<Geometry> {
    // A compact, centered panel sized for the configured number of visible
    // rows (`display`; extra matches scroll inside the list). Centering uses
    // explicit rect math ((avail - panel)/2 each side), which is exact and
    // immune to the flex/constraint quirks that mis-center blocks on
    // different terminal sizes (notably narrow/sub-1000px windows).
    let panel_w = 46u16.min(area.width.saturating_sub(2));
    // search box (3) + notice (1) + margins (2) + block border (2) + block
    // padding (2); without the border rows the list area comes out two rows
    // short of `display` and the last entries are scrolled out of view.
    let panel_h = (display as u16 + 10).min(area.height.saturating_sub(2));
    if panel_w < 30 || panel_h < 9 {
        return None;
    }
    let page_x = (area.width - panel_w) / 2;
    let page_y = (area.height - panel_h) / 2;
    let panel = Rect::new(page_x, page_y, panel_w, panel_h);
    if panel.width < 30 || panel.height < 9 {
        return None;
    }

    let panel = panel.inner(Margin::new(1, 1));
    let inner = panel_block().inner(panel);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // search box
            Constraint::Length(1), // notice / spacer
            Constraint::Min(1),    // list
        ])
        .split(inner);

    Some(Geometry {
        panel,
        inner,
        list: layout[2],
    })
}

/// Screen area of the entry list, for translating mouse/touch clicks into a
/// row index. `None` when the terminal is too small for the panel.
pub fn list_rect(area: Rect, display: usize) -> Option<Rect> {
    geometry(area, display).map(|g| g.list)
}

/// Handle terminal resizing and redraw a single frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();

    // Page background.
    frame.render_widget(Block::default().style(Style::new().bg(PAGE_BG)), area);

    let Some(g) = geometry(area, app.display) else {
        render_too_small(frame, area);
        return;
    };

    frame.render_widget(panel_block(), g.panel);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // search box
            Constraint::Length(1), // notice / spacer
            Constraint::Min(1),    // list
        ])
        .split(g.inner);

    render_search(frame, layout[0], &app.query);
    render_notice(frame, layout[1], app.notice.as_deref());
    render_list(frame, g.list, app);

    render_footer(frame, area);
}

/// Transient status line (e.g. "icon copied"); a blank spacer when idle.
fn render_notice(frame: &mut Frame, area: Rect, notice: Option<&str>) {
    if let Some(msg) = notice {
        let text = Paragraph::new(Line::from(Span::styled(msg, Style::new().fg(ACCENT))))
            .alignment(Alignment::Center);
        frame.render_widget(text, area);
    }
}

/// The search box: a bordered input with the current query and the terminal's
/// bar cursor at the end of the text (only while there is something to edit).
fn render_search(frame: &mut Frame, area: Rect, query: &str) {
    let input = Paragraph::new(Line::from(vec![
        Span::styled("  ", Style::new().fg(ACCENT)),
        Span::raw(query),
    ]))
    .block(
        Block::bordered()
            .border_type(BorderType::Plain)
            .border_style(Style::new().fg(ACCENT))
            .title(" search ")
            .title_style(Style::new().fg(DIM)),
    );
    frame.render_widget(input, area);

    // Position the real cursor right after the typed text so it reads as the
    // caret. An empty query leaves the cursor hidden. Clamp to the input's
    // inner width so a long query can never place the cursor outside the box.
    if !query.is_empty() {
        let inner_w = area.width.saturating_sub(4); // borders + left spacing
        let text_w = Line::from(Span::raw(query)).width() as u16;
        let cursor_x = area.x + 1 /* border */ + 2 /* spacing */ + text_w.min(inner_w.saturating_sub(1));
        let cursor_y = area.y + 1;
        if cursor_x < area.x + area.width.saturating_sub(1) && cursor_y < area.y + area.height {
            frame.set_cursor_position((cursor_x, cursor_y));
        }
    }
}

/// The entry list: one row per visible entry, in order, with no gaps. An entry
/// whose program is not installed is not a row at all (see [`App::matched`]),
/// so the rows below it move up into the space.
fn render_list(frame: &mut Frame, area: Rect, app: &mut App) {
    let window = app.window();
    // Nothing to launch in view: either the query matched no entry, or every
    // entry it matched belongs to a program that is not installed. Both are dead
    // ends, so say so rather than leaving a blank panel.
    if window.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled("no match", Style::new().fg(DIM))))
            .alignment(Alignment::Center);
        frame.render_widget(empty, area);
        return;
    }

    let items: Vec<ListItem> = window
        .iter()
        .map(|entry| {
            ListItem::new(Line::from(vec![
                Span::styled(format!(" {} ", entry.key), Style::new().fg(ACCENT)),
                Span::raw(" "),
                Span::styled(
                    entry.label.clone(),
                    Style::new().fg(Color::Rgb(150, 165, 138)),
                ),
                Span::styled(format!("  {}", entry.hint), Style::new().fg(DIM)),
            ]))
            .style(Style::new().bg(PANEL_BG))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ")
        .highlight_spacing(ratatui::widgets::HighlightSpacing::WhenSelected);

    // A local state (instead of one owned by App) keeps the highlight a pure
    // function of the current window: the list never scrolls itself, the app
    // scrolls the window and reports where the highlight sits inside it.
    let mut state = ListState::default().with_offset(0);
    state.select(app.highlight());
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_too_small(frame: &mut Frame, area: Rect) {
    let msg = Paragraph::new("Terminal too small, please enlarge the window.")
        .style(Style::new().fg(ACCENT))
        .alignment(Alignment::Center);
    frame.render_widget(msg, area);
}

/// Bottom-anchored keybinding hint.
fn render_footer(frame: &mut Frame, area: Rect) {
    let footer = Paragraph::new(
        Line::from(vec![
            Span::styled("keys", Style::new().fg(ACCENT)),
            Span::raw(" launch   "),
            Span::styled("↑↓/wheel", Style::new().fg(ACCENT)),
            Span::raw(" move   "),
            Span::styled("enter/click", Style::new().fg(ACCENT)),
            Span::raw(" run   "),
            Span::styled("q", Style::new().fg(ACCENT)),
            Span::raw(" quit"),
        ])
        .alignment(Alignment::Center),
    )
    .style(Style::new().fg(DIM));
    frame.render_widget(
        footer,
        Rect::new(0, area.height.saturating_sub(1), area.width, 1),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app::App, config::MenuEntry};
    use ratatui::{backend::TestBackend, Terminal};

    const MISSING: &str = "rstl-pick-test-missing";
    const PRESENT: &str = "sh";

    fn entry(label: &str, installed: bool) -> MenuEntry {
        MenuEntry {
            label: label.to_string(),
            key: 'a',
            command: "true".to_string(),
            hint: String::new(),
            clip_stdout: false,
            needs: Some(vec![if installed { PRESENT } else { MISSING }.to_string()]),
        }
    }

    /// Render once and return the terminal contents as text, row by row.
    fn render(app: &mut App, w: u16, h: u16) -> Vec<String> {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| draw(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    /// The entry labels drawn in the list panel, in order. Blank rows (no
    /// label) are skipped, so the length is the number of *visible* rows.
    fn drawn_labels(rows: &[String]) -> Vec<String> {
        rows.iter()
            .filter_map(|r| {
                r.split_whitespace()
                    .find(|w| {
                        w.len() == 3
                            && w.starts_with('e')
                            && w[1..].chars().all(|c| c.is_ascii_digit())
                    })
                    .map(|w| w.to_string())
            })
            .collect()
    }

    /// The row the first drawn label sits on, so a test can measure the gap
    /// between the search box and the top of the list.
    fn first_label_row(rows: &[String], labels: &[String]) -> usize {
        rows.iter()
            .position(|r| r.contains(&labels[0]))
            .expect("the first label is drawn somewhere")
    }

    #[test]
    fn missing_programs_take_no_space() {
        // 11 entries, display 9, e03/e05/e07 not installed. The drawn panel
        // must show e01 e02 e04 e06 e08 e09 e10 e11 -- the entries below a
        // missing one move up into its row instead of leaving a hole.
        let entries = (1..=11)
            .map(|i| entry(&format!("e{i:02}"), !matches!(i, 3 | 5 | 7)))
            .collect();
        let mut app = App::new(entries, 9);
        let rows = render(&mut app, 60, 24);

        let labels = drawn_labels(&rows);
        assert_eq!(
            labels,
            vec!["e01", "e02", "e04", "e06", "e08", "e09", "e10", "e11"],
            "rows below a missing program should move up"
        );
        // No blank line between the panel's first list row and the first entry.
        let search = rows
            .iter()
            .position(|r| r.contains("search"))
            .expect("the search box is drawn");
        let first = first_label_row(&rows, &labels);
        assert!(
            first - search <= 5,
            "expected the first entry right under the search box, \
             search at row {search}, first entry at row {first}"
        );
    }

    #[test]
    fn a_missing_first_entry_leaves_no_gap_at_the_top() {
        // The rstl row itself when the wrapper is not installed: the list must
        // start with the next entry, not with a hole.
        let entries = (1..=4)
            .map(|i| entry(&format!("e{i:02}"), i != 1))
            .collect();
        let mut app = App::new(entries, 9);
        let rows = render(&mut app, 60, 24);
        let labels = drawn_labels(&rows);
        assert_eq!(labels, vec!["e02", "e03", "e04"]);
        let search = rows.iter().position(|r| r.contains("search")).unwrap();
        let first = first_label_row(&rows, &labels);
        assert!(
            first - search <= 5,
            "a hole above e02: search at row {search}, e02 at row {first}"
        );
    }

    #[test]
    fn all_installed_fills_every_row() {
        let entries = (1..=9).map(|i| entry(&format!("e{i:02}"), true)).collect();
        let mut app = App::new(entries, 9);
        let rows = render(&mut app, 60, 24);
        let labels = drawn_labels(&rows);
        assert_eq!(labels.len(), 9, "expected 9 filled rows, got {labels:?}");
    }

    #[test]
    fn highlight_moves_past_missing_rows() {
        let entries = (1..=11)
            .map(|i| entry(&format!("e{i:02}"), !matches!(i, 3 | 5 | 7)))
            .collect();
        let mut app = App::new(entries, 9);
        let first = render(&mut app, 60, 24);
        assert!(
            first.iter().any(|r| r.contains('▶')),
            "the first row should be highlighted on start"
        );
        // Two steps: e01 -> e02 -> e04 (e03 is uninstalled).
        app.next();
        app.next();
        let after = render(&mut app, 60, 24);
        let highlighted = after
            .iter()
            .find(|r| r.contains('▶'))
            .expect("a row should be highlighted");
        assert!(
            highlighted.contains("e04"),
            "expected e04 highlighted, got {highlighted:?}"
        );
        // ... and e04 is the third drawn row: the missing e03 left no row.
        let labels = drawn_labels(&after);
        assert_eq!(labels[2], "e04");
    }

    #[test]
    fn list_rect_matches_the_rows_that_are_drawn() {
        // Mouse hit-testing uses list_rect; it must point at the same rows the
        // list widget painted, or a click launches the neighbouring entry.
        let entries = (1..=5).map(|i| entry(&format!("e{i:02}"), true)).collect();
        let mut app = App::new(entries, 9);
        let (w, h) = (60, 24);
        let rows = render(&mut app, w, h);
        let labels = drawn_labels(&rows);
        let list = list_rect(Rect::new(0, 0, w, h), app.display).expect("panel fits");

        let first = first_label_row(&rows, &labels) as u16;
        assert_eq!(
            list.y, first,
            "list starts at row {first}, hit-testing at {}",
            list.y
        );
        // A click two rows below the top must select the third entry.
        assert!(app.select_window_row(2));
        assert_eq!(app.current_selection().unwrap().label, "e03");
        // A click on the first row selects the first entry.
        assert!(app.select_window_row(0));
        assert_eq!(app.current_selection().unwrap().label, "e01");
    }

    #[test]
    fn no_match_still_renders() {
        let entries = (1..=5).map(|i| entry(&format!("e{i:02}"), true)).collect();
        let mut app = App::new(entries, 9);
        app.type_char('z');
        let rows = render(&mut app, 60, 24);
        assert!(rows.iter().any(|r| r.contains("no match")));
    }

    #[test]
    fn all_entries_missing_says_no_match() {
        // Nothing is installed: there is no row to show, so the panel reports
        // it instead of looking frozen.
        let entries = (1..=4).map(|i| entry(&format!("e{i:02}"), false)).collect();
        let mut app = App::new(entries, 9);
        let rows = render(&mut app, 60, 24);
        assert!(rows.iter().any(|r| r.contains("no match")), "{rows:?}");
        assert!(!rows.iter().any(|r| r.contains("e0")));
    }
}
