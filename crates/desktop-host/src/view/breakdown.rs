//! What the change does, item by item. The diff is one step behind it.

use docket_workspace::{BreakdownRow, BreakdownView, Command, ReviewScreen, Section};
use rune::{El, ScrollSpec, col, row, text};
use rune_kit_core::Kit;

use super::widgets::{centered, detail, finding_row, heading};
use crate::app::{BREAKDOWN, HostState, card_key, item_key};

/// Wider lines are hard to read.
const MAX_WIDTH: f32 = 860.0;

pub(crate) fn view(review: &ReviewScreen, kit: &Kit) -> El {
    let (sections, hidden) = match &review.breakdown {
        BreakdownView::Reading => {
            return centered("Reading the change", "This takes a moment.", kit)
                .key("breakdown/reading");
        }
        BreakdownView::Impossible => {
            return centered(
                "This change can't be broken down",
                "Its source can't be read. Findings and decisions are still here.",
                kit,
            )
            .key("breakdown/impossible");
        }
        BreakdownView::Ready { sections, hidden } => (sections, *hidden),
    };
    let mut content = col()
        .w_full()
        .max_w(MAX_WIDTH)
        .gap(44.0)
        .child(introduction(review, kit))
        .children(
            sections
                .iter()
                .map(|(kind, rows)| section(*kind, rows, kit)),
        );
    if hidden > 0 {
        content = content.child(
            detail(
                format!("{hidden} more changes are not listed. The diff has all of them."),
                kit,
            )
            .key("breakdown/hidden"),
        );
    }
    col()
        .key(BREAKDOWN)
        .role("region")
        .label("What changed")
        .w_full()
        .h_full()
        .px(40.0)
        .py(36.0)
        .items_center()
        .child(content)
        .scroll(ScrollSpec::default())
}

fn introduction(review: &ReviewScreen, kit: &Kit) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(heading("What changed", kit))
        .children(
            review
                .summary
                .first()
                .map(|facts| detail(facts.clone(), kit)),
        )
        .child(
            detail(
                "From comparing syntax trees. Docket reads names and not meanings, and ran nothing.",
                kit,
            )
            .wrap()
            .w_full(),
        )
}

fn section(kind: Section, rows: &[BreakdownRow], kit: &Kit) -> El {
    let title = kind.title();
    col()
        .key(format!("breakdown/{title}"))
        .role("group")
        .label(title)
        .w_full()
        .gap(12.0)
        .child(
            col()
                .w_full()
                .gap(4.0)
                .pb(4.0)
                .child(
                    text(format!("{title} ({})", rows.len()))
                        .font(kit.ty.ui_medium)
                        .color(kit.c.text_base)
                        .role("heading")
                        .level(3),
                )
                .child(detail(kind.explanation(), kit).wrap().w_full()),
        )
        .children(rows.iter().map(|item| card(item, kit)))
}

/// An item, with what was found there below it.
fn card(item: &BreakdownRow, kit: &Kit) -> El {
    let mut card = col()
        .key(card_key(item.position))
        .w_full()
        .radius(8.0)
        .fill(kit.c.bg_base)
        .border(
            1.0,
            if item.selected {
                kit.c.border_focus
            } else {
                kit.c.border_muted
            },
        )
        .child(summary(item, kit));
    if !item.findings.is_empty() {
        card = card.child(
            col().w_full().px(12.0).pb(12.0).gap(8.0).children(
                item.findings
                    .iter()
                    .map(|finding| finding_row("breakdown/finding", finding, kit)),
            ),
        );
    }
    card
}

fn summary(item: &BreakdownRow, kit: &Kit) -> El {
    let position = item.position;
    let mut spoken = vec![item.name.as_str(), &item.what];
    spoken.extend(item.effects.iter().map(String::as_str));
    // A file is its own place. Saying it twice helps nobody.
    let location = (item.location != item.name).then_some(item.location.as_str());
    spoken.extend(location);
    let line = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            text(item.name.clone())
                .font(kit.ty.mono)
                .color(kit.c.text_base)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(
            detail(item.what.clone(), kit)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    col()
        .key(item_key(position))
        .role("button")
        .label(spoken.join(" "))
        .description("Show in the diff")
        .checked(item.selected)
        .focusable(true)
        .w_full()
        .px(18.0)
        .py(16.0)
        .gap(8.0)
        .radius(8.0)
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| state.dispatch(Command::OpenItem(position)))
        .child(line)
        .children(item.effects.iter().map(|effect| {
            text(effect.clone())
                .font(kit.ty.body)
                .color(kit.c.text_base)
                .wrap()
                .w_full()
        }))
        .children(location.map(|place| detail(place, kit).truncate()))
}
