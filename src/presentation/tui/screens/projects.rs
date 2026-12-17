//! Projects workspace rendering: project list, environment tabs, variable
//! metadata, history, reports, and the managed-run builder.
//!
//! Every value rendered here is non-secret metadata or an already-redacted
//! captured line; direct variable values are never present in presentation
//! state, so they cannot be rendered even by mistake.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::super::components::{cell, centered, pad, pane_block, truncate, window_start};
use super::super::projects::{ProjectFocus, RunDraft, history_rows, report_window};
use super::super::state::AppState;
use super::super::theme::Theme;

/// Minimum width for the three-column layout.
const WIDE: u16 = 110;
/// Workspace height below which the stacked layout cannot give every pane a
/// bordered, row-bearing slice: percentage splits round the small panes
/// down to border-only strips with no usable rows. Short workspaces show
/// only the focused pane instead, so every focus stop stays visible.
const SHORT_HEIGHT: u16 = 14;
fn selected_style(theme: Theme, selected: bool) -> Style {
    if selected {
        theme.selection()
    } else {
        theme.body()
    }
}

/// Renders the projects workspace, adapting to narrow terminals by stacking
/// panes vertically instead of squeezing columns. At short heights only the
/// focused pane gets the workspace: percentage splits there leave some
/// panes as border-only strips with no content rows, yet Tab still focuses
/// them, so movement would silently change selection the operator cannot
/// see. Every focus stop renders full-size instead.
pub(super) fn render(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    if area.height < SHORT_HEIGHT {
        match state.projects.focus {
            ProjectFocus::Project => render_project_list(frame, state, theme, area),
            ProjectFocus::Environment => render_environment_list(frame, state, theme, area),
            ProjectFocus::Variable => render_environment_details(frame, state, theme, area),
        }
    } else if area.width >= WIDE {
        let panes = Layout::horizontal([
            Constraint::Percentage(26),
            Constraint::Percentage(24),
            Constraint::Percentage(50),
        ])
        .split(area);
        render_project_list(frame, state, theme, panes[0]);
        render_environment_list(frame, state, theme, panes[1]);
        render_environment_details(frame, state, theme, panes[2]);
    } else {
        let rows = Layout::vertical([
            Constraint::Percentage(28),
            Constraint::Percentage(28),
            Constraint::Percentage(44),
        ])
        .split(area);
        render_project_list(frame, state, theme, rows[0]);
        render_environment_list(frame, state, theme, rows[1]);
        render_environment_details(frame, state, theme, rows[2]);
    }
}

fn render_project_list(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let workspace = &state.projects;
    let focused = workspace.focus == ProjectFocus::Project;
    let title = if workspace.filter.is_empty() {
        " Projects ".to_owned()
    } else {
        format!(" Projects · /{} ", workspace.filter)
    };
    let block = pane_block(&title, theme, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if workspace.projects.is_empty() {
        // The engine filter replaces the list, so an empty pane is ambiguous
        // here: with a filter active the vault may still hold projects, and
        // only the unfiltered case is a genuinely empty vault. Name the
        // remedy for each; `u` clears the filter unconditionally.
        let lines = if workspace.filter.is_empty() {
            vec![Line::from(Span::styled(
                "No projects. Press 'n' to create one.",
                theme.hint(),
            ))]
        } else {
            vec![
                Line::from(Span::styled(
                    format!("No matching projects for \"{}\".", cell(&workspace.filter)),
                    theme.hint(),
                )),
                Line::from(Span::styled("Press 'u' to clear the filter.", theme.hint())),
            ]
        };
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    }
    let height = usize::from(inner.height);
    let start = window_start(workspace.projects.len(), workspace.project_selected, height);
    let lines: Vec<Line> = workspace
        .projects
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, project)| {
            let selected = index == workspace.project_selected;
            Line::from(vec![
                Span::styled(
                    if selected {
                        theme.glyphs().selected
                    } else {
                        theme.glyphs().idle
                    },
                    theme.title(),
                ),
                Span::styled(cell(&project.name), selected_style(theme, selected)),
                Span::styled(
                    format!(
                        "  {} env · {} var",
                        project.environment_count, project.variable_count
                    ),
                    theme.hint(),
                ),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_environment_list(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let workspace = &state.projects;
    let focused = workspace.focus == ProjectFocus::Environment;
    let project_name = workspace
        .selected_project()
        .map_or("<none>", |project| project.name.as_str());
    let block = pane_block(
        &format!(" Environments · {} ", cell(project_name)),
        theme,
        focused,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if workspace.environments.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "No environments. Press 'n' to create one.",
                theme.hint(),
            ))),
            inner,
        );
        return;
    }
    let height = usize::from(inner.height);
    let start = window_start(
        workspace.environments.len(),
        workspace.environment_selected,
        height,
    );
    let lines: Vec<Line> = workspace
        .environments
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, environment)| {
            let selected = index == workspace.environment_selected;
            let mut spans = vec![
                Span::styled(
                    if selected {
                        theme.glyphs().selected
                    } else {
                        theme.glyphs().idle
                    },
                    theme.title(),
                ),
                Span::styled(cell(&environment.name), selected_style(theme, selected)),
            ];
            if environment.is_default {
                spans.push(Span::styled(" *default", theme.title()));
            }
            spans.push(Span::styled(
                format!("  {} var", environment.variable_count),
                theme.hint(),
            ));
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_environment_details(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let workspace = &state.projects;
    let focused = workspace.focus == ProjectFocus::Variable;
    let title = workspace.selected_environment().map_or_else(
        || " Variables ".to_owned(),
        |environment| format!(" Variables · {} ", environment.name),
    );
    let block = pane_block(&title, theme, focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if !workspace.report_lines.is_empty() {
        let height = usize::from(inner.height).saturating_sub(1);
        let mut lines = vec![Line::from(Span::styled(
            cell(&workspace.report_title),
            theme.title(),
        ))];
        lines.extend(
            report_window(&workspace.report_lines, workspace.report_scroll, height)
                .iter()
                .map(|line| Line::from(cell(line))),
        );
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        return;
    }

    let history_height = u16::try_from(history_rows())
        .unwrap_or(u16::MAX)
        .min(inner.height / 3);
    let detail_rows = if state.projects.selected_variable().is_some() {
        5
    } else {
        2
    };
    let sections = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(detail_rows.min(inner.height)),
        Constraint::Length(history_height),
    ])
    .split(inner);

    render_variable_list(frame, state, theme, sections[0]);
    render_variable_detail(frame, state, theme, sections[1]);
    render_history(frame, state, theme, sections[2]);
}

fn render_variable_list(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let workspace = &state.projects;
    if workspace.variables.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "No variables. Press 'n' to add one.",
                theme.hint(),
            ))),
            area,
        );
        return;
    }
    let height = usize::from(area.height);
    let start = window_start(
        workspace.variables.len(),
        workspace.variable_selected,
        height,
    );
    let lines: Vec<Line> = workspace
        .variables
        .iter()
        .enumerate()
        .skip(start)
        .take(height)
        .map(|(index, variable)| {
            let selected = index == workspace.variable_selected;
            let source = if variable.source_kind == "direct" {
                "direct".to_owned()
            } else {
                format!(
                    "ref {}/{}",
                    variable.credential_id.as_deref().unwrap_or("-"),
                    variable.field_key.as_deref().unwrap_or("-")
                )
            };
            Line::from(vec![
                Span::styled(
                    if selected {
                        theme.glyphs().selected
                    } else {
                        theme.glyphs().idle
                    },
                    theme.title(),
                ),
                Span::styled(cell(&variable.name), selected_style(theme, selected)),
                Span::styled(format!("  {source}"), theme.hint()),
                Span::styled(
                    if variable.empty { " · empty" } else { "" },
                    theme.danger_style(),
                ),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_variable_detail(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    let Some(variable) = state.projects.selected_variable() else {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "Select a variable to inspect its non-secret metadata.",
                theme.hint(),
            ))),
            area,
        );
        return;
    };
    let lines = vec![
        Line::from(vec![
            Span::styled("id      ", theme.hint()),
            Span::raw(cell(&variable.id)),
        ]),
        Line::from(vec![
            Span::styled("source  ", theme.hint()),
            Span::raw(cell(&variable.source_kind)),
            Span::raw(match (&variable.credential_id, &variable.field_key) {
                (Some(credential), Some(field)) => format!(" · {credential} · {field}"),
                _ => String::new(),
            }),
        ]),
        Line::from(vec![
            Span::styled("flags   ", theme.hint()),
            Span::raw(format!(
                "{}{}{} · rev {}",
                if variable.sensitive { "sensitive " } else { "" },
                if variable.required { "required " } else { "" },
                if variable.empty { "empty" } else { "set" },
                variable.revision
            )),
        ]),
        Line::from(vec![
            Span::styled("desc    ", theme.hint()),
            Span::raw(cell(variable.description.as_deref().unwrap_or("-"))),
        ]),
        Line::from(vec![
            Span::styled("updated ", theme.hint()),
            Span::raw(cell(&variable.updated_at)),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_history(frame: &mut Frame, state: &AppState, theme: Theme, area: Rect) {
    if area.height == 0 || state.projects.history.is_empty() {
        return;
    }
    let height = usize::from(area.height);
    let mut lines = vec![Line::from(Span::styled("History", theme.title()))];
    lines.extend(
        state
            .projects
            .history
            .iter()
            .rev()
            .take(height.saturating_sub(1))
            .map(|entry| Line::from(Span::styled(cell(entry), theme.hint()))),
    );
    frame.render_widget(Paragraph::new(lines), area);
}

/// Renders the managed-run builder and its captured, already-redacted output.
#[allow(clippy::too_many_lines)] // One flat builder surface; rows and output share a window.
pub(super) fn render_run(frame: &mut Frame, state: &AppState, theme: Theme, run: &RunDraft) {
    let outcome_rows = run
        .outcome
        .as_ref()
        .map_or(0, |outcome| outcome.stdout.len() + outcome.stderr.len() + 6);
    let error_rows = run
        .validation_error
        .as_ref()
        .map_or(0, |error| error.lines().count() + 2);
    let height =
        u16::try_from(RunDraft::row_count() + run.arguments.len() + outcome_rows + error_rows + 8)
            .unwrap_or(u16::MAX)
            .min(frame.area().height.saturating_sub(2));
    let area = centered(frame.area(), 78, height);
    frame.render_widget(Clear, area);
    let project = state
        .projects
        .selected_project()
        .map_or("<none>", |project| project.name.as_str());
    let block = pane_block(&format!(" Run · {project} "), theme, true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // The outcome summary and the scroll hint are pinned above the terminal
    // footer, so a compact terminal can never hide whether a run finished.
    let pinned_rows = if run.outcome.is_some() { 2 } else { 0 };
    let regions =
        Layout::vertical([Constraint::Min(0), Constraint::Length(pinned_rows)]).split(inner);
    let content_height = usize::from(regions[0].height);
    let content_width = usize::from(regions[0].width);

    let values = run.row_value();
    let mut builder = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let focused = index == run.focus;
        builder.push(Line::from(vec![
            Span::styled(
                if focused {
                    theme.glyphs().selected
                } else {
                    theme.glyphs().idle
                },
                theme.title(),
            ),
            Span::styled(
                pad(RunDraft::row_label(index), 20),
                selected_style(theme, focused),
            ),
            Span::styled(cell(value), theme.body()),
        ]));
    }
    let environment_names: Vec<String> = state
        .projects
        .environments
        .iter()
        .filter(|environment| run.environment_ids.contains(&environment.id))
        .map(|environment| environment.name.clone())
        .collect();
    builder.push(Line::from(""));
    builder.push(Line::from(Span::styled(
        format!(
            "argv: [{}]  envs: {}",
            run.arguments
                .iter()
                .map(|argument| format!("\"{}\"", cell(argument)))
                .collect::<Vec<_>>()
                .join(", "),
            environment_names.join(", ")
        ),
        theme.hint(),
    )));
    if let Some(error) = &run.validation_error {
        builder.push(Line::from(""));
        for line in error.lines() {
            builder.push(Line::from(Span::styled(cell(line), theme.danger_style())));
        }
    }

    let mut lines: Vec<Line<'static>> = Vec::new();
    if let Some(outcome) = &run.outcome {
        let mut output: Vec<String> = Vec::new();
        if !outcome.stdout.is_empty() {
            output.push("stdout:".to_owned());
            output.extend(outcome.stdout.iter().cloned());
        }
        if !outcome.stderr.is_empty() {
            output.push("stderr:".to_owned());
            output.extend(outcome.stderr.iter().cloned());
        }
        // A compact terminal cannot show every builder row and any output at
        // once. Keep the focused row visible and give the rest to output; the
        // builder state itself is untouched and j/k still moves its focus.
        if content_height < builder.len().saturating_add(2) {
            let focused = run.focus.min(values.len().saturating_sub(1));
            let value = values.get(focused).map_or("", String::as_str);
            lines.push(Line::from(Span::styled(
                truncate(
                    &format!(
                        "{} {} · j/k row · e edit",
                        RunDraft::row_label(focused),
                        cell(value)
                    ),
                    content_width,
                ),
                theme.hint(),
            )));
        } else {
            lines.extend(builder);
            lines.push(Line::from(""));
        }
        let window_height = content_height.saturating_sub(lines.len());
        let max_scroll = output.len().saturating_sub(window_height);
        let window = report_window(&output, run.outcome_scroll.min(max_scroll), window_height);
        lines.extend(window.into_iter().map(|line| {
            Line::from(Span::styled(
                truncate(&cell(&line), content_width),
                theme.body(),
            ))
        }));
    } else {
        lines.extend(builder);
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), regions[0]);

    if let Some(outcome) = &run.outcome {
        let summary = format!(
            "outcome: {} · exit {} · {}ms{}{}",
            outcome.status,
            outcome
                .exit_code
                .map_or_else(|| "-".to_owned(), |code| code.to_string()),
            outcome.duration_ms,
            if outcome.timed_out {
                " · timed out"
            } else {
                ""
            },
            if outcome.output_limit {
                " · output limit"
            } else {
                ""
            }
        );
        let width = usize::from(regions[1].width);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(Span::styled(truncate(&summary, width), theme.title())),
                Line::from(Span::styled(
                    truncate("PageUp/PageDown scroll · c clear output", width),
                    theme.hint(),
                )),
            ]),
            regions[1],
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::super::super::projects::{ProjectFocus, RunDraft, RunOutcome};
    use super::super::super::state::{AppState, ConfirmAction, ConfirmDialog, Dialog, Mode, View};
    use super::super::super::theme::{Theme, ThemeId};
    use crate::modules::environment::{EnvironmentSummary, EnvironmentVariableDetails};
    use crate::modules::project::ProjectSummary;

    fn theme() -> Theme {
        Theme::resolve(ThemeId::Gold, true, false)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn project(name: &str) -> ProjectSummary {
        ProjectSummary {
            id: "proj_1".to_owned(),
            vault_id: "vault_1".to_owned(),
            name: name.to_owned(),
            description: None,
            icon: None,
            color: None,
            working_directory: None,
            default_environment_id: None,
            environment_count: 2,
            variable_count: 1000,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            last_used_at: None,
        }
    }

    fn environment(name: &str, variable_count: usize) -> EnvironmentSummary {
        EnvironmentSummary {
            id: name.to_owned(),
            project_id: "proj_1".to_owned(),
            vault_id: "vault_1".to_owned(),
            name: name.to_owned(),
            description: None,
            working_directory: None,
            variable_count,
            sensitive_count: 0,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            is_default: false,
        }
    }

    fn variable(name: &str) -> EnvironmentVariableDetails {
        EnvironmentVariableDetails {
            id: format!("var_{name}"),
            name: name.to_owned(),
            source_kind: "direct".to_owned(),
            credential_id: None,
            field_key: None,
            sensitive: false,
            description: None,
            required: false,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            empty: false,
        }
    }

    fn projects_state(focus: ProjectFocus) -> AppState {
        let mut state = AppState::new(None);
        state.org.view = View::Projects;
        state.projects.projects = vec![project("platform")];
        state.projects.environments = vec![environment("dev", 1000), environment("prod", 3)];
        state.projects.variables = vec![variable("API_KEY"), variable("DATABASE_URL")];
        state.projects.focus = focus;
        state
    }

    #[test]
    fn short_terminal_shows_the_focused_environment_pane_with_its_rows() {
        // 56x12 regression: the stacked percentage split rounded the
        // environment pane to a border-only strip, so Tab focused an
        // invisible list and movement silently changed the environment.
        for focus in [
            ProjectFocus::Project,
            ProjectFocus::Environment,
            ProjectFocus::Variable,
        ] {
            let backend = TestBackend::new(56, 12);
            let mut terminal = Terminal::new(backend).unwrap();
            let state = projects_state(focus);
            terminal
                .draw(|frame| super::super::render(frame, &state, theme()))
                .unwrap();
            let text = buffer_text(&terminal);
            let expected = match focus {
                ProjectFocus::Project => "platform",
                ProjectFocus::Environment => "prod",
                ProjectFocus::Variable => "API_KEY",
            };
            assert!(
                text.contains(expected),
                "{focus:?} focus must show a selectable row at 56x12, got: {text}"
            );
        }

        // The active environment is named by the variables pane title.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let state = projects_state(ProjectFocus::Variable);
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Variables") && text.contains("dev"),
            "the active environment must be visible at 56x12, got: {text}"
        );
    }

    #[test]
    fn focus_cycle_at_56x12_never_renders_an_invisible_pane() {
        // Drive the same transitions the key router performs for Tab
        // (`ProjectFocus::next`) and environment movement (selection index),
        // then assert from the rendered buffer that every focus stop shows
        // its own rows. A real OrgServices needs the composition root; the
        // invisible-pane defect was purely presentational.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);

        for expected_focus in [
            ProjectFocus::Environment,
            ProjectFocus::Variable,
            ProjectFocus::Project,
        ] {
            state.projects.focus = state.projects.focus.next();
            assert_eq!(state.projects.focus, expected_focus);
            terminal
                .draw(|frame| super::super::render(frame, &state, theme()))
                .unwrap();
            let text = buffer_text(&terminal);
            let expected_row = match expected_focus {
                ProjectFocus::Project => "platform",
                ProjectFocus::Environment => "prod",
                ProjectFocus::Variable => "API_KEY",
            };
            assert!(
                text.contains(expected_row),
                "{expected_focus:?} must be visible at 56x12, got: {text}"
            );
        }

        // Movement inside the visible environment pane selects the next
        // environment, and the variables pane then names it.
        state.projects.focus = ProjectFocus::Environment;
        state.projects.environment_selected = 1;
        state.projects.focus = ProjectFocus::Variable;
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Variables") && text.contains("prod"),
            "movement must update the visible active environment, got: {text}"
        );
    }

    #[test]
    fn filtered_to_zero_projects_shows_match_state_and_clear_action() {
        // A query matching nothing must not claim the vault is empty: the
        // pane names the filter and the `u` remedy instead of the
        // create-one prompt reserved for a genuinely empty vault.
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);
        state.projects.projects.clear();
        state.projects.filter = "nomatch".to_owned();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("No matching projects") && text.contains("\"nomatch\""),
            "filtered-zero must name the query, got: {text}"
        );
        assert!(
            text.contains("Press 'u' to clear the filter."),
            "filtered-zero must offer the clear-filter action, got: {text}"
        );
        assert!(
            !text.contains("Press 'n' to create"),
            "filtered-zero must not invite creation as if the vault were empty, got: {text}"
        );
    }

    /// State carrying the managed-run confirmation exactly as
    /// `open_run_confirm` authors it, over the run builder underneath.
    fn run_confirmation_state() -> AppState {
        let mut state = projects_state(ProjectFocus::Project);
        let mut run = RunDraft::new(Some("dev"));
        run.executable = "/usr/bin/true".to_owned();
        state.projects.run = Some(run);
        state.mode = Mode::ConfirmDialog;
        state.dialog = Some(Dialog::Confirm(ConfirmDialog {
            title: "Managed execution".to_owned(),
            lines: vec![
                "Project: platform".to_owned(),
                "Environments: dev".to_owned(),
                "Executable: /usr/bin/true".to_owned(),
                "Arguments (0): <none>".to_owned(),
                "Working directory: /tmp (resolved)".to_owned(),
                "Timeout: 30s".to_owned(),
                "The child receives resolved values in its environment.".to_owned(),
                "This is process hygiene, not a sandbox.".to_owned(),
                "Enter runs the command; Esc cancels.".to_owned(),
            ],
            action: ConfirmAction::RunExecution,
            scroll: std::cell::Cell::new(0),
            return_mode: Mode::Normal,
        }));
        state
    }

    #[test]
    fn run_confirmation_at_56x12_keeps_actions_visible_and_details_scrollable() {
        // 56x12 regression: the confirmation body overflowed the terminal,
        // the approve/cancel instruction clipped below the fold, and the
        // run builder's own footer stayed visible instead.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = run_confirmation_state();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Managed execution") && text.contains("Executable:"),
            "the confirmation itself must render at 56x12, got: {text}"
        );
        let rows: Vec<String> = text
            .chars()
            .collect::<Vec<_>>()
            .chunks(56)
            .map(|row| row.iter().collect())
            .collect();
        // The confirmation is the only bordered surface in its band: the
        // workspace border is cleared instead of touching the dialog.
        for (index, row) in rows.iter().enumerate().take(10).skip(1) {
            let cells: Vec<char> = row.chars().collect();
            assert_eq!(
                cells[0], ' ',
                "workspace border touches the confirmation at row {index}: {row}"
            );
            assert_eq!(
                cells[55], ' ',
                "workspace border touches the confirmation at row {index}: {row}"
            );
        }
        assert!(
            !rows[10].contains("---"),
            "no border may remain below the confirmation: {}",
            rows[10]
        );
        assert!(
            text.contains("y/Enter confirm") && text.contains("Esc cancel"),
            "the pinned approve/cancel instruction must stay visible, got: {text}"
        );
        assert!(
            text.contains("j/k scroll"),
            "an overflowing confirmation must advertise its scroll keys, got: {text}"
        );
        assert!(
            !text.contains("Add argument"),
            "the builder underneath must not leak its rows over the confirmation, got: {text}"
        );
        assert!(
            !text.contains("j/k row"),
            "the builder hint must not outrank the confirmation hint, got: {text}"
        );

        // Scrolling reaches the last detail row; the footer stays pinned.
        {
            let Some(Dialog::Confirm(dialog)) = &mut state.dialog else {
                panic!("confirmation dialog must be present");
            };
            dialog.scroll_by(10);
        }
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Enter runs the command"),
            "scrolling to the end must reveal the final detail row, got: {text}"
        );
        assert!(
            text.contains("Esc cancel"),
            "the action instruction must stay pinned while scrolling, got: {text}"
        );
        let Some(Dialog::Confirm(dialog)) = &state.dialog else {
            panic!("confirmation dialog must be present");
        };
        assert_eq!(
            dialog.scroll.get(),
            3,
            "render clamps the offset to the last full page"
        );
    }

    #[test]
    fn short_confirmation_at_56x12_is_not_nested_inside_the_workspace_border() {
        let mut state = projects_state(ProjectFocus::Project);
        state.mode = Mode::ConfirmDialog;
        state.dialog = Some(Dialog::Confirm(ConfirmDialog {
            title: "Remove project".to_owned(),
            lines: vec![
                "Remove project 'platform'?".to_owned(),
                "Associations are removed.".to_owned(),
            ],
            action: ConfirmAction::RemoveProject,
            scroll: std::cell::Cell::new(0),
            return_mode: Mode::Normal,
        }));
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        let rows: Vec<String> = text
            .chars()
            .collect::<Vec<_>>()
            .chunks(56)
            .map(|row| row.iter().collect())
            .collect();
        assert!(
            text.contains("y confirm") && text.contains("Esc cancel"),
            "the confirmation must keep both actions, got: {text}"
        );
        for (index, row) in rows.iter().enumerate().take(10).skip(1) {
            let cells: Vec<char> = row.chars().collect();
            assert_eq!(
                cells[0], ' ',
                "workspace border touches the confirmation at row {index}: {row}"
            );
            assert_eq!(
                cells[55], ' ',
                "workspace border touches the confirmation at row {index}: {row}"
            );
        }
    }

    #[test]
    fn empty_vault_projects_shows_create_prompt() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);
        state.projects.projects.clear();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("No projects. Press 'n' to create one."),
            "an unfiltered empty list is a genuinely empty vault, got: {text}"
        );
        assert!(
            !text.contains("No matching projects"),
            "an empty vault must not claim a filter matched nothing, got: {text}"
        );
    }

    /// Run state with a finished outcome for one terminal status.
    fn run_with_outcome(status: &str, exit_code: Option<i32>, timed_out: bool) -> AppState {
        let mut state = projects_state(ProjectFocus::Project);
        let mut run = RunDraft::new(Some("dev"));
        run.executable = "/usr/bin/true".to_owned();
        run.outcome = Some(RunOutcome {
            status: status.to_owned(),
            exit_code,
            duration_ms: 12,
            timed_out,
            output_limit: false,
            stdout: vec!["hello-stdout".to_owned()],
            stderr: vec!["hello-stderr".to_owned()],
        });
        state.projects.run = Some(run);
        state
    }

    #[test]
    fn run_outcome_and_exit_reason_stay_visible_at_every_supported_size() {
        // 56x12 regression: builder rows consumed the whole overlay, so a
        // finished run showed no status, exit code, or output until resized.
        for (width, height) in [(56u16, 12u16), (80, 24)] {
            for (status, exit_code, timed_out) in [
                ("completed", Some(0), false),
                ("failed", Some(7), false),
                ("timed-out", None, true),
                ("cancelled", None, false),
            ] {
                let backend = TestBackend::new(width, height);
                let mut terminal = Terminal::new(backend).unwrap();
                let state = run_with_outcome(status, exit_code, timed_out);
                terminal
                    .draw(|frame| super::super::render(frame, &state, theme()))
                    .unwrap();
                let text = buffer_text(&terminal);
                assert!(
                    text.contains(&format!("outcome: {status}")),
                    "{width}x{height} must pin the outcome for {status}, got: {text}"
                );
                assert!(
                    text.contains("hello-stdout") && text.contains("hello-stderr"),
                    "{width}x{height} must expose {status} output, got: {text}"
                );
                assert!(
                    text.contains("PageUp/PageDown scroll"),
                    "{width}x{height} must advertise output scrolling, got: {text}"
                );
            }
        }
    }

    #[test]
    fn run_outcome_scroll_reaches_late_output_without_panicking() {
        let mut state = run_with_outcome("completed", Some(0), false);
        if let Some(run) = state.projects.run.as_mut() {
            run.outcome = Some(RunOutcome {
                status: "completed".to_owned(),
                exit_code: Some(0),
                duration_ms: 5,
                timed_out: false,
                output_limit: false,
                stdout: (0..30).map(|index| format!("line-{index:02}")).collect(),
                stderr: vec![],
            });
            run.outcome_scroll = 25;
        }
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("line-25"),
            "the scrolled window must show late rows, got: {text}"
        );
        assert!(
            !text.contains("line-00"),
            "the scrolled window must not restart at the top, got: {text}"
        );

        // Overshooting the offset is clamped to the last window.
        if let Some(run) = state.projects.run.as_mut() {
            run.outcome_scroll = 999;
        }
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("line-29"),
            "the clamped window must reach the tail, got: {text}"
        );
    }

    #[test]
    fn run_outcome_and_in_flight_worker_survive_resize() {
        let mut state = run_with_outcome("completed", Some(0), false);
        let (_sender, receiver) = std::sync::mpsc::channel();
        state.projects.pending_run = Some(receiver);

        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        state.handle_resize();
        let mut terminal = Terminal::new(TestBackend::new(56, 12)).unwrap();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            state
                .projects
                .run
                .as_ref()
                .and_then(|run| run.outcome.as_ref())
                .is_some(),
            "the outcome must survive a resize"
        );
        assert!(
            state.projects.pending_run.is_some(),
            "an in-flight run must survive a resize"
        );
        assert!(
            text.contains("outcome: completed"),
            "the pinned outcome must remain visible after resizing, got: {text}"
        );
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::super::super::projects::{ProjectFocus, RunDraft};
    use super::super::super::state::{AppState, ConfirmAction, ConfirmDialog, Dialog, Mode, View};
    use super::super::super::theme::{Theme, ThemeId};
    use crate::modules::environment::{EnvironmentSummary, EnvironmentVariableDetails};
    use crate::modules::project::ProjectSummary;

    fn theme() -> Theme {
        Theme::resolve(ThemeId::Gold, true, false)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn project(name: &str) -> ProjectSummary {
        ProjectSummary {
            id: "proj_1".to_owned(),
            vault_id: "vault_1".to_owned(),
            name: name.to_owned(),
            description: None,
            icon: None,
            color: None,
            working_directory: None,
            default_environment_id: None,
            environment_count: 2,
            variable_count: 1000,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            last_used_at: None,
        }
    }

    fn environment(name: &str, variable_count: usize) -> EnvironmentSummary {
        EnvironmentSummary {
            id: name.to_owned(),
            project_id: "proj_1".to_owned(),
            vault_id: "vault_1".to_owned(),
            name: name.to_owned(),
            description: None,
            working_directory: None,
            variable_count,
            sensitive_count: 0,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            is_default: false,
        }
    }

    fn variable(name: &str) -> EnvironmentVariableDetails {
        EnvironmentVariableDetails {
            id: format!("var_{name}"),
            name: name.to_owned(),
            source_kind: "direct".to_owned(),
            credential_id: None,
            field_key: None,
            sensitive: false,
            description: None,
            required: false,
            revision: 1,
            created_at: "2024-01-01T00:00:00Z".to_owned(),
            updated_at: "2024-01-02T00:00:00Z".to_owned(),
            empty: false,
        }
    }

    fn projects_state(focus: ProjectFocus) -> AppState {
        let mut state = AppState::new(None);
        state.org.view = View::Projects;
        state.projects.projects = vec![project("platform")];
        state.projects.environments = vec![environment("dev", 1000), environment("prod", 3)];
        state.projects.variables = vec![variable("API_KEY"), variable("DATABASE_URL")];
        state.projects.focus = focus;
        state
    }

    #[test]
    fn short_terminal_shows_the_focused_environment_pane_with_its_rows() {
        // 56x12 regression: the stacked percentage split rounded the
        // environment pane to a border-only strip, so Tab focused an
        // invisible list and movement silently changed the environment.
        for focus in [
            ProjectFocus::Project,
            ProjectFocus::Environment,
            ProjectFocus::Variable,
        ] {
            let backend = TestBackend::new(56, 12);
            let mut terminal = Terminal::new(backend).unwrap();
            let state = projects_state(focus);
            terminal
                .draw(|frame| super::super::render(frame, &state, theme()))
                .unwrap();
            let text = buffer_text(&terminal);
            let expected = match focus {
                ProjectFocus::Project => "platform",
                ProjectFocus::Environment => "prod",
                ProjectFocus::Variable => "API_KEY",
            };
            assert!(
                text.contains(expected),
                "{focus:?} focus must show a selectable row at 56x12, got: {text}"
            );
        }

        // The active environment is named by the variables pane title.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let state = projects_state(ProjectFocus::Variable);
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Variables") && text.contains("dev"),
            "the active environment must be visible at 56x12, got: {text}"
        );
    }

    #[test]
    fn focus_cycle_at_56x12_never_renders_an_invisible_pane() {
        // Drive the same transitions the key router performs for Tab
        // (`ProjectFocus::next`) and environment movement (selection index),
        // then assert from the rendered buffer that every focus stop shows
        // its own rows. A real OrgServices needs the composition root; the
        // invisible-pane defect was purely presentational.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);

        for expected_focus in [
            ProjectFocus::Environment,
            ProjectFocus::Variable,
            ProjectFocus::Project,
        ] {
            state.projects.focus = state.projects.focus.next();
            assert_eq!(state.projects.focus, expected_focus);
            terminal
                .draw(|frame| super::super::render(frame, &state, theme()))
                .unwrap();
            let text = buffer_text(&terminal);
            let expected_row = match expected_focus {
                ProjectFocus::Project => "platform",
                ProjectFocus::Environment => "prod",
                ProjectFocus::Variable => "API_KEY",
            };
            assert!(
                text.contains(expected_row),
                "{expected_focus:?} must be visible at 56x12, got: {text}"
            );
        }

        // Movement inside the visible environment pane selects the next
        // environment, and the variables pane then names it.
        state.projects.focus = ProjectFocus::Environment;
        state.projects.environment_selected = 1;
        state.projects.focus = ProjectFocus::Variable;
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Variables") && text.contains("prod"),
            "movement must update the visible active environment, got: {text}"
        );
    }

    #[test]
    fn filtered_to_zero_projects_shows_match_state_and_clear_action() {
        // A query matching nothing must not claim the vault is empty: the
        // pane names the filter and the `u` remedy instead of the
        // create-one prompt reserved for a genuinely empty vault.
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);
        state.projects.projects.clear();
        state.projects.filter = "nomatch".to_owned();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("No matching projects") && text.contains("\"nomatch\""),
            "filtered-zero must name the query, got: {text}"
        );
        assert!(
            text.contains("Press 'u' to clear the filter."),
            "filtered-zero must offer the clear-filter action, got: {text}"
        );
        assert!(
            !text.contains("Press 'n' to create"),
            "filtered-zero must not invite creation as if the vault were empty, got: {text}"
        );
    }

    /// State carrying the managed-run confirmation exactly as
    /// `open_run_confirm` authors it, over the run builder underneath.
    fn run_confirmation_state() -> AppState {
        let mut state = projects_state(ProjectFocus::Project);
        let mut run = RunDraft::new(Some("dev"));
        run.executable = "/usr/bin/true".to_owned();
        state.projects.run = Some(run);
        state.mode = Mode::ConfirmDialog;
        state.dialog = Some(Dialog::Confirm(ConfirmDialog {
            title: "Managed execution".to_owned(),
            lines: vec![
                "Project: platform".to_owned(),
                "Environments: dev".to_owned(),
                "Executable: /usr/bin/true".to_owned(),
                "Arguments (0): <none>".to_owned(),
                "Working directory: /tmp (resolved)".to_owned(),
                "Timeout: 30s".to_owned(),
                "The child receives resolved values in its environment.".to_owned(),
                "This is process hygiene, not a sandbox.".to_owned(),
                "Enter runs the command; Esc cancels.".to_owned(),
            ],
            action: ConfirmAction::RunExecution,
            scroll: std::cell::Cell::new(0),
            return_mode: Mode::Normal,
        }));
        state
    }

    #[test]
    fn run_confirmation_at_56x12_keeps_actions_visible_and_details_scrollable() {
        // 56x12 regression: the confirmation body overflowed the terminal,
        // the approve/cancel instruction clipped below the fold, and the
        // run builder's own footer stayed visible instead.
        let backend = TestBackend::new(56, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = run_confirmation_state();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Managed execution") && text.contains("Executable:"),
            "the confirmation itself must render at 56x12, got: {text}"
        );
        assert!(
            text.contains("y/Enter confirm") && text.contains("Esc cancel"),
            "the pinned approve/cancel instruction must stay visible, got: {text}"
        );
        assert!(
            text.contains("j/k scroll"),
            "an overflowing confirmation must advertise its scroll keys, got: {text}"
        );
        assert!(
            !text.contains("Add argument"),
            "the builder underneath must not leak its rows over the confirmation, got: {text}"
        );
        assert!(
            !text.contains("j/k row"),
            "the builder hint must not outrank the confirmation hint, got: {text}"
        );

        // Scrolling reaches the last detail row; the footer stays pinned.
        {
            let Some(Dialog::Confirm(dialog)) = &mut state.dialog else {
                panic!("confirmation dialog must be present");
            };
            dialog.scroll_by(10);
        }
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("Enter runs the command"),
            "scrolling to the end must reveal the final detail row, got: {text}"
        );
        assert!(
            text.contains("Esc cancel"),
            "the action instruction must stay pinned while scrolling, got: {text}"
        );
        let Some(Dialog::Confirm(dialog)) = &state.dialog else {
            panic!("confirmation dialog must be present");
        };
        assert_eq!(
            dialog.scroll.get(),
            2,
            "render clamps the offset to the last full page"
        );
    }

    #[test]
    fn empty_vault_projects_shows_create_prompt() {
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = projects_state(ProjectFocus::Project);
        state.projects.projects.clear();
        terminal
            .draw(|frame| super::super::render(frame, &state, theme()))
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(
            text.contains("No projects. Press 'n' to create one."),
            "an unfiltered empty list is a genuinely empty vault, got: {text}"
        );
        assert!(
            !text.contains("No matching projects"),
            "an empty vault must not claim a filter matched nothing, got: {text}"
        );
    }
}
