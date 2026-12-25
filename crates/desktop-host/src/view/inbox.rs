//! The list of reviews.

use docket_workspace::{Command, InboxRow, InboxScreen};
use rune::{El, ScrollSpec, col, row, text};
use rune_kit_core::{ButtonVariant, Kit};

use super::widgets::{centered, command_button, detail, heading, key_hints, notice, prose};
use crate::app::HostState;

pub(crate) fn view(inbox: &InboxScreen, kit: &Kit) -> El {
    let header = row()
        .key("inbox/header")
        .w_full()
        .h(76.0)
        .px(28.0)
        .items_center()
        .fill(kit.c.layer_01)
        .child(heading("Reviews", kit).grow(1.0))
        .child(command_button(
            "open-demo",
            "Open the demo review",
            Command::OpenDemo,
            ButtonVariant::Contrast,
            kit,
        ));
    let mut screen = col().w_full().h_full().child(header);
    if let Some(problem) = &inbox.notice {
        screen = screen.child(notice(problem, kit));
    }
    if let Some(title) = &inbox.deleting {
        screen = screen.child(confirm_delete(title, kit));
    }
    if inbox.damaged > 0 {
        screen = screen.child(
            detail(
                format!(
                    "{} reviews can't be read and are not listed.",
                    inbox.damaged
                ),
                kit,
            )
            .px(28.0)
            .py(12.0),
        );
    }
    let content = if inbox.reviews.is_empty() {
        centered(
            "No reviews yet",
            "Open the demo review, or start Docket with --repository and --head.",
            kit,
        )
    } else {
        col()
            .key("inbox/list")
            .role("listbox")
            .label("Reviews")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(28.0)
            .py(20.0)
            .gap(8.0)
            .children(inbox.reviews.iter().map(|review| review_row(review, kit)))
            .scroll(ScrollSpec::default())
    };
    screen.child(content).child(key_hints(
        "j/k select · Return open · d demo · x delete · q queue · ⌘/Ctrl+K commands",
        kit,
    ))
}

fn confirm_delete(title: &str, kit: &Kit) -> El {
    let question =
        format!("Delete “{title}” with its findings, decisions and history from this machine?");
    row()
        .key("inbox/confirm-delete")
        .role("alert")
        .label(question.clone())
        .w_full()
        .px(28.0)
        .py(14.0)
        .gap(12.0)
        .items_center()
        .fill(kit.c.warning.bg)
        .child(prose(question, kit).grow(1.0).min_w(0.0))
        .child(command_button(
            "delete/keep",
            "Keep",
            Command::KeepReview,
            ButtonVariant::Neutral,
            kit,
        ))
        .child(command_button(
            "delete/confirm",
            "Delete",
            Command::ConfirmDelete,
            ButtonVariant::Danger,
            kit,
        ))
}

fn review_row(review: &InboxRow, kit: &Kit) -> El {
    let id = review.id.clone();
    row()
        .key(format!("inbox/{id}"))
        .role("option")
        .label(format!(
            "{} {} · {} {}",
            review.title, review.repository, review.detail, review.status
        ))
        .checked(review.selected)
        .focusable(true)
        .w_full()
        .px(18.0)
        .py(14.0)
        .gap(18.0)
        .items_center()
        .radius(8.0)
        .fill(if review.selected {
            kit.c.layer_02
        } else {
            kit.c.bg_base
        })
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| {
            state.dispatch(Command::OpenReview(id.clone()));
        })
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(review.title.clone())
                        .font(kit.ty.ui_medium)
                        .color(kit.c.text_base)
                        .truncate(),
                )
                .child(detail(
                    format!("{} · {}", review.repository, review.detail),
                    kit,
                )),
        )
        .child(detail(review.status, kit))
}
