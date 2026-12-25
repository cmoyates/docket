//! The decision queue, beside every screen: a card for each open review, a line for each
//! completed one.

use docket_domain::finding::Severity;
use docket_workspace::{Command, Queue, QueueRow, QueueSection};
use rune::{El, ScrollSpec, col, oklch, row, text};
use rune_kit_core::Kit;

use super::widgets::{detail, heading, severity_colors};
use crate::app::{HostState, QUEUE, review_key};
use crate::columns;

/// How many severities fit on a card, if one of them is critical. The others are counted together.
const MOST_WITH_CRITICAL: usize = 3;

pub(crate) fn view(queue: &Queue, kit: &Kit) -> El {
    let waiting = match queue.undecided {
        0 => "All clear".to_owned(),
        count => format!("{count} to decide"),
    };
    let header = row()
        .key("queue/header")
        .w_full()
        .h(76.0)
        .px(20.0)
        .gap(8.0)
        .items_center()
        .child(heading("Decision queue", kit).grow(1.0))
        .child(detail(waiting, kit).key("queue/waiting").role("status"));
    let list = col()
        .key(QUEUE)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(8.0)
        .pb(16.0)
        .gap(20.0)
        .scroll(ScrollSpec::default());
    let list = if queue.sections.is_empty() {
        list.child(detail("Reviews you open wait here.", kit).px(12.0))
    } else {
        list.children(
            queue
                .sections
                .iter()
                .map(|(kind, rows)| section(*kind, rows, kit)),
        )
    };
    col()
        .key("queue/sidebar")
        .w(columns::QUEUE)
        .h_full()
        .fill(kit.c.layer_01)
        .border_sides([0.0, 1.0, 0.0, 0.0], kit.c.border_muted)
        .child(header)
        .child(list)
}

fn section(kind: QueueSection, rows: &[QueueRow], kit: &Kit) -> El {
    let label = kind.label();
    col()
        .key(format!("queue/{label}"))
        .role("listbox")
        .label(label)
        .w_full()
        .gap(4.0)
        .child(detail(label, kit).px(12.0).pb(4.0))
        .children(rows.iter().map(|review| {
            if kind == QueueSection::Completed {
                line(review, kit)
            } else {
                card(review, kit)
            }
        }))
}

/// What cards and lines share: pressing one opens its review.
fn entry(review: &QueueRow, kit: &Kit) -> El {
    let id = review.id.clone();
    let entry = col()
        .key(review_key(&review.id))
        .role("option")
        .checked(review.current)
        .focusable(true)
        .w_full()
        .px(12.0)
        .radius(8.0)
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| {
            state.dispatch(Command::OpenReview(id.clone()));
        });
    if review.current {
        entry.fill(kit.c.layer_03)
    } else {
        entry
    }
}

fn card(review: &QueueRow, kit: &Kit) -> El {
    let fits = match review.undecided.first() {
        Some((Severity::Critical, _)) => MOST_WITH_CRITICAL,
        _ => review.undecided.len(),
    };
    let shown = review.undecided.iter().take(fits);
    let mut waiting: Vec<(String, _)> = shown
        .map(|(severity, count)| {
            (
                format!("{count} {}", severity.as_str()),
                severity_colors(*severity, kit).fg,
            )
        })
        .collect();
    let others: usize = review
        .undecided
        .iter()
        .skip(fits)
        .map(|(_, count)| count)
        .sum();
    if others > 0 {
        waiting.push((format!("+{others}"), kit.c.text_muted));
    }
    if let Some(note) = review.note {
        waiting.push((note.to_owned(), kit.c.text_muted));
    }
    let facts: Vec<&str> = waiting.iter().map(|(words, _)| words.as_str()).collect();
    entry(review, kit)
        .label(format!(
            "{} {} {} {}",
            review.repository,
            review.aside,
            review.title,
            facts.join(" ")
        ))
        .py(10.0)
        .gap(5.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(tile(&review.repository, kit))
                .child(
                    detail(review.repository.clone(), kit)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(detail(review.aside.clone(), kit)),
        )
        .child(
            text(review.title.clone())
                .font(kit.ty.ui_medium)
                .color(kit.c.text_base)
                .truncate(),
        )
        .child(
            row().w_full().gap(10.0).children(
                waiting
                    .into_iter()
                    .map(|(words, color)| text(words).font(kit.ty.small_medium).color(color)),
            ),
        )
}

fn line(review: &QueueRow, kit: &Kit) -> El {
    entry(review, kit)
        .label(format!(
            "{} {} {}",
            review.title, review.aside, review.repository
        ))
        .h(36.0)
        .justify_center()
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(tile(&review.repository, kit))
                .child(
                    text(review.title.clone())
                        .font(kit.ty.ui)
                        .color(kit.c.text_muted)
                        .truncate()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(detail(review.aside.clone(), kit)),
        )
}

/// A square in a colour of the repository's own, to tell repositories apart at a glance. Their
/// names say the same.
fn tile(repository: &str, kit: &Kit) -> El {
    let hue = repository
        .bytes()
        .fold(0_u16, |hue, byte| (hue * 31 + u16::from(byte)) % 360);
    let color = oklch(0.65, 0.13, f32::from(hue));
    row()
        .w(14.0)
        .h(14.0)
        .center()
        .radius(4.0)
        .fill(kit.alpha(color, 0.22))
        .child(row().w(6.0).h(6.0).radius(2.0).fill(color))
}
