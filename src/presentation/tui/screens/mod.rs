//! Master-detail credential manager screen rendering.
//!
//! All rendered content is sanitized; field values are rendered only as
//! `FieldValueState` markers and never as plaintext. The only surface that can
//! display an explicitly authorized revealed value is the reveal overlay.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, Wrap};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::modules::credential::domain::{CredentialField, FieldValueState};

use super::components::{
    ascii_fallback, border_set, cell, centered, display_width, pad, render_confirm_dialog,
    render_keymap, render_palette, render_picker, render_text_dialog, truncate, window_start,
};
use super::keymap::{CREDENTIALS_NAV, NavBinding, PROJECTS_NAV, SHARED_NAV, help_groups};
use super::spacing::{GROUP_TIGHT, PANEL, SECTION};
use super::state::{
    AppState, CreateFlow, Dialog, Mode, MultilineDialog, PAGE_SIZE, Pane, View, Workspace,
    filter_palette, palette_entries, value_state_text,
};
use super::theme::Theme;

mod dashboard;
mod projects;
mod security;
mod storage;
mod tags;
mod usage;

const MIN_WIDTH: u16 = 56;
const MIN_HEIGHT: u16 = 12;

/// Renders the whole application frame for the current state.
pub(crate) fn render(frame: &mut Frame, state: &AppState, theme: Theme) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        // The mark joins the notice only when the terminal can hold it
        // without pushing the actionable message off-screen.
        let show_mark = area.height >= 18 && area.width >= 13;
        let mark = if theme.ascii {
            &super::brand::T_ROWS_ASCII
        } else {
            &super::brand::T_ROWS_FULL
        };
        let body = if show_mark {
            format!(
                "{}\n\n{}\nTerminal too small ({}x{}); need at least {MIN_WIDTH}x{MIN_HEIGHT}.",
                super::brand::PRODUCT_NAME,
                super::brand::t_block(mark),
                area.width,
                area.height
            )
        } else {
            format!(
                "Terminal too small ({}x{}); need at least {MIN_WIDTH}x{MIN_HEIGHT}.",
                area.width, area.height
            )
        };
        // Wrap instead of clipping: the required minimum dimensions are
        // the actionable part of this notice and must survive a 40-column
        // terminal, with or without the brand mark.
        frame.render_widget(Paragraph::new(body).wrap(Wrap { trim: false }), area);
        return;
    }

    let rows = Layout::vertical([
        Constraint::Length(GROUP_TIGHT),
        Constraint::Min(SECTION + GROUP_TIGHT),
        Constraint::Length(GROUP_TIGHT),
        Constraint::Length(GROUP_TIGHT),
    ])
    .split(area);

    render_navigation(frame, state, theme, rows[0]);

    if state.org.view == View::CredentialsDashboard {
        dashboard::render_credentials(frame, state, theme, rows[1]);
    } else if state.org.view == View::ProjectsDashboard {
        dashboard::render_projects(frame, state, theme, rows[1]);
    } else if state.org.view == View::Projects {
        projects::render(frame, state, theme, rows[1]);
    } else if state.org.view == View::Usage {
        usage::render(frame, state, theme, rows[1]);
    } else if state.org.view == View::Security {
        security::render(frame, state, theme, rows[1]);
    } else if state.org.view == View::Tags {
        tags::render(frame, state, theme, rows[1]);
    } else if state.org.view == View::Storage {
        storage::render(frame, state, theme, rows[1]);
    } else if state.org.view == View::Credentials {
        // Minimum-terminal adaptation (80x24): below 100 columns a
        // side-by-side detail pane leaves neither surface usable, so the
        // list and the details table share the region by mode instead of
        // being squeezed together. No key hint is ever truncated to fit.
        if rows[1].width < 100 {
            if state.mode == Mode::Details && state.details.is_some() {
                render_details(frame, state, theme, rows[1]);
            } else if state.org.pane == Pane::Tree {
                // The focused pane must stay visible at every width:
                // operating an off-screen tree selection would silently
                // change the folder filter the operator cannot see.
                render_tree(frame, state, theme, rows[1]);
            } else {
                render_list(frame, state, theme, rows[1]);
            }
        } else if rows[1].width >= 140 {
            let panes = Layout::horizontal([
                Constraint::Percentage(22),
                Constraint::Percentage(30),
                Constraint::Percentage(48),
            ])
            .split(rows[1]);
            render_tree(frame, state, theme, panes[0]);
            render_list(frame, state, theme, panes[1]);
            render_details(frame, state, theme, panes[2]);
        } else {
            let panes =
                Layout::horizontal([Constraint::Percentage(38), Constraint::Percentage(62)])
                    .split(rows[1]);
            if state.org.pane == Pane::Tree {
                render_tree(frame, state, theme, panes[0]);
            } else {
                render_list(frame, state, theme, panes[0]);
            }
            render_details(frame, state, theme, panes[1]);
        }
    } else {
        // The remaining view is the secure-notes workspace.
        let panes = Layout::horizontal([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(rows[1]);
        render_note_list(frame, state, theme, panes[0]);
        render_note_details(frame, state, theme, panes[1]);
    }

    // A workspace transition masks content only: status, key hints, and
    // overlays stay readable while the wipe finishes.
    if let Some(transition) = state.transition.as_ref() {
        super::transition::render(frame, rows[1], transition, theme);
    }

    // Status above the hint line: errors are read before the key map.
    render_status(frame, state, theme, rows[2]);
    render_keymap(
        frame,
        theme,
        rows[3],
        fit_keymap_hint(state, usize::from(rows[3].width)),
    );

    render_overlays(frame, state, theme, rows[1]);

    // Single rendering-level ASCII guard: every surface above (including
    // overlays and future strings) is already composed into the buffer, so
    // `--ascii` cannot regress by adding a new widget or literal.
    if theme.ascii {
        ascii_fallback(frame.buffer_mut());
    }
}

/// One navigation row: the two workspace tabs, the active workspace's
/// destinations, and the shared management pages. All labels and keys come
/// from the same descriptors used by global key handling and help, so there is
/// one location per concept and no second mode/context row to keep in sync.
fn render_navigation(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let width = usize::from(area.width);
    let tier = if width >= 140 {
        2
    } else {
        usize::from(width >= 110)
    };
    let mut line = NavLine::new(tier);
    // Product identity leads the row at every tier; destinations follow.
    line.push(Span::styled(super::brand::NAV_IDENTITY, theme.heading()));
    push_workspace_tabs(&mut line, state.workspace(), tier, theme);
    match state.workspace() {
        Workspace::Credentials => push_credentials_destinations(&mut line, state, tier, theme),
        Workspace::Projects => push_project_destinations(&mut line, state, tier, theme),
    }
    push_shared_destinations(&mut line, state, tier, theme);
    render_header_line(frame, area, line.spans);
}

/// Navigation row under construction. The separator is part of the width
/// tier: the narrow tier relies on the two-cell selection prefixes alone.
struct NavLine {
    spans: Vec<Span<'static>>,
    separator: &'static str,
}

impl NavLine {
    fn new(tier: usize) -> Self {
        Self {
            spans: Vec::new(),
            separator: match tier {
                0 => "",
                1 => " ",
                _ => "  ",
            },
        }
    }

    fn push(&mut self, span: Span<'static>) {
        if !self.spans.is_empty() && !self.separator.is_empty() {
            self.spans.push(Span::raw(self.separator));
        }
        self.spans.push(span);
    }
}

fn push_workspace_tabs(line: &mut NavLine, workspace: Workspace, tier: usize, theme: Theme) {
    for (active, label) in [
        (workspace == Workspace::Credentials, "Credentials"),
        (workspace == Workspace::Projects, "Projects"),
    ] {
        let (label, prefix) = if tier == 0 {
            (
                if label == "Credentials" {
                    "Cred"
                } else {
                    "Proj"
                },
                if active { "> " } else { "  " },
            )
        } else {
            (label, if active { "> [ " } else { "  [ " })
        };
        line.push(Span::styled(
            format!("{prefix}{label}{}", if tier == 0 { "" } else { " ]" }),
            theme.indicator(active),
        ));
    }
}

fn push_credentials_destinations(line: &mut NavLine, state: &AppState, tier: usize, theme: Theme) {
    let home = state.home_view();
    let all_active = home == View::Credentials
        && state.org.pane != Pane::Tree
        && state.org.folder_filter.is_none()
        && !state.org.unfiled_only
        && state.org.tag_filter.is_empty();
    let folders_active = home == View::Credentials
        && state.org.pane == Pane::Tree
        && state.org.tag_filter.is_empty();
    for binding in CREDENTIALS_NAV {
        let active = match binding.action {
            super::state::TuiAction::OpenDashboard => home == View::CredentialsDashboard,
            super::state::TuiAction::SwitchToCredentialsMode => all_active,
            super::state::TuiAction::SwitchToNotesMode => home == View::Notes,
            super::state::TuiAction::SwitchToFolders => folders_active,
            super::state::TuiAction::SwitchToTags => home == View::Tags,
            _ => false,
        };
        line.push(nav_span(binding, active, tier, theme));
    }
}

fn push_project_destinations(line: &mut NavLine, state: &AppState, tier: usize, theme: Theme) {
    let home = state.home_view();
    let projects_active =
        home == View::Projects && state.mode != Mode::Search && state.projects.filter.is_empty();
    let search_active =
        home == View::Projects && (state.mode == Mode::Search || !state.projects.filter.is_empty());
    for binding in PROJECTS_NAV {
        let active = match binding.action {
            super::state::TuiAction::OpenDashboard => home == View::ProjectsDashboard,
            _ => projects_active,
        };
        line.push(nav_span(binding, active, tier, theme));
    }
    line.push(Span::styled(
        format!(
            "{}/ {}",
            if search_active { "> " } else { "  " },
            if tier == 0 { "Find" } else { "Search" }
        ),
        theme.indicator(search_active),
    ));
}

fn push_shared_destinations(line: &mut NavLine, state: &AppState, tier: usize, theme: Theme) {
    for binding in SHARED_NAV {
        let active = match binding.action {
            super::state::TuiAction::OpenUsageView => state.org.view == View::Usage,
            super::state::TuiAction::OpenSecurityView => state.org.view == View::Security,
            _ => false,
        };
        line.push(nav_span(binding, active, tier, theme));
    }
}

fn nav_span(binding: &NavBinding, active: bool, tier: usize, theme: Theme) -> Span<'static> {
    let label = match tier {
        2 => binding.label,
        1 => binding.compact_label,
        _ => binding.narrow_label,
    };
    Span::styled(
        format!(
            "{}{} {label}",
            if active { "> " } else { "  " },
            binding.key
        ),
        theme.indicator(active),
    )
}

/// Renders the navigation row, truncating whole trailing segments only when
/// the terminal is narrower than the documented 80-column minimum.
fn render_header_line(frame: &mut Frame, area: Rect, left: Vec<Span<'static>>) {
    let width = usize::from(area.width);
    let mut spans = Vec::new();
    let mut used = 0usize;
    for span in left {
        if used >= width {
            break;
        }
        let piece = truncate(span.content.as_ref(), width - used);
        used += display_width(&piece);
        spans.push(Span::styled(piece, span.style));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn focus_prefix(focused: bool) -> &'static str {
    if focused { "> " } else { "  " }
}

fn render_list(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let listing = if state.total == 0 {
        "0".to_owned()
    } else if state.credentials.is_empty() {
        format!("0 of {}", state.total)
    } else {
        let start = state.offset + 1;
        let end = state.offset + state.credentials.len();
        format!("{start}-{end} of {}", state.total)
    };
    let page = if state.total > PAGE_SIZE {
        format!(
            " · page {}/{}",
            state.offset / PAGE_SIZE + 1,
            state.total.div_ceil(PAGE_SIZE)
        )
    } else {
        String::new()
    };
    let title = if state.mode == Mode::Search {
        format!(" Credentials · /{} ", state.query)
    } else if state.query.is_empty() {
        format!(" Credentials · {listing}{page} ")
    } else {
        format!(" Credentials · filter: {} · {listing}{page} ", state.query)
    };
    let focused = state.mode == Mode::Normal && state.org.pane == Pane::List;
    let title = format!("{}{}", focus_prefix(focused), title.trim_start());
    let block = Block::default()
        .title(cell(&truncate(
            &title,
            usize::from(area.width.saturating_sub(2)),
        )))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if state.credentials.is_empty() {
        let org_filtered = state.org.folder_filter.is_some()
            || state.org.unfiled_only
            || !state.org.tag_filter.is_empty()
            || state.org.note_credential_filter.is_some();
        let lines = if !state.query.is_empty() {
            vec![
                Line::from(Span::styled(
                    format!("No credentials match \"{}\".", cell(&state.query)),
                    theme.hint(),
                )),
                Line::from(Span::styled("Esc: clear filter", theme.hint())),
            ]
        } else if org_filtered {
            // Organization-filtered empty must not claim the vault is
            // empty; name the remedy instead.
            vec![
                Line::from(Span::styled(
                    "No credentials match the active organization filter.",
                    theme.hint(),
                )),
                Line::from(Span::styled(
                    "Press 'u' to clear organization filters.",
                    theme.hint(),
                )),
            ]
        } else {
            vec![Line::from(Span::styled(
                "No credentials. Press 'n' to create one.",
                theme.hint(),
            ))]
        };
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), inner);
        return;
    }

    let visible = usize::from(inner.height).max(1);
    let start = window_start(state.credentials.len(), state.selected, visible);
    let rows = state
        .credentials
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .map(|(index, item)| {
            let marker = if item.deleted_at.is_some() {
                " (removed)"
            } else {
                ""
            };
            let text = format!("{}{}", item.name, marker);
            let style = if index == state.selected {
                theme.selection()
            } else {
                theme.body()
            };
            Row::new(vec![Cell::from(cell(&text))]).style(style)
        });
    frame.render_widget(Table::new(rows, [Constraint::Min(10)]), inner);
}

fn render_details(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let focused = state.mode == Mode::Details;
    let block = Block::default()
        .title(cell(&format!("{}Details ", focus_prefix(focused))))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    // The frame buffer is not reset between draws, so retained rows from a
    // previously selected credential must be cleared before either branch
    // renders; Paragraph and Table only write the cells they have content for.
    frame.render_widget(Clear, inner);

    let Some(details) = &state.details else {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "Select a credential and press Enter.",
                theme.hint(),
            )),
            inner,
        );
        return;
    };

    let width = usize::from(inner.width);
    let description = details.description.as_deref().unwrap_or("-");
    // Metadata is information the user came to read, so it wraps instead of
    // truncating. Name, Description, the combined Created/Updated row, and
    // Tags stay in that order; the header takes the rows the wrapped text
    // needs up to half the pane (never shrinking the fields table below
    // its header plus one row), and any remainder scrolls with Ctrl+J/K.
    // Field values are untouched by this layout: they remain masked.
    let logical_meta = [
        format!("Name: {}", cell(&details.name)),
        format!("Description: {}", cell(description)),
        format!(
            "Created: {}   Updated: {}",
            cell(&details.created_at),
            cell(&details.updated_at)
        ),
        format!(
            "Tags: {}",
            if details.tags.is_empty() {
                "-".to_owned()
            } else {
                cell(&details.tags.join(", "))
            }
        ),
    ];
    let meta: Vec<Line<'static>> = logical_meta
        .iter()
        .flat_map(|line| wrap_metadata_line(line, width))
        .collect();
    let inner_height = usize::from(inner.height);
    // The metadata header gets its wrapped rows plus the tight blank-row
    // separator, bounded below by one panel step and above by half the
    // pane so the fields table always keeps its header and a row.
    let wanted = meta
        .len()
        .saturating_add(usize::from(GROUP_TIGHT))
        .min((usize::from(PANEL) + usize::from(GROUP_TIGHT)).max(inner_height / 2));
    let header_height = wanted
        .min(inner_height.saturating_sub(usize::from(GROUP_TIGHT) * 2))
        .max(inner_height.min(1));
    let header = Layout::vertical([
        Constraint::Length(u16::try_from(header_height).unwrap_or(u16::MAX)),
        Constraint::Min(SECTION),
    ])
    .split(inner);
    let visible_meta = usize::from(header[0].height);
    let max_meta_scroll = meta.len().saturating_sub(visible_meta);
    state.clamp_details_meta_scroll(max_meta_scroll);
    let meta_offset = state.details_meta_offset();
    let visible_lines: Vec<Line<'static>> = meta
        .into_iter()
        .skip(meta_offset)
        .take(visible_meta)
        .collect();
    frame.render_widget(Paragraph::new(visible_lines), header[0]);

    let visible = usize::from(header[1].height.saturating_sub(1)).max(1);
    let start = window_start(details.fields.len(), state.field_index, visible);
    let rows = details
        .fields
        .iter()
        .enumerate()
        .skip(start)
        .take(visible)
        .map(|(index, field)| field_table_row(field, focused && index == state.field_index, theme));
    frame.render_widget(
        Table::new(
            rows,
            [
                Constraint::Length(12),
                Constraint::Min(8),
                Constraint::Length(10),
                Constraint::Min(20),
            ],
        )
        .header(Row::new(vec!["key", "label", "type", "value"]).style(theme.hint())),
        header[1],
    );
}

/// Wraps one already-sanitized metadata line into visual rows of at most
/// `width` terminal cells. Words break at spaces when they fit; a single
/// word longer than the pane (a 170-character description with no spaces)
/// hard-breaks by grapheme so wide glyphs are never split and no character
/// is lost. An empty result still yields one blank row.
fn wrap_metadata_line(value: &str, width: usize) -> Vec<Line<'static>> {
    if width == 0 {
        return vec![Line::from("")];
    }
    let mut rows: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut used = 0usize;
    let mut word = String::new();
    let mut word_width = 0usize;
    // Flush the pending word into the current row, wrapping or hard-
    // breaking it as needed. A word that exactly fills the row stays whole.
    let flush_word = |rows: &mut Vec<String>,
                      current: &mut String,
                      used: &mut usize,
                      word: String,
                      word_width: usize| {
        if word_width == 0 {
            return;
        }
        let needs_space = *used > 0;
        if needs_space && *used + 1 + word_width <= width {
            current.push(' ');
            current.push_str(&word);
            *used += 1 + word_width;
            return;
        }
        if needs_space {
            rows.push(std::mem::take(current));
            *used = 0;
        }
        if word_width <= width {
            current.push_str(&word);
            *used = word_width;
            return;
        }
        // Hard-break an overlong word by grapheme.
        for grapheme in word.graphemes(true) {
            let glyph_width = display_width(grapheme);
            if *used > 0 && *used + glyph_width > width {
                rows.push(std::mem::take(current));
                *used = 0;
            }
            current.push_str(grapheme);
            *used += glyph_width;
        }
    };
    for grapheme in value.graphemes(true) {
        if grapheme == " " {
            flush_word(
                &mut rows,
                &mut current,
                &mut used,
                std::mem::take(&mut word),
                word_width,
            );
            word_width = 0;
        } else {
            word.push_str(grapheme);
            word_width += display_width(grapheme);
        }
    }
    flush_word(&mut rows, &mut current, &mut used, word, word_width);
    rows.push(current);
    rows.into_iter().map(Line::from).collect()
}

/// One details-table row. Only a required field that is actually missing or
/// empty gets a warning marker; sensitivity and defaults stay metadata.
fn field_table_row(field: &CredentialField, selected: bool, theme: Theme) -> Row<'static> {
    let style = if selected {
        theme.selection()
    } else {
        theme.body()
    };
    let value = value_state_text(&field.value_state);
    let warning = field.required
        && matches!(
            field.value_state,
            FieldValueState::Missing | FieldValueState::Empty
        );
    let value_cell = if warning {
        Cell::from(format!("{value} · required")).style(theme.danger_style())
    } else {
        Cell::from(value)
    };
    Row::new(vec![
        Cell::from(cell(field.key.as_str())),
        Cell::from(cell(&field.label)),
        Cell::from(field.field_type.legacy_wire_name().to_owned()),
        value_cell,
    ])
    .style(style)
}

fn render_help(frame: &mut Frame, state: &AppState, theme: Theme) {
    let groups = help_groups(state);
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(Span::styled(
        format!(
            "{} — {}",
            super::brand::PRODUCT_NAME,
            super::brand::PRODUCT_TAGLINE
        ),
        theme.heading(),
    )));
    let mark_rows = if theme.ascii {
        &super::brand::T_ROWS_ASCII
    } else {
        &super::brand::T_ROWS_COMPACT
    };
    for row in mark_rows {
        lines.push(Line::from(Span::styled(
            row.trim_end().to_owned(),
            theme.title(),
        )));
    }
    lines.push(Line::from(""));
    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(group.title, theme.title())));
        for row in &group.rows {
            lines.push(Line::from(vec![
                Span::styled(pad(&row.keys, 14), theme.heading()),
                Span::styled(row.label, theme.body()),
            ]));
        }
    }
    let width = lines
        .iter()
        .map(|line| {
            line.spans
                .iter()
                .map(|span| display_width(span.content.as_ref()))
                .sum::<usize>()
        })
        .max()
        .unwrap_or(40)
        .saturating_add(4)
        .clamp(48, 78);
    let height = u16::try_from(lines.len() + 3)
        .unwrap_or(u16::MAX)
        .min(frame.area().height.saturating_sub(2));
    let area = centered(frame.area(), u16::try_from(width).unwrap_or(78), height);
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(" Help ")
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(true));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // The close hint is pinned: help may be taller than the minimum 80x24
    // terminal, and clipping the only way out behind scrolling is a trap.
    let sections = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).split(inner);
    let max_scroll = lines.len().saturating_sub(usize::from(sections[0].height));
    state.help_scroll_max.set(max_scroll);
    let start = state.help_scroll.get().min(max_scroll);
    state.help_scroll.set(start);
    let visible: Vec<Line<'static>> = lines
        .into_iter()
        .skip(start)
        .take(usize::from(sections[0].height))
        .collect();
    frame.render_widget(
        Paragraph::new(visible).wrap(Wrap { trim: false }),
        sections[0],
    );
    let footer = if max_scroll == 0 {
        "Esc close".to_owned()
    } else {
        format!("Esc close · j/k scroll · {}/{}", start + 1, max_scroll + 1)
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(footer, theme.hint()))),
        sections[1],
    );
}

fn render_status(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    // Session identity lives at the right edge of the status row: it stays
    // visible at every width without competing with the navigation row for
    // space, and the left side is reserved for the transient message.
    let width = usize::from(area.width);
    let vault = truncate(state.vault_id.as_deref().unwrap_or("default"), 16);
    let session = if state.locked {
        format!("vault {vault} · locked · L lock")
    } else {
        format!("vault {vault} · L lock")
    };
    let session_style = if state.locked {
        theme.danger_style()
    } else {
        theme.hint()
    };
    let session_width = display_width(&session);
    let left_budget = width.saturating_sub(session_width + 1);
    let mut spans = Vec::new();
    if !state.status.is_empty() && left_budget > 0 {
        let (text, style) = if state.status_is_error {
            (format!("! {}", state.status), theme.danger_style())
        } else {
            (state.status.clone(), theme.success_style())
        };
        spans.push(Span::styled(truncate(&text, left_budget), style));
    }
    let used: usize = spans
        .iter()
        .map(|span| display_width(span.content.as_ref()))
        .sum();
    spans.push(Span::raw(
        " ".repeat(width.saturating_sub(used + session_width)),
    ));
    spans.push(Span::styled(session, session_style));
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_overlays(frame: &mut Frame, state: &AppState, theme: Theme, workspace: Rect) {
    // The run builder is a workspace overlay rather than a `Mode`: it stays
    // visible behind its own text/confirm dialogs so the command under
    // construction never disappears while an input dialog is open.
    if let Some(run) = &state.projects.run {
        projects::render_run(frame, state, theme, run);
    }
    match state.mode {
        Mode::ConfirmDialog => match &state.dialog {
            Some(Dialog::Multiline(dialog)) => render_multiline_dialog(frame, theme, dialog),
            Some(Dialog::Text(dialog)) => render_text_dialog(frame, theme, dialog),
            Some(Dialog::Confirm(dialog)) => {
                render_confirm_dialog(frame, theme, dialog, workspace);
            }
            Some(Dialog::ListPicker(picker)) => {
                let rows: Vec<String> =
                    picker.rows.iter().map(|(_, label)| label.clone()).collect();
                render_picker(frame, theme, &picker.title, &rows, picker.index);
            }
            Some(Dialog::NoteEditor(editor)) => {
                render_note_editor(frame, theme, editor);
            }
            Some(Dialog::TypePicker(picker)) => {
                let rows: Vec<String> =
                    crate::modules::credential::domain::CredentialFieldType::ALL
                        .iter()
                        .map(|kind| kind.legacy_wire_name().to_owned())
                        .collect();
                render_picker(frame, theme, "Field type", &rows, picker.index);
            }
            None => {}
        },
        Mode::Create => {
            if let Some(create) = &state.create {
                match create {
                    CreateFlow::FillForm(form) => render_create_form(frame, theme, form),
                }
            }
        }
        Mode::RevealView => {
            if let Some(reveal) = &state.reveal {
                render_reveal(frame, theme, reveal);
            }
        }
        Mode::Palette => {
            if let Some(palette) = &state.palette {
                let entries = palette_entries(state);
                let filtered = filter_palette(&entries, &palette.query);
                render_palette(frame, theme, &filtered, palette);
            }
        }
        Mode::Help => render_help(frame, state, theme),
        _ => {}
    }
}

/// Renders the generic multiline dialog. Masked documents render one mask
/// glyph per character so content never reaches the terminal buffer.
fn render_multiline_dialog(frame: &mut Frame, theme: Theme, dialog: &MultilineDialog) {
    let area = centered(
        frame.area(),
        frame.area().width.saturating_sub(8).min(80),
        frame.area().height.saturating_sub(4).min(24),
    );
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(cell(&dialog.title))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(true));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let rows = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(inner);
    // Same viewport model as the note editor: soft-wrap, keep the cursor
    // visible, and render only the visible window so a long pasted `.env`
    // never edits blind below the fold.
    let content_area = rows[0];
    dialog.editor.note_wrap_width(content_area.width);
    let visual_rows =
        super::note_editor::compute_visual_rows(dialog.editor.content(), content_area.width);
    dialog
        .editor
        .ensure_cursor_visible(&visual_rows, content_area.height);
    let scroll = dialog.editor.scroll_row();
    let height = usize::from(content_area.height);
    let mut lines: Vec<Line> = visual_rows
        .iter()
        .skip(scroll)
        .take(height)
        .map(|row| {
            let text = dialog.editor.row_text(row);
            if dialog.masked {
                Line::from("*".repeat(text.chars().count()))
            } else {
                Line::from(cell(text))
            }
        })
        .collect();
    if lines.is_empty() {
        lines.push(Line::from(""));
    }
    frame.render_widget(Paragraph::new(lines), content_area);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "Ctrl+S / Ctrl+Enter apply · Enter newline · Esc cancel",
            theme.hint(),
        ))),
        rows[1],
    );
}

fn render_create_form(frame: &mut Frame, theme: Theme, form: &super::state::CreateForm) {
    let height = u16::try_from(form.entries.len().saturating_add(7)).unwrap_or(u16::MAX);
    let area = centered(
        frame.area(),
        70,
        height.min(frame.area().height.saturating_sub(2)),
    );
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(cell(" New credential "))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(true));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines = Vec::with_capacity(form.entries.len() + 5);
    let name_style = if form.focus == super::state::CreateForm::NAME_ROW {
        theme.selection()
    } else {
        theme.body()
    };
    lines.push(Line::from(Span::styled(
        format!("Name*      : {}", cell(&form.name)),
        name_style,
    )));
    for (index, entry) in form.entries.iter().enumerate() {
        let required = if entry.required { "*" } else { " " };
        let shown = super::state::display_buffer(&entry.buffer, entry.sensitive);
        let style = if form.focus == index {
            theme.selection()
        } else {
            theme.body()
        };
        lines.push(Line::from(Span::styled(
            format!(
                "{}{}: {}",
                pad(&cell(&entry.label), 10),
                required,
                cell(&shown)
            ),
            style,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Tab/↓ next · Shift-Tab/↑ prev · Enter submit (on last row) · Esc cancel",
        theme.hint(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn render_reveal(frame: &mut Frame, theme: Theme, reveal: &super::state::RevealState) {
    let body = reveal.body.expose_secret();
    let body_lines: Vec<&str> = body.lines().collect();
    let wanted = u16::try_from(body_lines.len().saturating_add(5)).unwrap_or(u16::MAX);
    let area = centered(
        frame.area(),
        70,
        wanted.min(frame.area().height.saturating_sub(2)),
    );
    frame.render_widget(Clear, area);
    let block = Block::default()
        .title(truncate(
            &format!(" Revealed: {} ", cell(&reveal.title)),
            usize::from(area.width.saturating_sub(2)),
        ))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(theme.danger));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let visible = usize::from(inner.height.saturating_sub(2)).max(1);
    reveal
        .visible
        .set(u16::try_from(visible).unwrap_or(u16::MAX));
    let start = usize::from(reveal.scroll).min(body_lines.len().saturating_sub(visible));
    let end = (start + visible).min(body_lines.len());
    let mut lines: Vec<Line> = body_lines[start..end]
        .iter()
        .map(|line| Line::from(cell(line)))
        .collect();
    lines.push(Line::from(""));
    let range = if body_lines.len() > visible {
        format!("Lines {}-{} of {} · ", start + 1, end, body_lines.len())
    } else {
        String::new()
    };
    lines.push(Line::from(Span::styled(
        format!("{range}Visible on screen. Esc clears · c copy · j/k scroll."),
        theme.danger_style(),
    )));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Whether an applied search filter narrows the credential list while the
/// list itself owns the keyboard.
fn search_filter_applied(state: &AppState) -> bool {
    !state.query.is_empty()
        && state.mode == Mode::Normal
        && state.org.view == View::Credentials
        && state.org.pane == Pane::List
}

/// Picks the richest hint that fits `width`, falling back to the compact
/// variant so a key token is never cut in half by the terminal edge.
fn fit_keymap_hint(state: &AppState, width: usize) -> &'static str {
    let full = keymap_hint(state);
    if display_width(full) <= width {
        return full;
    }
    let compact = compact_keymap_hint(state);
    if display_width(compact) <= width {
        return compact;
    }
    minimal_keymap_hint(state)
}

/// Whether Tab currently cycles focus between panes in this view.
fn tab_switches_panes(state: &AppState) -> bool {
    state.mode == Mode::Normal && matches!(state.org.view, View::Projects | View::Notes)
}

/// Last-resort hint for terminals narrower than the compact key map.
fn minimal_keymap_hint(state: &AppState) -> &'static str {
    if search_filter_applied(state) {
        return "Esc clear filter";
    }
    match state.mode {
        Mode::Normal if tab_switches_panes(state) => "Tab pane · ? help · Esc back · q quit",
        Mode::Palette => "Up/Down · Enter · Esc",
        Mode::Search => "Enter apply · Esc clear",
        Mode::RevealView => "Esc clear · c copy",
        Mode::Help => "Esc close",
        Mode::ConfirmDialog => "y confirm · Esc cancel",
        // Details at minimum width must still advertise the metadata
        // scroll, or the wrapped remainder is undiscoverable there.
        Mode::Details => "Ctrl+J/K meta · Esc back",
        _ => "? help · Esc back · q quit",
    }
}

fn keymap_hint(state: &AppState) -> &'static str {
    if search_filter_applied(state) {
        return "Esc clear filter · / edit filter · j/k move · Enter details · : palette · ? help";
    }
    // An open dialog owns the keyboard: its hint must beat the run builder's,
    // or the builder instructions stay on screen over the confirmation that
    // replaced them.
    if state.mode == Mode::ConfirmDialog {
        return match state.dialog {
            Some(Dialog::Confirm(_)) => "j/k scroll · y confirm · Enter run · Esc cancel",
            Some(Dialog::Text(_)) => "type value · Enter submit · Esc cancel",
            Some(Dialog::Multiline(_)) => "Ctrl+S apply · Enter newline · Esc cancel",
            Some(Dialog::NoteEditor(_)) => "Ctrl+S save · Ctrl+P preview · Esc cancel",
            Some(Dialog::ListPicker(_) | Dialog::TypePicker(_)) => {
                "j/k move · Enter select · Esc cancel"
            }
            None => "Esc cancel",
        };
    }
    if state.projects.run.is_some() {
        return "j/k row · Enter edit · a arg · w wd · v envs · t timeout · o capture · r run · x pop arg · Esc close";
    }
    if matches!(
        state.org.view,
        View::CredentialsDashboard | View::ProjectsDashboard
    ) && state.mode == Mode::Normal
    {
        return "j/k scroll · g/G ends · Tab other dashboard · R refresh · 7 dashboard · Esc back · q quit · ? help";
    }
    if state.org.view == View::Projects && state.mode == Mode::Normal {
        return "Tab pane · j/k move · n new · e edit · m rename · d dup · D del · i import · c compare · v validate · h history · s default · x run · / filter · 4 usage · P back";
    }
    if state.org.view == View::Usage && state.mode == Mode::Normal {
        return "Tab list · j/k move · Enter detail · p/e/s filters · c clear · R refresh · 4 back · Esc back";
    }
    if state.org.view == View::Security && state.mode == Mode::Normal {
        return "j/k scroll · R refresh · v verify integrity · V verify key · c passphrase · p copy key · s share key · : palette · Esc back · q quit · ? help";
    }
    if state.org.view == View::Credentials
        && state.org.pane == Pane::Tree
        && state.mode == Mode::Normal
    {
        return "j/k move · l/h expand · Enter filter · F folder · E descr · B move · X del · n new · : palette · ? help";
    }
    if state.org.view == View::Notes && state.mode == Mode::Normal {
        return "Tab pane · j/k move · n new · e edit · r reveal · c copy · p pin · D del · N back · ? help";
    }
    if state.org.view == View::Tags && state.mode == Mode::Normal {
        return "j/k move · g/G ends · Enter filter · n new · m rename · D remove · a match · T filter · Esc back · ? help";
    }
    match state.mode {
        Mode::Normal => {
            "j/k move · g/G first/last · Enter details · Tab focus · / search · : palette · n new · m rename · d dup · D del · [/] pages · R refresh · L lock · q quit · ? help"
        }
        Mode::Details => {
            "j/k fields · Ctrl+J/K metadata · g/G first/last · e edit · x clear · a add · l relabel · r reveal · c copy · m rename · i descr · : palette · [/] pages · Esc back"
        }
        Mode::Search => "type to filter · Enter apply · Esc clear",
        Mode::Create => "Enter select/submit · Tab next · Esc cancel",
        Mode::ConfirmDialog => match state.dialog {
            Some(Dialog::Confirm(_)) => "y confirm · Esc cancel",
            Some(Dialog::Text(_)) => "type value · Enter submit · Esc cancel",
            Some(Dialog::Multiline(_)) => "Ctrl+S apply · Enter newline · Esc cancel",
            Some(Dialog::NoteEditor(_)) => "Ctrl+S save · Ctrl+P preview · Esc cancel",
            Some(Dialog::ListPicker(_) | Dialog::TypePicker(_)) => {
                "j/k move · Enter select · Esc cancel"
            }
            None => "Esc cancel",
        },
        Mode::RevealView => "Esc clear · c copy",
        Mode::Palette => "type to filter · Up/Down move · Enter run · Esc close",
        Mode::Help => "Esc close",
    }
}

fn compact_keymap_hint(state: &AppState) -> &'static str {
    if search_filter_applied(state) {
        return "Esc clear filter · / edit · j/k move · ? help";
    }
    if state.mode == Mode::ConfirmDialog {
        return match state.dialog {
            Some(Dialog::Confirm(_)) => "j/k scroll · y/Enter confirm · Esc cancel",
            _ => "Enter submit · Esc cancel",
        };
    }
    if state.projects.run.is_some() {
        return "j/k row · Enter edit · a arg · w wd · r run · Esc close";
    }
    if matches!(
        state.org.view,
        View::CredentialsDashboard | View::ProjectsDashboard
    ) && state.mode == Mode::Normal
    {
        return "j/k scroll · Tab switch · R refresh · Esc back · q quit";
    }
    if state.org.view == View::Projects && state.mode == Mode::Normal {
        // Narrow terminals keep the pane switch and primary actions; keys
        // that a wider footer already covers are dropped first.
        return "Tab pane · j/k move · n new · x run · Esc back";
    }
    if state.org.view == View::Usage && state.mode == Mode::Normal {
        return "j/k move · Enter detail · p/e/s filter · R refresh · Esc back";
    }
    if state.org.view == View::Security && state.mode == Mode::Normal {
        return "j/k scroll · R refresh · v/V verify · c/p/s key ops · : palette · Esc back";
    }
    if state.org.view == View::Credentials
        && state.org.pane == Pane::Tree
        && state.mode == Mode::Normal
    {
        return "j/k move · l/h expand · Enter filter · F/E/B/X folder · : palette";
    }
    if state.org.view == View::Notes && state.mode == Mode::Normal {
        return "Tab pane · j/k move · n new · e edit · r reveal · D del · N back";
    }
    if state.org.view == View::Tags && state.mode == Mode::Normal {
        return "j/k move · Enter filter · n new · m rename · D remove · Esc back";
    }
    match state.mode {
        Mode::Normal => {
            "j/k move · g/G ends · Enter · / search · : palette · D del · q quit · ? help"
        }
        Mode::Details => {
            "j/k fields · Ctrl+J/K meta · e edit · x clear · r reveal · c copy · : palette · Esc back"
        }
        Mode::Search => "type to filter · Enter apply · Esc clear",
        Mode::Create => "Enter select/submit · Esc cancel",
        Mode::ConfirmDialog => match state.dialog {
            Some(Dialog::Confirm(_)) => "y confirm · Esc cancel",
            Some(Dialog::Text(_)) => "Enter submit · Esc cancel",
            _ => "Enter select · Esc cancel",
        },
        Mode::RevealView => "Esc clear · c copy",
        Mode::Palette => "type to filter · Up/Down move · Enter run · Esc close",
        Mode::Help => "Esc close",
    }
}

/// Renders the folder tree sidebar with expand/collapse markers.
fn render_tree(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let focused = state.mode == Mode::Normal && state.org.pane == Pane::Tree;
    let filter = if state.org.unfiled_only {
        " · unfiled".to_owned()
    } else if let Some((_, label)) = &state.org.folder_filter {
        format!(" · filter: {label}")
    } else {
        String::new()
    };
    let title = format!(" Folders{filter} ");
    let block = Block::default()
        .title(cell(&truncate(
            &format!("{}{}", focus_prefix(focused), title.trim_start()),
            usize::from(area.width.saturating_sub(2)),
        )))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if state.org.tree_rows.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "No folders yet. Use the palette (:) to create one.",
                theme.hint(),
            )),
            inner,
        );
        return;
    }
    let glyphs = theme.glyphs();
    let width = usize::from(inner.width);
    let height = usize::from(inner.height);
    let start = window_start(state.org.tree_rows.len(), state.org.tree_selected, height);
    let lines: Vec<Line> = state
        .org
        .tree_rows
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, row)| {
            let marker = if row.has_children {
                if row.expanded {
                    glyphs.expanded
                } else {
                    glyphs.collapsed
                }
            } else {
                glyphs.idle
            };
            let indent = "  ".repeat(row.depth.min(8));
            let text = format!("{indent}{marker}{} ({})", row.name, row.credential_count);
            let style = if index == state.org.tree_selected && focused {
                theme.selection()
            } else if index == state.org.tree_selected {
                theme.heading()
            } else {
                Style::default()
            };
            Line::from(Span::styled(cell(&truncate(&text, width)), style))
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Renders the secure-note list pane.
fn render_note_list(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let focused = state.mode == Mode::Normal && state.org.pane != Pane::Details;
    let filter = state
        .org
        .note_credential_filter
        .as_ref()
        .map_or(String::new(), |(_, name)| format!(" · credential: {name}"));
    let count = if state.org.notes_total > 0 {
        format!(
            " · showing {} of {}",
            state.org.notes.len(),
            state.org.notes_total
        )
    } else {
        String::new()
    };
    let title = format!(" Secure notes{count}{filter} ");
    let block = Block::default()
        .title(cell(&truncate(
            &format!("{}{}", focus_prefix(focused), title.trim_start()),
            usize::from(area.width.saturating_sub(2)),
        )))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if state.org.notes.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "No secure notes. Use the palette (:) to create one.",
                theme.hint(),
            )),
            inner,
        );
        return;
    }
    let glyphs = theme.glyphs();
    let width = usize::from(inner.width);
    let height = usize::from(inner.height);
    let start = window_start(state.org.notes.len(), state.org.note_selected, height);
    let lines: Vec<Line> = state
        .org
        .notes
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, note)| {
            let pin = if note.pinned { glyphs.pin } else { "" };
            let sensitive = if note.sensitivity == "sensitive" {
                glyphs.sensitive
            } else {
                ""
            };
            let attached = if note.credential_id.is_some() {
                glyphs.linked
            } else {
                ""
            };
            let text = format!("{pin}{sensitive}{attached}{}", note.title);
            let style = if index == state.org.note_selected {
                theme.selection()
            } else {
                theme.body()
            };
            Line::from(vec![
                Span::styled(
                    if index == state.org.note_selected {
                        glyphs.selected
                    } else {
                        glyphs.idle
                    },
                    theme.title(),
                ),
                Span::styled(cell(&truncate(&text, width.saturating_sub(2))), style),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Renders note metadata in the details pane; content is never rendered
/// here — only the reveal overlay may show plaintext.
fn render_note_details(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let focused = state.org.view == View::Notes && state.org.pane == Pane::Details;
    let block = Block::default()
        .title(cell(&format!("{}Note details ", focus_prefix(focused))))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(focused));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(note) = state.org.selected_note() else {
        frame.render_widget(
            Paragraph::new(Span::styled("No note selected.", theme.hint())),
            inner,
        );
        return;
    };
    let width = usize::from(inner.width);
    let mut lines = vec![
        Line::from(Span::styled(
            cell(&truncate(&format!("Title: {}", note.title), width)),
            theme.heading(),
        )),
        Line::from(cell(&truncate(&format!("Format: {}", note.format), width))),
        Line::from(cell(&truncate(
            &format!("Sensitivity: {}", note.sensitivity),
            width,
        ))),
        Line::from(cell(&format!(
            "Pinned: {}",
            if note.pinned { "yes" } else { "no" }
        ))),
        Line::from(cell(&format!("Revision: {}", note.revision))),
        Line::from(cell(&truncate(
            &format!(
                "Credential: {}",
                note.credential_id.as_deref().unwrap_or("standalone")
            ),
            width,
        ))),
        Line::from(cell(&truncate(
            &format!(
                "Tags: {}",
                if note.tags.is_empty() {
                    "none".to_owned()
                } else {
                    note.tags.join(", ")
                }
            ),
            width,
        ))),
        Line::from(""),
        Line::from(Span::styled(
            "Content is masked. Press 'r' for authorized reveal, 'e' to edit, 'c' to copy.",
            theme.hint(),
        )),
    ];
    lines.truncate(inner.height as usize);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Renders the multiline note editor overlay. Content shown here was either
/// typed locally or explicitly authorized for editing. The editor soft-wraps
/// at grapheme boundaries, positions the real terminal cursor, and highlights
/// the active selection. A Markdown preview mode renders the same buffer as
/// conservative styled terminal text — presentation only, no execution, no
/// resource loading, no external parser.
fn render_note_editor(frame: &mut Frame, theme: Theme, editor: &super::state::NoteEditor) {
    let full = frame.area();
    let area = centered(
        full,
        full.width.saturating_sub(6).max(30),
        full.height.saturating_sub(4).max(8),
    );
    frame.render_widget(Clear, area);
    let dirty = if editor.has_unsaved_changes() {
        format!(" {}", theme.glyphs().dirty)
    } else {
        String::new()
    };
    let mode = if editor.is_preview() {
        "preview"
    } else {
        "edit"
    };
    let title = format!(
        " {}{} · {} · {} ",
        editor.title,
        dirty,
        editor.format().wire(),
        mode
    );
    let block = Block::default()
        .title(cell(&truncate(
            &title,
            usize::from(area.width.saturating_sub(2)),
        )))
        .border_set(border_set(theme))
        .borders(Borders::ALL)
        .border_style(theme.border(true));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.height < 2 {
        return;
    }
    let (hint_lines, hint_rows) = note_editor_hint(editor, theme, usize::from(inner.width));
    let hint_rows = hint_rows.min(inner.height.saturating_sub(1).max(1));
    let regions =
        Layout::vertical([Constraint::Min(1), Constraint::Length(hint_rows)]).split(inner);
    let content_area = regions[0];
    let hint_area = regions[1];

    if editor.is_preview() {
        render_markdown_preview(frame, theme, editor, content_area);
    } else {
        render_editor_surface(frame, theme, editor, content_area);
    }

    frame.render_widget(
        Paragraph::new(hint_lines).wrap(Wrap { trim: true }),
        hint_area,
    );
}

/// Rows one hint needs at `width` when it must wrap instead of being cut.
fn wrapped_rows(text: &str, width: usize) -> u16 {
    if width == 0 {
        return 1;
    }
    u16::try_from(display_width(text).div_ceil(width))
        .unwrap_or(1)
        .max(1)
}

/// Picks the richest note-editor hint that fits `width`, mirroring the
/// keymap hint tiers: the full command set, then shorter labels down to the
/// 80-column minimum. Returns the lines and the rows they occupy.
fn note_editor_hint(
    editor: &super::state::NoteEditor,
    theme: Theme,
    width: usize,
) -> (Vec<Line<'static>>, u16) {
    if editor.discard_armed() {
        // The destructive wording is never shortened: it wraps onto a
        // second row instead of being clipped.
        let first = "Unsaved changes — press Esc again to discard;";
        let second = "any other key keeps editing.";
        return (
            vec![
                Line::from(Span::styled(first, theme.danger_style())),
                Line::from(Span::styled(second, theme.danger_style())),
            ],
            wrapped_rows(first, width) + wrapped_rows(second, width),
        );
    }
    let candidates: &[&'static str] = if editor.is_preview() {
        &[
            "Ctrl+P back to edit · j/k/PgUp/PgDn scroll · Ctrl+S save · Esc cancel",
            "Ctrl+P edit · j/k scroll · Ctrl+S save · Esc cancel",
            "Ctrl+P edit · Ctrl+S save · Esc cancel",
        ]
    } else {
        &[
            "Ctrl+S save · Esc cancel · Ctrl+Z/Y undo/redo · Ctrl+T format · Ctrl+P preview",
            "Ctrl+S save · Esc cancel · Ctrl+T format · Ctrl+P preview",
            "Ctrl+S save · Esc cancel · Ctrl+P preview",
            "Ctrl+S save · Esc cancel",
        ]
    };
    let base = candidates
        .iter()
        .copied()
        .find(|candidate| display_width(candidate) <= width)
        .unwrap_or_else(|| candidates.last().copied().unwrap_or(""));
    if !editor.is_preview() {
        let (line, column) = editor.editor.logical_cursor_position();
        let cursor = format!("  Ln {}, Col {}", line + 1, column + 1);
        if display_width(base) + display_width(&cursor) <= width {
            return (
                vec![Line::from(vec![
                    Span::styled(base, theme.hint()),
                    Span::styled(cursor, theme.title()),
                ])],
                1,
            );
        }
    }
    let rows = wrapped_rows(base, width);
    (vec![Line::from(Span::styled(base, theme.hint()))], rows)
}

/// Renders the editable surface: soft-wrapped rows with selection highlight
/// and the real terminal cursor at the grapheme-accurate position.
fn render_editor_surface(
    frame: &mut Frame,
    theme: Theme,
    editor: &super::state::NoteEditor,
    area: Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let wrap_width = area.width;
    editor.editor.note_wrap_width(wrap_width);
    let rows = super::note_editor::compute_visual_rows(editor.editor.content(), wrap_width);
    editor.editor.ensure_cursor_visible(&rows, area.height);
    let scroll = editor.editor.scroll_row();
    let height = usize::from(area.height);
    let selection = editor.editor.selection_range();
    let selection_style = Style::default().add_modifier(Modifier::REVERSED);
    let base_style = theme.body();

    let mut lines: Vec<Line> = Vec::with_capacity(height);
    for row in rows.iter().skip(scroll).take(height) {
        let row_text = editor.editor.row_text(row);
        let mut spans: Vec<Span> = Vec::new();
        for (relative, grapheme) in
            unicode_segmentation::UnicodeSegmentation::grapheme_indices(row_text, true)
        {
            let absolute = row.start + relative;
            let grapheme_end = absolute + grapheme.len();
            let selected = selection
                .is_some_and(|(sel_start, sel_end)| absolute < sel_end && grapheme_end > sel_start);
            spans.push(Span::styled(
                super::note_editor::display_grapheme(grapheme),
                if selected {
                    selection_style
                } else {
                    base_style
                },
            ));
        }
        // A selection covering the row's trailing newline is shown as a
        // reversed blank cell so the line break itself is visibly selected.
        // Only the final visual row of a logical line ends at the newline
        // byte; continuation rows end at an ordinary wrap point.
        let ends_at_newline = editor.editor.content().as_bytes().get(row.end) == Some(&b'\n');
        if ends_at_newline
            && selection
                .is_some_and(|(sel_start, sel_end)| row.end >= sel_start && row.end < sel_end)
        {
            spans.push(Span::styled(" ", selection_style));
        }
        lines.push(Line::from(spans));
    }
    frame.render_widget(Paragraph::new(lines), area);

    let position = editor.editor.visual_position(&rows);
    if position.row >= scroll && position.row < scroll + height {
        let column = position
            .column
            .min(usize::from(area.width.saturating_sub(1)));
        let x = area
            .x
            .saturating_add(u16::try_from(column).unwrap_or(area.width));
        let y = area
            .y
            .saturating_add(u16::try_from(position.row - scroll).unwrap_or(area.height));
        if x < area.x + area.width && y < area.y + area.height {
            frame.set_cursor_position((x, y));
        }
    }
}

/// Conservative hand-rolled terminal Markdown renderer. Supports ATX
/// headings, fenced code blocks, inline code spans, bold/italic emphasis,
/// unordered/ordered list indentation, and blockquotes. Everything else —
/// including links, images, HTML, and any control syntax — renders as plain
/// inert text. No external crate, no execution, no network or file access:
/// the output is styled terminal text of the already-visible buffer only.
fn render_markdown_preview(
    frame: &mut Frame,
    theme: Theme,
    editor: &super::state::NoteEditor,
    area: Rect,
) {
    use crate::presentation::terminal::sanitize_control_text;

    if area.width == 0 || area.height == 0 {
        return;
    }
    // sanitize_control_text escapes control bytes (tab/CR included) so the
    // preview can never emit terminal-active sequences even for content that
    // predates the editor's input sanitization. The copy is zeroized on drop.
    let sanitized = zeroize::Zeroizing::new(sanitize_control_text(editor.editor.content()));
    let logical = markdown_lines(&sanitized, theme);

    let width = usize::from(area.width);
    let height = usize::from(area.height);
    // Count hard-wrapped rows for the clamp first, then collect only the
    // viewport window: large notes never allocate rows for the whole
    // document. Spans borrow the sanitized buffer — no further copies.
    let total_rows: usize = logical
        .iter()
        .map(|line| line.width().div_ceil(width).max(1))
        .sum();
    editor.clamp_preview_scroll(total_rows, height);
    let scroll = editor.preview_scroll();
    let mut row_index = 0usize;
    let mut visible: Vec<Line> = Vec::new();
    'lines: for line in &logical {
        let mut column = 0usize;
        let mut current: Vec<Span> = Vec::new();
        for grapheme in line.styled_graphemes(Style::default()) {
            let glyph_width = super::note_editor::grapheme_display_width(grapheme.symbol);
            if column > 0 && column + glyph_width > width {
                if row_index >= scroll {
                    visible.push(Line::from(std::mem::take(&mut current)));
                    if visible.len() >= height {
                        break 'lines;
                    }
                } else {
                    current.clear();
                }
                row_index += 1;
                column = 0;
            }
            current.push(Span::styled(grapheme.symbol, grapheme.style));
            column += glyph_width;
        }
        if row_index >= scroll {
            visible.push(Line::from(std::mem::take(&mut current)));
            if visible.len() >= height {
                break 'lines;
            }
        }
        row_index += 1;
    }
    frame.render_widget(Paragraph::new(visible), area);
}

/// Builds styled logical lines for the Markdown preview.
fn markdown_lines(source: &str, theme: Theme) -> Vec<Line<'_>> {
    let base = theme.body();
    let code_style = theme.title();
    let glyphs = theme.glyphs();
    let mut lines = Vec::new();
    let mut in_fence = false;
    for raw in source.lines() {
        if raw.trim_start().starts_with("```") || raw.trim_start().starts_with("~~~") {
            in_fence = !in_fence;
            lines.push(Line::from(Span::styled(raw, theme.hint())));
            continue;
        }
        if in_fence {
            lines.push(Line::from(Span::styled(raw, code_style)));
            continue;
        }
        let trimmed = raw.trim_start();
        let indent = &raw[..raw.len() - trimmed.len()];
        if let Some(level) = heading_level(trimmed) {
            let content = trimmed[level..].trim_start();
            let mut spans = vec![Span::styled(indent, base)];
            spans.extend(parse_inline(content, theme.title(), theme));
            lines.push(Line::from(spans));
            continue;
        }
        if let Some((marker, content)) = list_marker(trimmed) {
            let mut spans = vec![
                Span::styled(indent, base),
                Span::styled(marker, theme.title()),
                Span::styled(" ", base),
            ];
            spans.extend(parse_inline(content, base, theme));
            lines.push(Line::from(spans));
            continue;
        }
        if let Some(content) = trimmed.strip_prefix("> ") {
            let mut spans = vec![
                Span::styled(indent, base),
                Span::styled(glyphs.quote, theme.hint()),
            ];
            spans.extend(parse_inline(
                content,
                theme.hint().add_modifier(Modifier::ITALIC),
                theme,
            ));
            lines.push(Line::from(spans));
            continue;
        }
        lines.push(Line::from(parse_inline(raw, base, theme)));
    }
    lines
}

/// ATX heading level (1-6) when the line opens with `#`…`######` plus space.
fn heading_level(trimmed: &str) -> Option<usize> {
    let hashes = trimmed.bytes().take_while(|byte| *byte == b'#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        Some(hashes)
    } else {
        None
    }
}

/// List marker slice (`-`, `*`, `+`, or `1.`-style) with the remaining content.
fn list_marker(trimmed: &str) -> Option<(&str, &str)> {
    for marker in ["- ", "* ", "+ "] {
        if trimmed.starts_with(marker) {
            return Some((&trimmed[..1], &trimmed[2..]));
        }
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && trimmed[digits..].starts_with(". ") {
        return Some((&trimmed[..=digits], &trimmed[digits + 2..]));
    }
    None
}

/// Inline emphasis/code parsing. Non-nesting, conservative: unmatched
/// markers render literally. Code spans win over emphasis inside them.
fn parse_inline(text: &str, base: Style, theme: Theme) -> Vec<Span<'_>> {
    let code_style = theme.title();
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some(tick) = rest.find('`') else {
            spans.extend(parse_emphasis(rest, base));
            break;
        };
        if tick > 0 {
            spans.extend(parse_emphasis(&rest[..tick], base));
        }
        rest = &rest[tick + 1..];
        if let Some(close) = rest.find('`') {
            spans.push(Span::styled(&rest[..close], code_style));
            rest = &rest[close + 1..];
        } else {
            spans.push(Span::styled("`", base));
            spans.extend(parse_emphasis(rest, base));
            break;
        }
    }
    spans
}

/// Bold (`**`) and italic (`*`) emphasis within one non-code segment.
fn parse_emphasis(text: &str, base: Style) -> Vec<Span<'_>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(open) = rest.find("**") {
            if open > 0 {
                spans.extend(parse_italic(&rest[..open], base));
            }
            let after = &rest[open + 2..];
            if let Some(close) = after.find("**") {
                spans.push(Span::styled(
                    &after[..close],
                    base.add_modifier(Modifier::BOLD),
                ));
                rest = &after[close + 2..];
                continue;
            }
            spans.push(Span::styled("**", base));
            rest = after;
            continue;
        }
        spans.extend(parse_italic(rest, base));
        break;
    }
    spans
}

/// Single-star italic emphasis; double-star sequences are left for the bold
/// pass and render literally here when unmatched.
fn parse_italic(text: &str, base: Style) -> Vec<Span<'_>> {
    let mut spans = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some(open) = rest.find('*') else {
            spans.push(Span::styled(rest, base));
            break;
        };
        if rest[open..].starts_with("**") {
            if open > 0 {
                spans.push(Span::styled(&rest[..open], base));
            }
            spans.push(Span::styled("**", base));
            rest = &rest[open + 2..];
            continue;
        }
        if open > 0 {
            spans.push(Span::styled(&rest[..open], base));
        }
        let after = &rest[open + 1..];
        match after.find('*') {
            Some(close) if close > 0 => {
                spans.push(Span::styled(
                    &after[..close],
                    base.add_modifier(Modifier::ITALIC),
                ));
                rest = &after[close + 1..];
            }
            _ => {
                spans.push(Span::styled("*", base));
                rest = after;
            }
        }
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::{
        compact_keymap_hint, fit_keymap_hint, keymap_hint, render_details, wrap_metadata_line,
    };
    use crate::modules::credential::domain::{
        CredentialDetails, CredentialId, TemplateId, VaultId,
    };
    use crate::modules::note::NoteMetadata;
    use crate::presentation::tui::components::display_width;
    use crate::presentation::tui::state::{
        AppState, ConfirmAction, ConfirmDialog, Dialog, Mode, NoteEditor, View,
    };
    use crate::presentation::tui::theme::{Theme, ThemeId};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::widgets::Paragraph;

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn note_editor_state(editor: NoteEditor) -> AppState {
        let mut state = AppState::new(None);
        state.mode = Mode::ConfirmDialog;
        state.dialog = Some(Dialog::NoteEditor(Box::new(editor)));
        state
    }

    #[test]
    fn hints_degrade_to_compact_without_cutting_keys() {
        let state = AppState::new(None);
        let full = keymap_hint(&state);
        let compact = compact_keymap_hint(&state);
        assert_eq!(fit_keymap_hint(&state, 200), full);
        assert_eq!(fit_keymap_hint(&state, 80), compact);
        assert!(
            display_width(compact) <= 80,
            "compact hint must fit the 80x24 minimum, got {} cells",
            display_width(compact)
        );
    }

    #[test]
    fn compact_hints_keep_pane_switch_and_confirmation_actions() {
        let mut state = AppState::new(None);
        state.org.view = View::Projects;
        for width in [56usize, 40] {
            let hint = fit_keymap_hint(&state, width);
            assert!(
                hint.contains("Tab pane"),
                "{width}-column Projects hint must keep the pane switch, got: {hint}"
            );
        }

        state.mode = Mode::ConfirmDialog;
        state.dialog = Some(Dialog::Confirm(ConfirmDialog {
            title: "Remove project".to_owned(),
            lines: vec!["Project: platform".to_owned()],
            action: ConfirmAction::RemoveProject,
            scroll: std::cell::Cell::new(0),
            return_mode: Mode::Normal,
        }));
        let hint = fit_keymap_hint(&state, 56);
        assert!(
            hint.contains("confirm") && hint.contains("cancel"),
            "the confirmation hint must keep both actions, got: {hint}"
        );
    }

    #[test]
    fn applied_search_keeps_the_clear_filter_hint_visible() {
        let mut state = AppState::new(None);
        state.query = "alpha".to_owned();
        let hint = fit_keymap_hint(&state, 80);
        assert!(
            hint.contains("Esc clear filter"),
            "the 80-column hint must advertise the way out, got: {hint}"
        );
    }

    #[test]
    fn note_editor_shortcuts_are_not_truncated_at_80x24() {
        let theme = Theme::resolve(ThemeId::default_platform(), false, false);
        let editor =
            NoteEditor::for_create("Note".to_owned(), "draft".to_owned(), None, Mode::Normal);
        let state = note_editor_state(editor);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
        terminal
            .draw(|frame| super::render(frame, &state, theme))
            .expect("draw note editor");
        let text = buffer_text(&terminal);
        for token in ["Ctrl+S save", "Esc cancel", "Ctrl+P preview", "Ln 1, Col 1"] {
            assert!(
                text.contains(token),
                "80x24 must keep {token:?} readable, got: {text}"
            );
        }
    }

    #[test]
    fn note_editor_discard_warning_is_never_truncated_at_80x24() {
        let theme = Theme::resolve(ThemeId::default_platform(), false, false);
        let mut editor =
            NoteEditor::for_create("Note".to_owned(), "draft".to_owned(), None, Mode::Normal);
        editor.arm_discard();
        let state = note_editor_state(editor);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).expect("test terminal");
        terminal
            .draw(|frame| super::render(frame, &state, theme))
            .expect("draw note editor");
        let text = buffer_text(&terminal);
        for segment in [
            "Unsaved changes",
            "press Esc again to discard;",
            "any other key keeps editing.",
        ] {
            assert!(
                text.contains(segment),
                "the discard warning must stay complete, missing {segment:?} in: {text}"
            );
        }
    }

    /// A credential whose 170-character description used to be clipped to
    /// one ellipsis row at every size. Head and tail markers make the
    /// wrapped remainder directly observable in the rendered buffer.
    fn long_description_details() -> (CredentialDetails, String, String) {
        let head = "DESC-HEAD-".to_owned();
        let tail = "-DESC-TAIL".to_owned();
        let filler = "x".repeat(170 - head.len() - tail.len());
        let description = format!("{head}{filler}{tail}");
        assert_eq!(description.chars().count(), 170);
        let details = CredentialDetails {
            id: CredentialId::new("id_alpha").unwrap(),
            vault_id: VaultId::new("vault_1").unwrap(),
            name: "alpha".to_owned(),
            description: Some(description),
            template_id: TemplateId::new("login").unwrap(),
            template_version: 1,
            fields: Vec::new(),
            tags: Vec::new(),
            folder_id: None,
            tag_ids: Vec::new(),
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            expires_at: None,
            rotation_interval_days: None,
            last_rotated_at: None,
            last_verified_at: None,
            revision: 2,
            deleted_at: None,
            favorite: false,
            production_sensitive: false,
        };
        (details, head, tail)
    }

    fn details_state(details: CredentialDetails) -> AppState {
        let mut state = AppState::new(None);
        state.credentials = Vec::new();
        state.details = Some(details);
        state.mode = Mode::Details;
        state
    }

    fn render_text(state: &AppState, width: u16, height: u16) -> String {
        let theme = Theme::resolve(ThemeId::default_platform(), false, false);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");
        terminal
            .draw(|frame| super::render(frame, state, theme))
            .expect("draw details");
        buffer_text(&terminal)
    }

    #[test]
    fn long_description_wraps_fully_at_100x24() {
        let (details, head, tail) = long_description_details();
        let state = details_state(details);
        let text = render_text(&state, 100, 24);
        assert!(
            text.contains(&head),
            "description head must render at 100x24:\n{text}"
        );
        assert!(
            text.contains(&tail),
            "description tail must wrap into view at 100x24:\n{text}"
        );
        assert!(
            text.contains("2024-01-02T00:00:00Z"),
            "Updated date must render at 100x24:\n{text}"
        );
        assert!(
            !text.contains("..."),
            "metadata must not be ellipsized at 100x24:\n{text}"
        );
    }

    #[test]
    fn long_description_wraps_fully_at_80x24() {
        let (details, head, tail) = long_description_details();
        let state = details_state(details);
        let text = render_text(&state, 80, 24);
        assert!(
            text.contains(&head),
            "description head must render at 80x24:\n{text}"
        );
        assert!(
            text.contains(&tail),
            "description tail must wrap into view at 80x24:\n{text}"
        );
        assert!(
            text.contains("2024-01-02T00:00:00Z"),
            "Updated date must render at 80x24:\n{text}"
        );
    }

    #[test]
    fn metadata_scrolls_into_reach_at_56x12() {
        let (details, head, tail) = long_description_details();
        let state = details_state(details);
        // First frame clamps and records the maximum offset for 56x12. The
        // header leads with Name and the wrapped description; the date row
        // starts below the fold and becomes reachable by scrolling.
        let first = render_text(&state, 56, 12);
        assert!(
            first.contains(&head),
            "description head must render first at 56x12:\n{first}"
        );
        assert!(
            !first.contains("2024-01-01T00:00:00Z"),
            "date row starts below the fold at 56x12:\n{first}"
        );
        // Scroll the metadata to its last useful row; the description tail
        // and the Updated date must become reachable without touching the
        // field table (which stays masked/empty here).
        state.scroll_details_meta_by(100);
        let scrolled = render_text(&state, 56, 12);
        // The wrap hard-breaks the 170-char word mid-row, so the visible
        // fragment is the tail's suffix after the break point.
        let tail_fragment = &tail[tail.len() - 8..];
        assert!(
            scrolled.contains(tail_fragment),
            "description tail fragment must be reachable by scrolling metadata at 56x12:\n{scrolled}"
        );
        assert!(
            scrolled.contains("2024-01-02T00:00:00Z"),
            "Updated date must be reachable by scrolling metadata at 56x12:\n{scrolled}"
        );
        assert!(
            scrolled.contains("Ctrl+J/K"),
            "the metadata scroll keys must stay visible at 56x12:\n{scrolled}"
        );
    }

    #[test]
    fn wrap_metadata_line_keeps_every_character_and_respects_width() {
        let long_word = "a".repeat(170);
        let rows = wrap_metadata_line(&format!("Description: {long_word}"), 40);
        let joined: String = rows
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .concat();
        assert_eq!(joined.replace(' ', ""), format!("Description:{long_word}"));
        for line in &rows {
            assert!(
                display_width(
                    &line
                        .spans
                        .iter()
                        .map(|span| span.content.as_ref())
                        .collect::<String>()
                ) <= 40,
                "wrapped row must fit 40 cells: {line:?}"
            );
        }
        // Word wrapping keeps whole words together when they fit.
        let words = wrap_metadata_line("one two three four five", 11);
        assert_eq!(words.len(), 3);
        // Wide graphemes are never split across rows.
        let wide = wrap_metadata_line("日本語テスト日本語", 5);
        for line in &wide {
            let text: String = line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect();
            assert!(display_width(&text) <= 5, "wide row overflow: {text}");
        }
        let wide_joined: String = wide
            .iter()
            .map(|line| {
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .concat();
        assert_eq!(wide_joined, "日本語テスト日本語");
        // Width zero still yields one (blank) row rather than panicking.
        assert_eq!(wrap_metadata_line("x", 0).len(), 1);
    }

    #[test]
    fn details_placeholder_clears_the_previous_credentials_rows() {
        let state = AppState::new(None);
        let theme = Theme::resolve(ThemeId::default_platform(), false, false);
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).expect("test terminal");
        terminal
            .draw(|frame| {
                // Simulate the retained cells of a previously selected
                // credential: ratatui does not reset the frame buffer. The
                // row sits inside the pane below the one-line hint so only
                // an explicit clear removes it.
                let area = frame.area();
                frame.render_widget(
                    Paragraph::new("STALE-DETAIL-ROW"),
                    ratatui::layout::Rect::new(area.x + 2, area.y + 4, 40, 1),
                );
                render_details(frame, &state, theme, area);
            })
            .expect("draw details placeholder");
        let rendered: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(rendered.contains("Select a credential"));
        assert!(
            !rendered.contains("STALE-DETAIL-ROW"),
            "placeholder must clear retained rows from the previous selection"
        );
    }

    /// Regression: at widths below 140 the folder tree pane was never
    /// rendered even when focused (`5` set pane=Tree), so j/k moved an
    /// invisible selection and Enter filtered by a folder the operator
    /// could not see. The focused pane must render at every width.
    #[test]
    fn folder_tree_pane_is_visible_at_every_width_when_focused() {
        use crate::presentation::tui::state::{Pane, TreeRow, View};

        fn tree_state() -> AppState {
            let mut state = AppState::new(None);
            state.org.view = View::Credentials;
            state.org.pane = Pane::Tree;
            state.org.tree_rows = vec![TreeRow {
                id: "folder_prod".to_owned(),
                parent_id: None,
                name: "prod".to_owned(),
                path: "prod".to_owned(),
                depth: 0,
                credential_count: 3,
                has_children: false,
                expanded: false,
                revision: 1,
            }];
            state.org.tree_selected = 0;
            state.credentials = Vec::new();
            state
        }

        for (width, height) in [(80u16, 24u16), (100, 30), (120, 30), (150, 34)] {
            let text = render_text(&tree_state(), width, height);
            assert!(
                text.contains("Folders"),
                "{width}x{height} must render the focused folder tree title, got: {text}"
            );
            assert!(
                text.contains("prod"),
                "{width}x{height} must render the selected folder row, got: {text}"
            );
        }
    }

    /// Regression: organization-filtered empty results reused the
    /// empty-vault copy ("Press 'n' to create one"), falsely implying the
    /// vault held no credentials. Filtered-empty must name the remedy.
    #[test]
    fn organization_filtered_empty_names_the_clear_remedy() {
        let mut state = AppState::new(None);
        state.credentials = Vec::new();
        state.org.folder_filter = Some(("folder_prod".to_owned(), "prod".to_owned()));
        let text = render_text(&state, 100, 30);
        assert!(
            text.contains("organization filter"),
            "filtered-empty must say a filter is active, got: {text}"
        );
        // The remedy wraps across two rows in the narrow pane; assert both
        // fragments rather than one unwrapped substring.
        assert!(
            text.contains("Press 'u' to clear organization") && text.contains("filters."),
            "filtered-empty must name the clear remedy, got: {text}"
        );
        assert!(
            !text.contains("Press 'n' to create one"),
            "filtered-empty must not claim the vault is empty, got: {text}"
        );
    }

    fn note(index: usize) -> NoteMetadata {
        NoteMetadata {
            id: format!("note_{index:03}"),
            credential_id: None,
            folder_id: None,
            title: format!("Note {index:03}"),
            format: "plain".to_owned(),
            sensitivity: "standard".to_owned(),
            tags: vec![],
            tag_ids: vec![],
            pinned: false,
            archived_at: None,
            revision: 0,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-01T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn notes_title_always_shows_the_loaded_count() {
        let mut state = AppState::new(None);
        state.org.view = View::Notes;
        state.org.notes = (1..=100).map(note).collect();
        state.org.notes_total = 100;
        let complete = render_text(&state, 120, 30);
        assert!(
            complete.contains("showing 100 of 100"),
            "fully loaded notes must still report the loaded count, got: {complete}"
        );

        state.org.notes_total = 104;
        state.org.notes_next_cursor = Some("note_100".to_owned());
        let partial = render_text(&state, 120, 30);
        assert!(
            partial.contains("showing 100 of 104"),
            "a continued note list must report loaded/total, got: {partial}"
        );

        // A long attached-credential label must not truncate away the count
        // at the minimum 80x24 size: the title is truncated to the pane, so
        // the count must fit with the filter label at realistic widths.
        state.org.note_credential_filter = Some(("cred_1".to_owned(), "Router admin".to_owned()));
        let filtered = render_text(&state, 120, 30);
        assert!(
            filtered.contains("showing 100 of 104"),
            "the loaded count must survive the credential label, got: {filtered}"
        );
    }
}
