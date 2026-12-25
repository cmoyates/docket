//! The review workspace: files, diff, and what was found.

use docket_workspace::{
    Command, EvidenceCard, FileRow, FindingCard, ReviewScreen, ReviewTab, ReviewView,
};
use rune::{El, ScrollSpec, col, row, text};
use rune_kit_core::{Button, ButtonVariant, Kit, TextInput};

use super::widgets::{
    badge, command_button, detail, evidence_link, finding_row, heading, key_hints, notice, prose,
};
use super::{breakdown, panel};
use crate::app::{HostState, NOTE_FIELD};
use crate::{columns, diff};

pub(crate) fn view(state: &HostState, review: &ReviewScreen, kit: &Kit) -> El {
    let mut screen = col().w_full().h_full().child(header(state, review, kit));
    if let Some(problem) = &review.notice {
        screen = screen.child(notice(problem, kit));
    }
    for (position, warning) in review.warnings.iter().enumerate() {
        screen = screen.child(
            row()
                .key(format!("warning-{position}"))
                .role("status")
                .label(warning.clone())
                .w_full()
                .px(24.0)
                .py(10.0)
                .fill(kit.c.warning.bg)
                .child(
                    text(warning.clone())
                        .font(kit.ty.body)
                        .color(kit.c.warning.fg)
                        .wrap()
                        .w_full(),
                ),
        );
    }
    let workspace = row().key("workspace").w_full().grow(1.0).min_h(0.0);
    let middle = |key: &str| col().key(key).grow(1.0).min_w(0.0).h_full();
    let (workspace, hints) = match review.view {
        ReviewView::Breakdown => (
            workspace.child(middle("breakdown-pane").child(breakdown::view(review, kit))),
            "⌘/Ctrl+K commands · ↑/↓ change · j/k finding · Return code · a accept · r reject · \
             i investigate · u undo · n note · c comment · s analyze · 1–4 tabs · q queue · Esc reviews",
        ),
        ReviewView::Diff => (
            workspace
                .children(state.columns().files.then(|| files(&review.files, kit)))
                .child(
                    middle("diff-pane")
                        .fill(kit.c.bg_base)
                        .child(diff::view(state, kit)),
                ),
            "⌘/Ctrl+K commands · Esc breakdown · j/k finding · Return evidence · a accept · \
             r reject · i investigate · u undo · n note · c comment · [ ] files · v split · q queue",
        ),
    };
    screen
        .child(workspace.child(side_panel(state, review, kit)))
        .child(key_hints(hints, kit))
}

/// Switches between the breakdown and the diff.
fn views(review: &ReviewScreen, kit: &Kit) -> El {
    row()
        .key("views")
        .role("tablist")
        .label("View")
        .gap(8.0)
        .children(
            [
                ("Breakdown", ReviewView::Breakdown, Command::ShowBreakdown),
                ("Diff", ReviewView::Diff, Command::ShowDiff),
            ]
            .map(|(label, view, command)| {
                tab(
                    format!("view/{label}"),
                    label,
                    review.view == view,
                    command,
                    kit,
                )
            }),
        )
}

fn header(state: &HostState, review: &ReviewScreen, kit: &Kit) -> El {
    let mut bar = row()
        .key("review/header")
        .w_full()
        .h(76.0)
        .px(24.0)
        .gap(14.0)
        .items_center()
        .fill(kit.c.layer_01)
        .child(command_button(
            "back",
            "Reviews",
            Command::CloseReview,
            ButtonVariant::Ghost,
            kit,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(review.title.clone())
                        .key("review/title")
                        .font(kit.ty.ui_medium)
                        .color(kit.c.text_base)
                        .role("heading")
                        .level(1)
                        .truncate(),
                )
                .child(
                    detail(review.breadcrumb.clone(), kit)
                        .key("review/breadcrumb")
                        .truncate(),
                ),
        )
        .child(badge(review.status, &kit.c.info, kit).key("review/status"));
    if let Some(progress) = &review.progress {
        bar = bar.child(
            detail(
                format!("{}… {} found", progress.text, progress.findings),
                kit,
            )
            .key("review/progress")
            .role("status"),
        );
    }
    if review.view == ReviewView::Diff {
        let split = if state.diff.is_split() {
            "Unified"
        } else {
            "Split"
        };
        bar = bar.child(
            Button::new(split)
                .variant(ButtonVariant::Ghost)
                .on_press(|state: &mut HostState| state.diff.toggle_split())
                .build(kit)
                .key("toggle-split"),
        );
    }
    bar = bar.child(views(review, kit));
    bar.children(
        review
            .actions
            .iter()
            .enumerate()
            .map(|(position, (label, command))| {
                let variant = if position == 0 {
                    ButtonVariant::Contrast
                } else {
                    ButtonVariant::Neutral
                };
                command_button(
                    format!("action/{label}"),
                    *label,
                    command.clone(),
                    variant,
                    kit,
                )
            }),
    )
}

fn files(files: &[FileRow], kit: &Kit) -> El {
    col()
        .key("files")
        .role("listbox")
        .label("Changed files")
        .w(columns::FILES)
        .h_full()
        .padding(12.0)
        .gap(4.0)
        .fill(kit.c.layer_01)
        .child(
            detail(format!("Changed files ({})", files.len()), kit)
                .px(12.0)
                .py(8.0),
        )
        .children(
            files
                .iter()
                .enumerate()
                .map(|(position, file)| file_row(position, file, kit)),
        )
        .scroll(ScrollSpec::default())
}

fn file_row(position: usize, file: &FileRow, kit: &Kit) -> El {
    let findings = match file.findings {
        0 => String::new(),
        1 => ", 1 finding".to_owned(),
        count => format!(", {count} findings"),
    };
    let facts = format!("{} {}{findings}", file.change, file.counts);
    let (folder, name) = file
        .path
        .rsplit_once('/')
        .unwrap_or(("", file.path.as_str()));
    col()
        .key(format!("file/{position}"))
        .role("option")
        // Names start with the visible text, for people who control the window by voice.
        .label(format!("{name} {folder} {facts}"))
        .checked(file.selected)
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(1.0)
        .radius(6.0)
        .fill(if file.selected {
            kit.c.layer_03
        } else {
            kit.c.layer_01
        })
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| state.dispatch(Command::GoToFile(position)))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    text(name)
                        .font(kit.ty.ui_medium)
                        .color(kit.c.text_base)
                        .truncate(),
                )
                .child(detail(folder, kit).truncate().grow(1.0).min_w(0.0)),
        )
        .child(detail(facts, kit).truncate())
}

fn tab(key: String, label: &'static str, selected: bool, command: Command, kit: &Kit) -> El {
    row()
        .key(key)
        .role("tab")
        .label(label)
        .checked(selected)
        .focusable(true)
        .px(14.0)
        .py(7.0)
        .radius(6.0)
        .fill(if selected {
            kit.c.layer_03
        } else {
            kit.c.layer_01
        })
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| state.dispatch(command.clone()))
        .child(text(label).font(kit.ty.ui_medium).color(kit.c.text_base))
}

fn side_panel(state: &HostState, review: &ReviewScreen, kit: &Kit) -> El {
    let tabs = row()
        .key("tabs")
        .role("tablist")
        .label("Review")
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .children(ReviewTab::ALL.into_iter().map(|tab| {
            let label = tab.label();
            let selected = tab == review.tab;
            self::tab(
                format!("tab/{label}"),
                label,
                selected,
                Command::ShowTab(tab),
                kit,
            )
        }));
    let content = match review.tab {
        ReviewTab::Summary => summary(review, kit),
        ReviewTab::Findings => findings(state, review, kit),
        ReviewTab::Panel => panel::view(&review.panel, kit),
        ReviewTab::Activity => activity(review, kit),
    };
    col()
        .key("side")
        .w(columns::PANEL)
        .h_full()
        .fill(kit.c.layer_01)
        .child(tabs)
        .child(
            col()
                .key(format!("side/{}", review.tab.label()))
                .role("tabpanel")
                .label(review.tab.label())
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(18.0)
                .py(12.0)
                .gap(18.0)
                .child(content)
                .scroll(ScrollSpec::default()),
        )
}

fn summary(review: &ReviewScreen, kit: &Kit) -> El {
    col()
        .w_full()
        .gap(12.0)
        .child(heading("Facts about this change", kit))
        .children(review.summary.iter().map(|line| prose(line.clone(), kit)))
}

fn activity(review: &ReviewScreen, kit: &Kit) -> El {
    col()
        .w_full()
        .gap(10.0)
        .child(heading("What happened, newest first", kit))
        .children(review.activity.iter().map(|entry| {
            col()
                .w_full()
                .child(text(entry.event).font(kit.ty.mono).color(kit.c.text_base))
                .child(detail(entry.subject.clone().unwrap_or_default(), kit).truncate())
        }))
}

fn findings(state: &HostState, review: &ReviewScreen, kit: &Kit) -> El {
    let mut list = col().w_full().gap(18.0);
    if review.findings.is_empty() {
        let explanation = if review.progress.is_some() {
            "The analysis is running. Findings appear as they come in."
        } else {
            "Nothing has been analyzed. You can read what changed, or start the analysis."
        };
        return list.child(prose(explanation, kit).key("findings/empty"));
    }
    list = list.child(
        col()
            .key("findings/list")
            .role("listbox")
            .label("Findings")
            .w_full()
            .gap(8.0)
            .children(
                review
                    .findings
                    .iter()
                    .map(|finding| finding_row("finding", finding, kit)),
            ),
    );
    match &review.finding {
        Some(card) => list.child(finding_card(state, review, card, kit)),
        None => list,
    }
}

fn labelled(label: &str, words: &str, kit: &Kit) -> El {
    col()
        .key(format!("finding-card/{label}"))
        .w_full()
        .gap(4.0)
        .child(detail(label, kit))
        .child(prose(words, kit))
}

fn finding_card(state: &HostState, review: &ReviewScreen, card: &FindingCard, kit: &Kit) -> El {
    let mut view = col()
        .key("finding-card")
        .role("group")
        .label(card.row.title.clone())
        .w_full()
        .padding(18.0)
        .gap(14.0)
        .radius(8.0)
        .fill(kit.c.bg_base)
        .border(1.0, kit.c.border_base)
        .child(
            text(card.row.title.clone())
                .font(kit.ty.ui_medium)
                .color(kit.c.text_base)
                .role("heading")
                .level(2)
                .wrap()
                .w_full(),
        )
        .child(
            text(card.support_text)
                .key("finding-card/support")
                .font(kit.ty.small)
                .color(kit.c.text_muted)
                .wrap()
                .w_full(),
        );
    // Near the top, so that judging never needs scrolling.
    if !review.judgements.is_empty() {
        view = view.child(judgement(state, review, kit));
    }
    if let Some(comment) = &review.comment {
        view = view.child(
            col()
                .key("comment-preview")
                .role("group")
                .label("Comment preview")
                .w_full()
                .padding(14.0)
                .gap(10.0)
                .radius(6.0)
                .fill(kit.c.layer_01)
                .border(1.0, kit.c.border_base)
                .child(detail("Preview only. Docket can't send comments.", kit))
                .child(detail(comment.target.clone(), kit).wrap().w_full())
                .child(prose(comment.body.clone(), kit)),
        );
    }
    view = view.child(labelled("Claim", &card.claim, kit));
    if let Some(hypothesis) = &card.hypothesis {
        view = view.child(labelled("If that is right", hypothesis, kit));
    }
    if let Some(verification) = &card.suggested_verification {
        view = view.child(labelled("How to check", verification, kit));
    }
    view = view
        .children(
            card.evidence
                .iter()
                .map(|evidence| evidence_card(evidence, kit)),
        )
        .child(
            detail(
                format!("{} · {} · {}", card.category, card.confidence, card.source),
                kit,
            )
            .key("finding-card/source")
            .wrap()
            .w_full(),
        );
    if card.changed_since_decision {
        view = view.child(
            text("This finding reads differently from when you judged it.")
                .key("finding-card/changed")
                .font(kit.ty.small_medium)
                .color(kit.c.warning.fg)
                .wrap()
                .w_full(),
        );
    }
    view = view.children(
        card.history
            .iter()
            .enumerate()
            .map(|(position, entry)| prose(entry.clone(), kit).key(format!("history/{position}"))),
    );
    view
}

fn judgement(state: &HostState, review: &ReviewScreen, kit: &Kit) -> El {
    let comment = if review.comment.is_some() {
        ("Close comment", Command::CloseComment)
    } else {
        ("Preview comment", Command::PreviewComment)
    };
    col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .flex_wrap()
                .children(review.judgements.iter().map(|(label, command)| {
                    command_button(
                        format!("judge/{label}"),
                        *label,
                        command.clone(),
                        ButtonVariant::Neutral,
                        kit,
                    )
                }))
                .child(command_button(
                    "comment",
                    comment.0,
                    comment.1,
                    ButtonVariant::Ghost,
                    kit,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        TextInput::new(&state.note)
                            .label("Note on this finding")
                            .placeholder("Add a note")
                            .width(None)
                            .on_edit(|state: &mut HostState| &mut state.note)
                            .on_submit(|state: &mut HostState, _| state.add_note())
                            .build(kit)
                            .key(NOTE_FIELD),
                    ),
                )
                .child(
                    Button::new("Add note")
                        .variant(ButtonVariant::Neutral)
                        .on_press(HostState::add_note)
                        .build(kit)
                        .key("add-note"),
                ),
        )
}

fn evidence_card(evidence: &EvidenceCard, kit: &Kit) -> El {
    let mut card = col()
        .key(format!("evidence-card/{}", evidence.id))
        .role("group")
        .label(evidence.location.clone())
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(6.0)
        .fill(kit.c.layer_01)
        .border(1.0, kit.c.border_muted)
        .child(evidence_link(
            format!("evidence/{}", evidence.id),
            &evidence.location,
            "Show in the diff",
            evidence.id.clone(),
            kit,
        ))
        .child(
            text(format!("{} · {}", evidence.kind, evidence.match_text))
                .font(kit.ty.small)
                .color(if evidence.exact {
                    kit.c.text_muted
                } else {
                    kit.c.warning.fg
                }),
        );
    if let Some(note) = &evidence.note {
        card = card.child(prose(note.clone(), kit));
    }
    card.child(panel::excerpt(evidence.excerpt.as_deref(), kit))
}
