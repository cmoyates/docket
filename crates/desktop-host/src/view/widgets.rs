//! Pieces that several screens share.

use docket_domain::decision::Disposition;
use docket_domain::finding::{Severity, Support};
use docket_domain::id::EvidenceId;
use docket_workspace::{Command, FindingRow, Notice};
use rune::{El, col, row, text};
use rune_kit_core::{Button, ButtonVariant, Kit, StateColors};

use crate::app::HostState;

/// A paragraph that wraps, and that people can select.
pub(crate) fn prose(words: impl Into<String>, kit: &Kit) -> El {
    text(words.into())
        .font(kit.ty.body)
        .color(kit.c.text_base)
        .wrap()
        .selectable(true)
        .w_full()
}

/// Secondary text on one line.
pub(crate) fn detail(words: impl Into<String>, kit: &Kit) -> El {
    text(words.into())
        .font(kit.ty.small)
        .color(kit.c.text_muted)
}

pub(crate) fn heading(words: impl Into<String>, kit: &Kit) -> El {
    text(words.into())
        .font(kit.ty.ui_medium)
        .color(kit.c.text_base)
        .role("heading")
        .level(2)
}

/// A small label in a colour. The words carry the meaning; the colour only repeats it.
pub(crate) fn badge(words: &str, colors: &StateColors, kit: &Kit) -> El {
    row()
        .px(6.0)
        .py(1.0)
        .radius(4.0)
        .fill(colors.bg)
        .border(1.0, colors.border)
        .child(text(words).font(kit.ty.small_medium).color(colors.fg))
}

pub(crate) fn command_button(
    key: impl Into<String>,
    label: impl Into<String>,
    command: Command,
    variant: ButtonVariant,
    kit: &Kit,
) -> El {
    Button::new(label)
        .variant(variant)
        .on_press(move |state: &mut HostState| state.dispatch(command.clone()))
        .build(kit)
        .key(key.into())
}

pub(crate) const fn severity_colors(severity: Severity, kit: &Kit) -> &StateColors {
    match severity {
        Severity::Critical | Severity::High => &kit.c.danger,
        Severity::Medium => &kit.c.warning,
        Severity::Low | Severity::Info => &kit.c.info,
    }
}

/// One finding in a list. Pressing it selects it and shows its evidence.
pub(crate) fn finding_row(scope: &str, finding: &FindingRow, kit: &Kit) -> El {
    let id = finding.id.clone();
    let decision = match finding.disposition {
        Disposition::Undecided => "undecided",
        Disposition::Accepted => "accepted",
        Disposition::Rejected => "rejected",
        Disposition::NeedsInvestigation => "needs investigation",
    };
    let support = match finding.support {
        Support::Linked => "cites code",
        Support::Approximate => "approximate",
        Support::Unsupported => "unsupported suggestion",
    };
    let severity = finding.severity.as_str();
    row()
        .key(format!("{scope}/{id}"))
        .role("option")
        .label(format!(
            "{severity} {} {support} · {decision}",
            finding.title
        ))
        .checked(finding.selected)
        .focusable(true)
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .radius(6.0)
        .fill(if finding.selected {
            kit.c.layer_02
        } else {
            kit.c.bg_base
        })
        .hover(kit.c.hover)
        .on_press(move |state: &mut HostState| {
            state.dispatch(Command::SelectFinding(id.clone()));
        })
        .child(badge(severity, severity_colors(finding.severity, kit), kit))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(finding.title.clone())
                        .font(kit.ty.ui_medium)
                        .color(kit.c.text_base)
                        .wrap()
                        .w_full(),
                )
                .child(detail(format!("{support} · {decision}"), kit)),
        )
}

/// A link that shows evidence in the diff. It is taller than its text, to be easy to hit.
pub(crate) fn evidence_link(
    key: String,
    words: &str,
    description: &str,
    evidence: EvidenceId,
    kit: &Kit,
) -> El {
    row()
        .key(key)
        .role("link")
        .label(words)
        .description(description)
        .focusable(true)
        .min_h(24.0)
        .min_w(24.0)
        .items_center()
        .on_press(move |state: &mut HostState| {
            state.dispatch(Command::GoToEvidence(evidence.clone()));
        })
        .child(
            text(words)
                .font(kit.ty.small_medium)
                .color(kit.c.text_accent)
                .wrap()
                .shrink()
                .min_w(0.0),
        )
}

pub(crate) fn notice(notice: &Notice, kit: &Kit) -> El {
    row()
        .key("notice")
        .role("alert")
        .label(notice.message.clone())
        .w_full()
        .px(24.0)
        .py(12.0)
        .gap(18.0)
        .items_center()
        .fill(kit.c.danger.bg)
        .child(
            text(notice.message.clone())
                .font(kit.ty.body)
                .color(kit.c.danger.fg)
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(detail(format!("Reference {}", notice.reference), kit).selectable(true))
        .child(command_button(
            "notice/dismiss",
            "Dismiss",
            Command::DismissNotice,
            ButtonVariant::Ghost,
            kit,
        ))
}

pub(crate) fn centered(title: &str, explanation: &str, kit: &Kit) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(12.0)
        .padding(40.0)
        .child(heading(title, kit))
        .child(
            text(explanation)
                .font(kit.ty.body)
                .color(kit.c.text_muted)
                .wrap(),
        )
}

/// The keys that matter here.
pub(crate) fn key_hints(hints: &str, kit: &Kit) -> El {
    row()
        .key("key-hints")
        .w_full()
        .h(36.0)
        .px(24.0)
        .items_center()
        .fill(kit.c.layer_01)
        .child(detail(hints, kit).truncate().grow(1.0).min_w(0.0))
}
