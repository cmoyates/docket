//! V03.1: the smallest native Rune view (text and flex layout), before the bridge exists.

use rune::tok::{self, type_};
use rune::{Cx, El, col, text};

/// Stateless for now; Rune still needs a state type to own.
#[derive(Debug, Default)]
pub struct HelloState;

/// A full-window panel with a title and subtitle, centred.
#[must_use]
pub fn view(_state: &HelloState, cx: &mut Cx<HelloState>) -> El {
    let theme = tok::theme(cx.system_dark());
    col()
        .key("hello/panel")
        .w_full()
        .h_full()
        .center()
        .gap(8.0)
        .fill(theme.bg)
        .child(
            text("Docket")
                .key("hello/title")
                .font(type_::TITLE)
                .color(theme.text),
        )
        .child(
            text("Native Rune proof of concept")
                .key("hello/subtitle")
                .color(theme.text_secondary),
        )
}
