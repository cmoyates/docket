//! Draws a generated panel. This is the trusted side of the surface catalog: it draws resolved
//! data in Docket's own style, and the only actions are Docket's own commands.

use docket_surfaces::{CoverageStatus, ItemStatus};
use docket_workspace::{Command, Link, MatrixRowView, PanelView, SurfaceView};
use rune::{El, col, row, text};
use rune_kit_core::{ButtonVariant, Kit};

use super::widgets::{badge, command_button, detail, finding_row, heading, prose};
use crate::app::HostState;

/// The most lines of source shown inside a panel or card. The diff has the rest.
const MAX_EXCERPT_LINES: usize = 12;

pub(crate) fn view(panel: &PanelView, kit: &Kit) -> El {
    match panel {
        PanelView::None => {
            prose("The analysis proposed no panel for this change.", kit).key("panel/none")
        }
        PanelView::Rejected { reason } => col()
            .key("panel/rejected")
            .role("alert")
            .label("The generated panel was refused")
            .w_full()
            .padding(12.0)
            .gap(6.0)
            .radius(8.0)
            .fill(kit.c.warning.bg)
            .child(heading("The generated panel was refused", kit))
            .child(prose(
                format!("Docket checks panels before drawing them: {reason}."),
                kit,
            ))
            .child(prose("The findings and the diff are not affected.", kit)),
        PanelView::Accepted {
            title,
            source,
            content,
        } => col()
            .key("panel/accepted")
            .role("group")
            .label(title.clone())
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(badge("Agent-generated view", &kit.c.info, kit))
                    .child(detail(source.clone(), kit)),
            )
            .child(heading(title.clone(), kit))
            .child(surface(content, "panel", kit)),
    }
}

/// Lines of source, cut short if there are many.
pub(crate) fn excerpt(source: Option<&str>, kit: &Kit) -> El {
    let Some(source) = source else {
        return detail("The source is not available.", kit);
    };
    let hidden = source.lines().count().saturating_sub(MAX_EXCERPT_LINES);
    let line = |words: &str| {
        text(words)
            .font(kit.ty.mono)
            .color(kit.c.text_base)
            .truncate()
            .w_full()
    };
    let shown = col()
        .w_full()
        .padding(8.0)
        .radius(4.0)
        .fill(kit.c.bg_base)
        .children(source.lines().take(MAX_EXCERPT_LINES).map(line));
    if hidden > 0 {
        shown.child(detail(format!("… {hidden} more lines"), kit))
    } else {
        shown
    }
}

/// `path` names the component's place in the tree, which keeps element keys unique and stable.
fn surface(view: &SurfaceView, path: &str, kit: &Kit) -> El {
    let nested = |children: &[SurfaceView]| -> Vec<El> {
        children
            .iter()
            .enumerate()
            .map(|(position, child)| surface(child, &format!("{path}/{position}"), kit))
            .collect()
    };
    match view {
        SurfaceView::Heading(words) => heading(words.clone(), kit),
        SurfaceView::Paragraph(words) => prose(words.clone(), kit),
        SurfaceView::Reference(target) => link(target, path, kit),
        SurfaceView::Badge { text, exact } => {
            let colors = if *exact { &kit.c.info } else { &kit.c.warning };
            badge(text, colors, kit)
        }
        SurfaceView::Metric { label, value } => col()
            .gap(2.0)
            .child(detail(label.clone(), kit))
            .child(heading(value.clone(), kit)),
        SurfaceView::Stack(children) => col().w_full().gap(10.0).children(nested(children)),
        SurfaceView::Row(children) => row()
            .w_full()
            .gap(10.0)
            .flex_wrap()
            .children(nested(children)),
        SurfaceView::Section { title, children } => col()
            .w_full()
            .gap(8.0)
            .child(heading(title.clone(), kit))
            .children(nested(children)),
        SurfaceView::Tabs(tabs) => {
            col()
                .w_full()
                .gap(10.0)
                .children(
                    tabs.iter()
                        .enumerate()
                        .flat_map(|(position, (label, child))| {
                            [
                                heading(label.clone(), kit),
                                surface(child, &format!("{path}/{position}"), kit),
                            ]
                        }),
                )
        }
        SurfaceView::Findings(findings) => col().w_full().gap(4.0).children(
            findings
                .iter()
                .map(|finding| finding_row(path, finding, kit)),
        ),
        SurfaceView::Excerpt { location, text } => col()
            .w_full()
            .gap(4.0)
            .child(detail(location.clone(), kit).truncate())
            .child(excerpt(text.as_deref(), kit)),
        SurfaceView::StatusList(items) => {
            col()
                .w_full()
                .gap(6.0)
                .children(
                    items
                        .iter()
                        .enumerate()
                        .map(|(position, (label, status, target))| {
                            let (word, colors) = match status {
                                ItemStatus::LooksFine => ("looks fine", &kit.c.success),
                                ItemStatus::Attention => ("attention", &kit.c.warning),
                                ItemStatus::Unknown => ("unknown", &kit.c.info),
                            };
                            let item = row()
                                .w_full()
                                .gap(8.0)
                                .items_center()
                                .child(badge(word, colors, kit))
                                .child(prose(label.clone(), kit).grow(1.0).min_w(0.0));
                            match target {
                                Some(target) => {
                                    item.child(link(target, &format!("{path}/{position}"), kit))
                                }
                                None => item,
                            }
                        }),
                )
        }
        SurfaceView::TestMatrix { columns, rows } => matrix(columns, rows, path, kit),
        SurfaceView::Action { label, command } => command_button(
            path,
            label.clone(),
            command.clone(),
            ButtonVariant::Neutral,
            kit,
        ),
    }
}

/// A link to evidence: the file's name and lines, with the whole place as its label.
fn link(target: &Link, path: &str, kit: &Kit) -> El {
    let id = target.evidence.clone();
    let short = target
        .text
        .rsplit_once('/')
        .map_or(target.text.as_str(), |(_, name)| name);
    text(short)
        .key(format!("{path}/link"))
        .role("link")
        .label(target.text.clone())
        .focusable(true)
        .font(kit.ty.small_medium)
        .color(kit.c.text_accent)
        .on_press(move |state: &mut HostState| {
            state.dispatch(Command::GoToEvidence(id.clone()));
        })
}

fn matrix(columns: &[String], rows: &[MatrixRowView], path: &str, kit: &Kit) -> El {
    let cell = |content: El| {
        col()
            .grow(1.0)
            .min_w(0.0)
            .padding(8.0)
            .gap(4.0)
            .role("cell")
            .child(content)
    };
    let line = |key: String| row().key(key).role("row").w_full();
    let header = line(format!("{path}/columns"))
        .fill(kit.c.layer_02)
        .child(cell(detail("Behavior", kit)))
        .children(
            columns
                .iter()
                .map(|column| cell(detail(column.clone(), kit)).role("columnheader")),
        );
    let body = rows.iter().enumerate().map(|(row_position, entry)| {
        line(format!("{path}/row-{row_position}"))
            .child(
                cell(
                    text(entry.label.clone())
                        .font(kit.ty.small_medium)
                        .color(kit.c.text_base)
                        .wrap()
                        .w_full(),
                )
                .role("rowheader"),
            )
            .children(
                entry
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(position, (status, target))| {
                        let (word, color) = match status {
                            CoverageStatus::TestPresent => ("Test present", kit.c.success.fg),
                            CoverageStatus::TestRemoved => ("Test removed", kit.c.danger.fg),
                            CoverageStatus::NoTestFound => ("No test found", kit.c.warning.fg),
                            CoverageStatus::NotApplicable => ("Not applicable", kit.c.text_muted),
                        };
                        let content = cell(text(word).font(kit.ty.small_medium).color(color));
                        match target {
                            Some(target) => content.child(
                                link(target, &format!("{path}/{row_position}-{position}"), kit)
                                    .wrap()
                                    .w_full(),
                            ),
                            None => content,
                        }
                    }),
            )
    });
    col()
        .w_full()
        .gap(4.0)
        .child(
            col()
                .key(format!("{path}/matrix"))
                .role("table")
                .label("Test coverage by reading the test code")
                .w_full()
                .radius(6.0)
                .fill(kit.c.bg_base)
                .border(1.0, kit.c.border_base)
                .child(header)
                .children(body),
        )
        .child(detail("Read from the test code. No test was run.", kit))
}
