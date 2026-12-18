//! Spike (ADR 0003): `rune-embed` driven by JSON commands, headless, as the bridge will drive it.

use rune::Key;
use rune_embed::{EmbedEvent, NodeId};
use support::{command, host, last_input, press, typed};

#[cfg(test)]
mod support {
    use rune::{Env, Key, KeyEvent, Mods};
    use rune_embed::{EmbedEvent, HeadlessEmbed, parse_command_json};

    const TREE: &str = r#"{"cmd":"replace_tree","tree":{"id":1,"kind":"col","props":{"w_full":true,"h_full":true},"children":[
      {"id":2,"kind":"box","key":"increment","props":{"w":120,"h":32,"on_press":true,"role":"button"},"children":[
        {"id":3,"kind":"text","props":{"text":"Increment"}}]},
      {"id":4,"kind":"text_input","key":"name","props":{"w":240,"h":32,"value":"","on_input":true,"on_focus":true,"single_line":true}}
    ]}}"#;

    pub(super) fn host() -> HeadlessEmbed {
        let mut host = HeadlessEmbed::new((400.0, 200.0), Env::new(false, 1.0));
        host.dispatch(parse_command_json(TREE).expect("valid command"))
            .expect("tree applies");
        host.frame(0.0);
        host
    }

    pub(super) fn command(json: &str, host: &mut HeadlessEmbed) {
        host.dispatch(parse_command_json(json).expect("valid command"))
            .expect("command applies");
        host.frame(1.0 / 60.0);
    }

    pub(super) fn press(host: &mut HeadlessEmbed, key: Key) {
        host.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        host.frame(1.0 / 60.0);
    }

    pub(super) fn typed(host: &mut HeadlessEmbed, text: &str) {
        press(host, Key::Text(text.into()));
    }

    pub(super) fn last_input(host: &HeadlessEmbed) -> (String, u64, usize, usize) {
        host.drain_events()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                EmbedEvent::Input {
                    value,
                    seq,
                    anchor,
                    focus,
                    ..
                } => Some((value, seq, anchor, focus)),
                _ => None,
            })
            .expect("an input event")
    }
}

#[test]
#[ignore = "rune-embed 5ddf099 memo re-keys nodes to embed:m:<id>; see ADR 0003 open issue"]
fn a_click_on_a_pressable_node_reports_its_id_and_key() {
    let mut host = host();
    host.click_node(NodeId(2));
    host.frame(1.0 / 60.0);
    let events = host.drain_events();
    assert!(
        events.contains(&EmbedEvent::Press {
            id: NodeId(2),
            key: Some("increment".into()),
        }),
        "{events:?} rect={:?}",
        host.node_rect(NodeId(2))
    );
}

#[test]
fn a_patch_updates_text_without_replacing_the_tree() {
    let mut host = host();
    let rect_before = host.node_rect(NodeId(2));
    let sibling_version = host.store().subtree_version(NodeId(4));
    command(
        r#"{"cmd":"patch","ops":[{"op":"set_text","id":3,"text":"Clicked 1×"}]}"#,
        &mut host,
    );
    assert_eq!(host.node_rect(NodeId(2)), rect_before);
    assert_eq!(host.store().subtree_version(NodeId(4)), sibling_version);
    assert_eq!(
        host.store()
            .props_of(NodeId(3))
            .and_then(|props| props.text.as_deref()),
        Some("Clicked 1×")
    );
}

#[test]
fn an_acknowledged_echo_keeps_the_caret_where_the_user_left_it() {
    let mut host = host();
    host.click_node(NodeId(4));
    typed(&mut host, "a");
    typed(&mut host, "c");
    press(&mut host, Key::Left);
    typed(&mut host, "b");
    let (value, seq, anchor, focus) = last_input(&host);
    assert_eq!((value.as_str(), anchor, focus), ("abc", 2, 2));

    // The model echoes the same value back, acknowledging the latest keystroke.
    command(
        &format!(
            r#"{{"cmd":"patch","ops":[{{"op":"set_value","id":4,"value":"abc","ack_seq":{seq}}}]}}"#
        ),
        &mut host,
    );
    typed(&mut host, "X");
    let (value, ..) = last_input(&host);
    assert_eq!(value, "abXc", "typing continues at the caret, not the end");
}
