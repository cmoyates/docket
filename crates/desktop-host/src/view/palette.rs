//! The command palette, above everything else.

use docket_workspace::PaletteItem;
use rune::{El, ScrollSpec, Tx, col, row, text};
use rune_kit_core::{Dialog, Keybind, Kit, TextInput};

use super::widgets::detail;
use crate::app::{HostState, shortcut_for};
use crate::palette::{Palette, RESULTS, SEARCH_FIELD, item_key};

const WIDTH: f32 = 620.0;
/// Fixed, so that the search field stays where it is while the results change.
const HEIGHT: f32 = 440.0;

pub(crate) fn layers(state: &HostState, kit: &Kit) -> Vec<El> {
    let mut layers = Vec::new();
    let Some(palette) = &state.palette else {
        return layers;
    };
    let results = state.palette_results();
    let selected = palette.selected_position(&results.items);
    let mut content =
        col()
            .w_full()
            .h_full()
            .child(search(palette, selected, results.items.is_empty(), kit));
    content = if results.items.is_empty() {
        content.child(
            col()
                .key("palette/empty")
                .role("status")
                .label("Nothing matches")
                .w_full()
                .grow(1.0)
                .center()
                .child(detail("Nothing matches", kit)),
        )
    } else {
        content.child(list(&results.items, selected, kit))
    };
    if results.hidden > 0 {
        content = content.child(row().key("palette/hidden").w_full().px(16.0).py(8.0).child(
            detail(format!("{} more. Type to find them.", results.hidden), kit),
        ));
    }
    Dialog::new("palette", "Command palette")
        .open(true)
        .header(false)
        .width(WIDTH)
        .height(HEIGHT)
        .on_close(HostState::close_palette)
        .child(content)
        .build(kit, &mut layers);
    layers
}

fn search(palette: &Palette, selected: usize, nothing_found: bool, kit: &Kit) -> El {
    row()
        .w_full()
        .px(8.0)
        .py(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], kit.c.border_muted)
        .child(
            TextInput::new(&palette.search)
                .label("Search commands, findings and files")
                .placeholder("Type a command, or search…")
                .plain()
                .height(36.0)
                .width(None)
                .active_descendant((!nothing_found).then(|| item_key(selected)))
                .on_edit(|state: &mut HostState| {
                    &mut state.palette.get_or_insert_with(Palette::default).search
                })
                .on_change(HostState::palette_searched)
                .on_key_preview(HostState::palette_key)
                .on_submit(HostState::run_selected)
                .build(kit)
                .key(SEARCH_FIELD),
        )
}

fn list(items: &[PaletteItem], selected: usize, kit: &Kit) -> El {
    let mut list = col()
        .key(RESULTS)
        .role("listbox")
        .label("Results")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(8.0)
        .gap(2.0);
    let mut group = None;
    for (position, item) in items.iter().enumerate() {
        if group != Some(item.group) {
            group = Some(item.group);
            // Each result repeats its group in its own name.
            list = list.child(
                detail(item.group, kit)
                    .key(format!("palette/group-{}", item.group))
                    .a11y_hidden()
                    .px(8.0)
                    .pt(8.0)
                    .pb(4.0),
            );
        }
        list = list.child(result(item, position, position == selected, kit));
    }
    list.scroll(ScrollSpec::default())
}

fn result(item: &PaletteItem, position: usize, selected: bool, kit: &Kit) -> El {
    let action = item.action.clone();
    // A name starts with the visible text, so that people can say what they see.
    let name = match &item.detail {
        Some(words) => format!("{} {words} · {}", item.title, item.group),
        None => format!("{} · {}", item.title, item.group),
    };
    let mut line = row()
        .key(item_key(position))
        .role("option")
        .label(name)
        .checked(selected)
        .w_full()
        .min_h(34.0)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(6.0)
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState, tx: &mut Tx| {
            state.run_from_palette(action.clone(), tx);
        })
        .child(
            text(item.title.clone())
                .font(kit.ty.body)
                .color(kit.c.text_base)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if selected {
        line = line.fill(kit.c.layer_03);
    }
    if let Some(words) = &item.detail {
        line = line.child(detail(words.clone(), kit).truncate().max_w(240.0));
    }
    if let Some(key) = shortcut_for(&item.action) {
        line = line.child(Keybind::new(&[key]).build(kit).a11y_hidden());
    }
    line
}
