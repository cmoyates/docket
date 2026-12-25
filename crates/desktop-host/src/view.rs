//! Docket's screens as Rune elements. No decision is made here: every word and every available
//! action comes from the screen.

mod breakdown;
mod inbox;
mod palette;
mod panel;
mod review;
mod widgets;

use docket_workspace::Screen;
use rune::{Cx, El, col};
use rune_kit_core::Kit;

use crate::app::HostState;

pub(crate) fn view(state: &HostState, cx: &mut Cx<HostState>) -> El {
    let kit = Kit::neutral(state.dark.unwrap_or_else(|| cx.system_dark()));
    let content = match state.screen() {
        Ok(Screen::Inbox(inbox)) => inbox::view(&inbox, &kit),
        Ok(Screen::Review(review)) => review::view(state, &review, &kit),
        Err(problem) => widgets::centered("Docket can't open its data", problem, &kit),
    };
    col()
        .key("docket")
        .w_full()
        .h_full()
        .fill(kit.c.bg_deep)
        .child(content)
        .children(palette::layers(state, &kit))
}
