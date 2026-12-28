//! Storage-profile management rendering. Rows are non-secret profile
//! metadata (id, provider, routing summary, presence markers); connection
//! URLs and passphrases are never part of this projection.

use ratatui::Frame;
use ratatui::layout::{Constraint, Rect};
use ratatui::text::Span;
use ratatui::widgets::{Cell, Paragraph, Row, Table};

use super::super::components::{cell, pane_block, window_start};
use super::super::state::AppState;
use super::super::storage::{storage_label, storage_routing_summary};
use super::super::theme::Theme;

/// Renders the storage-profile list with current and session-active markers.
#[allow(clippy::too_many_lines)]
pub(super) fn render(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let count = state.storage.profiles.len();
    let block = pane_block(&format!(" Storage profiles · {count} "), theme, true);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height == 0 || inner.width == 0 {
        return;
    }
    if let Some(error) = &state.storage.error {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("Profiles could not be listed: {error}"),
                theme.danger_style(),
            )),
            inner,
        );
        return;
    }
    if !state.storage.loaded {
        frame.render_widget(
            Paragraph::new(Span::styled("Loading profiles…", theme.hint())),
            inner,
        );
        return;
    }
    if state.storage.profiles.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "No storage profiles. Press 'a' to register or initialize one.",
                theme.hint(),
            )),
            inner,
        );
        return;
    }
    let session_id = &state.storage.session_profile_id;
    let height = usize::from(inner.height).saturating_sub(1).max(1);
    let start = window_start(count, state.storage.selected, height);
    let glyphs = theme.glyphs();
    let header = Row::new(vec![
        Cell::from(""),
        Cell::from("Profile"),
        Cell::from("Provider"),
        Cell::from("Storage"),
        Cell::from("Key file"),
        Cell::from("Status"),
    ])
    .style(theme.heading())
    .height(1);
    let rows = state
        .storage
        .profiles
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, profile)| {
            let selected = index == state.storage.selected;
            // `●` marks the profile this session writes through; `*`
            // marks the registry-current profile. Both can be the same row.
            let active = session_id.as_deref() == Some(profile.id.as_str());
            let marker = match (active, profile.current) {
                (true, true) => "●*",
                (true, false) => "● ",
                (false, true) => "* ",
                (false, false) => "  ",
            };
            Row::new(vec![
                Cell::from(cell(&format!(
                    "{}{}",
                    if selected {
                        glyphs.selected
                    } else {
                        glyphs.idle
                    },
                    marker
                ))),
                Cell::from(cell(&profile.id)),
                Cell::from(cell(storage_label(&profile.storage))),
                Cell::from(cell(&storage_routing_summary(&profile.storage))),
                Cell::from(cell(if profile.key_file_present {
                    "present"
                } else {
                    "missing"
                })),
                Cell::from(cell(match profile.storage_present {
                    Some(true) => "present",
                    Some(false) => "missing",
                    None => "remote",
                })),
            ])
            .style(if selected {
                theme.selection()
            } else {
                theme.body()
            })
        });
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(4),
                Constraint::Min(10),
                Constraint::Length(10),
                Constraint::Min(16),
                Constraint::Length(9),
                Constraint::Length(7),
            ],
        )
        .header(header)
        .column_spacing(1),
        inner,
    );
}
