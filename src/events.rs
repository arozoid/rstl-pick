use std::time::Duration;

use crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent,
    MouseEventKind,
};
use ratatui::layout::{Position, Rect};

/// Events the picker loop cares about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    Quit,
    NavigatePrev,
    NavigateNext,
    Type(char),
    Backspace,
    Select,
    /// A key bound to a menu entry was pressed.
    Shortcut(char),
    /// A visible row was clicked/tapped; the number is its index in the
    /// currently drawn window (not the full filtered list).
    ClickRow(usize),
    Redraw,
}

/// Block forever until a relevant event arrives, then classify it.
///
/// `shortcuts` are the keys bound by the menu; pressing one launches its entry
/// instead of adding to the search query. `list` is the screen area of the
/// entry list from the last frame, used to translate clicks into row indexes.
pub fn next_event(shortcuts: &[char], list: Option<Rect>) -> std::io::Result<AppEvent> {
    loop {
        // A short poll keeps the loop responsive to terminal resizes.
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Resize(_, _) => return Ok(AppEvent::Redraw),
                Event::Mouse(mouse) => {
                    if let Some(ev) = classify_mouse(&mouse, list) {
                        return Ok(ev);
                    }
                }
                // Ignore key release/repeat to avoid double-triggering.
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    if let Some(ev) = classify(&key, shortcuts) {
                        return Ok(ev);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Wheel movement scrolls the list; a left click/tap inside it selects the
/// row under the pointer, which the main loop then launches.
fn classify_mouse(mouse: &MouseEvent, list: Option<Rect>) -> Option<AppEvent> {
    match mouse.kind {
        MouseEventKind::ScrollUp => Some(AppEvent::NavigatePrev),
        MouseEventKind::ScrollDown => Some(AppEvent::NavigateNext),
        MouseEventKind::Down(MouseButton::Left) => {
            let area = list?;
            if area.contains(Position::new(mouse.column, mouse.row)) {
                Some(AppEvent::ClickRow(mouse.row.saturating_sub(area.y) as usize))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn classify(key: &KeyEvent, shortcuts: &[char]) -> Option<AppEvent> {
    // Ctrl+C / Ctrl+\ / Ctrl+Z are ignored entirely (raw mode already disables
    // ISIG; this is belt and braces so no control chord can quit by accident).
    // Any other Ctrl chord is ignored too, so Ctrl+A etc. never pollute.
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return None;
    }

    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => Some(AppEvent::Quit),
        KeyCode::Up | KeyCode::BackTab | KeyCode::Char('k') => Some(AppEvent::NavigatePrev),
        KeyCode::Down | KeyCode::Tab | KeyCode::Char('j') => Some(AppEvent::NavigateNext),
        KeyCode::Enter => Some(AppEvent::Select),
        KeyCode::Backspace => Some(AppEvent::Backspace),
        KeyCode::Char(c) if shortcuts.contains(&c) => Some(AppEvent::Shortcut(c)),
        KeyCode::Char(c) => Some(AppEvent::Type(c)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn wheel_navigates_the_list() {
        let area = Rect::new(10, 5, 40, 9);
        assert!(matches!(
            classify_mouse(&mouse(MouseEventKind::ScrollUp, 12, 6), Some(area)),
            Some(AppEvent::NavigatePrev)
        ));
        assert!(matches!(
            classify_mouse(&mouse(MouseEventKind::ScrollDown, 12, 6), Some(area)),
            Some(AppEvent::NavigateNext)
        ));
    }

    #[test]
    fn click_maps_to_a_row_inside_the_list() {
        let area = Rect::new(10, 5, 40, 9);
        assert!(matches!(
            classify_mouse(&mouse(MouseEventKind::Down(MouseButton::Left), 12, 5), Some(area)),
            Some(AppEvent::ClickRow(0))
        ));
        assert!(matches!(
            classify_mouse(&mouse(MouseEventKind::Down(MouseButton::Left), 49, 8), Some(area)),
            Some(AppEvent::ClickRow(3))
        ));
    }

    #[test]
    fn clicks_outside_the_list_and_other_buttons_are_ignored() {
        let area = Rect::new(10, 5, 40, 9);
        assert_eq!(
            classify_mouse(&mouse(MouseEventKind::Down(MouseButton::Left), 9, 6), Some(area)),
            None
        );
        assert_eq!(
            classify_mouse(&mouse(MouseEventKind::Down(MouseButton::Left), 12, 14), Some(area)),
            None
        );
        assert_eq!(
            classify_mouse(&mouse(MouseEventKind::Down(MouseButton::Right), 12, 6), Some(area)),
            None
        );
    }
}
