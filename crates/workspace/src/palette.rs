//! The command palette: everything that can be done from the current screen, and a search over it.
//! It offers only what the screen itself offers, so it can't be a way around a check.

use docket_domain::decision::Disposition;

use crate::breakdown::Section;
use crate::model::{Command, ReviewTab, ReviewView};
use crate::queue::Queue;
use crate::screen::{BreakdownView, InboxScreen, ReviewScreen, Screen};

/// The most items a palette lists. Typing reaches the others.
const MOST_ITEMS: usize = 100;

/// What choosing an item does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaletteAction {
    Run(Command),
    /// Put the cursor in the note field of the selected finding.
    WriteNote,
    /// Switch between a unified and a split diff.
    ToggleSplit,
    /// Show or hide the decision queue.
    ToggleQueue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteItem {
    pub group: &'static str,
    pub title: String,
    pub detail: Option<String>,
    pub action: PaletteAction,
}

/// The items that match a search, best first. Items of one group are next to each other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaletteResults {
    pub items: Vec<PaletteItem>,
    /// How many more match than are listed.
    pub hidden: usize,
}

impl PaletteResults {
    #[must_use]
    pub fn search(screen: &Screen, queue: &Queue, query: &str) -> Self {
        let words: Vec<Vec<char>> = query
            .split_whitespace()
            .map(|word| word.chars().flat_map(char::to_lowercase).collect())
            .collect();
        let mut groups: Vec<(u32, Vec<(u32, PaletteItem)>)> = Vec::new();
        for item in items(screen, queue) {
            let Some(score) = score(&item, &words) else {
                continue;
            };
            let group = groups
                .iter_mut()
                .find(|(_, members)| members.iter().any(|(_, other)| other.group == item.group));
            if let Some((best, members)) = group {
                *best = score.max(*best);
                members.push((score, item));
            } else {
                groups.push((score, vec![(score, item)]));
            }
        }
        // Both sorts are stable: equal matches stay in the order of the screen.
        groups.sort_by_key(|(best, _)| std::cmp::Reverse(*best));
        let mut items = Vec::new();
        for (_, mut members) in groups {
            members.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            items.extend(members.into_iter().map(|(_, item)| item));
        }
        let hidden = items.len().saturating_sub(MOST_ITEMS);
        items.truncate(MOST_ITEMS);
        Self { items, hidden }
    }
}

/// How well `item` matches: every word has to match its title, or else its detail or group.
fn score(item: &PaletteItem, words: &[Vec<char>]) -> Option<u32> {
    if words.is_empty() {
        return Some(0);
    }
    let title = Letters::new(&item.title);
    let detail = Letters::new(item.detail.as_deref().unwrap_or_default());
    let group = Letters::new(item.group);
    words
        .iter()
        .map(|word| {
            title
                .score(word)
                .map(|score| score + 1)
                .or_else(|| (detail.contains(word) || group.contains(word)).then_some(1))
        })
        .sum()
}

/// A text in lower case, with a note of where its words start.
struct Letters {
    letters: Vec<char>,
    starts: Vec<bool>,
}

impl Letters {
    fn new(text: &str) -> Self {
        let mut letters = Vec::new();
        let mut starts = Vec::new();
        let mut previous = ' ';
        for letter in text.chars() {
            let start = letter.is_alphanumeric()
                && (!previous.is_alphanumeric()
                    || (letter.is_uppercase() && previous.is_lowercase()));
            for (position, lower) in letter.to_lowercase().enumerate() {
                letters.push(lower);
                starts.push(start && position == 0);
            }
            previous = letter;
        }
        Self { letters, starts }
    }

    /// Where `word` appears in one piece.
    fn positions<'a>(&'a self, word: &'a [char]) -> impl Iterator<Item = usize> + 'a {
        self.letters
            .windows(word.len().max(1))
            .enumerate()
            .filter(move |(_, window)| *window == word)
            .map(|(position, _)| position)
    }

    fn contains(&self, word: &[char]) -> bool {
        self.positions(word).next().is_some()
    }

    /// From best to worst: the text starts with the word, one of its words does, it contains the
    /// word, or the word is made of beginnings of its words, as "anag" is of "Analyze again".
    fn score(&self, word: &[char]) -> Option<u32> {
        let whole = self
            .positions(word)
            .map(|position| match (position, self.starts.get(position)) {
                (0, _) => 4,
                (_, Some(true)) => 3,
                _ => 2,
            })
            .max();
        whole.or_else(|| self.matches_beginnings(word).then_some(1))
    }

    fn matches_beginnings(&self, word: &[char]) -> bool {
        if word.len() > self.letters.len() {
            return false;
        }
        // Whether the part of `word` read so far can end just before each position.
        let mut ends = vec![false; self.letters.len() + 1];
        let mut first = true;
        for letter in word {
            let mut next = vec![false; ends.len()];
            // Whether it can end at or before the position, so that a later word may continue it.
            let mut reachable = first;
            for (position, (candidate, start)) in self.letters.iter().zip(&self.starts).enumerate()
            {
                let continues = ends.get(position).copied().unwrap_or_default();
                reachable |= continues;
                if candidate == letter
                    && (continues || (*start && reachable))
                    && let Some(end) = next.get_mut(position + 1)
                {
                    *end = true;
                }
            }
            ends = next;
            first = false;
        }
        ends.contains(&true)
    }
}

fn items(screen: &Screen, queue: &Queue) -> Vec<PaletteItem> {
    match screen {
        Screen::Inbox(inbox) => inbox_items(inbox),
        Screen::Review(review) => {
            let mut items = review_items(review);
            items.extend(queue.rows().filter(|row| !row.current).map(|row| {
                run(
                    "Reviews",
                    row.title.clone(),
                    Some(row.repository.clone()),
                    Command::OpenReview(row.id.clone()),
                )
            }));
            items
        }
    }
}

fn toggle_queue() -> PaletteItem {
    PaletteItem {
        group: "View",
        title: "Show or hide the decision queue".to_owned(),
        detail: None,
        action: PaletteAction::ToggleQueue,
    }
}

fn run(
    group: &'static str,
    title: impl Into<String>,
    detail: Option<String>,
    command: Command,
) -> PaletteItem {
    PaletteItem {
        group,
        title: title.into(),
        detail,
        action: PaletteAction::Run(command),
    }
}

fn inbox_items(inbox: &InboxScreen) -> Vec<PaletteItem> {
    let mut items: Vec<PaletteItem> = inbox
        .reviews
        .iter()
        .map(|review| {
            run(
                "Reviews",
                review.title.clone(),
                Some(format!("{} · {}", review.repository, review.status)),
                Command::OpenReview(review.id.clone()),
            )
        })
        .collect();
    items.push(run(
        "Actions",
        "Open the demo review",
        None,
        Command::OpenDemo,
    ));
    if let Some(selected) = inbox.reviews.iter().find(|review| review.selected) {
        // This only asks. The answer is given in the inbox.
        items.push(run(
            "Actions",
            "Delete the selected review…",
            Some(selected.title.clone()),
            Command::AskToDelete,
        ));
    }
    items.push(toggle_queue());
    items
}

fn review_items(review: &ReviewScreen) -> Vec<PaletteItem> {
    let mut items: Vec<PaletteItem> = review
        .actions
        .iter()
        .map(|(label, command)| run("Review", *label, None, command.clone()))
        .collect();
    items.push(run(
        "Review",
        "Back to all reviews",
        None,
        Command::CloseReview,
    ));
    if let Some(finding) = &review.finding {
        const SELECTED: &str = "Selected finding";
        items.extend(
            review
                .judgements
                .iter()
                .map(|(label, command)| run(SELECTED, *label, None, command.clone())),
        );
        if !finding.evidence.is_empty() {
            items.push(run(
                SELECTED,
                "Show evidence",
                None,
                Command::GoToFirstEvidence,
            ));
        }
        items.push(PaletteItem {
            group: SELECTED,
            title: "Write a note".to_owned(),
            detail: None,
            action: PaletteAction::WriteNote,
        });
        let (label, command) = if review.comment.is_some() {
            ("Close comment", Command::CloseComment)
        } else {
            ("Preview comment", Command::PreviewComment)
        };
        items.push(run(SELECTED, label, None, command));
    }
    items.push(match review.view {
        ReviewView::Breakdown => run("View", "Show the diff", None, Command::ShowDiff),
        ReviewView::Diff => run("View", "Show the breakdown", None, Command::ShowBreakdown),
    });
    items.extend(ReviewTab::ALL.into_iter().map(|tab| {
        run(
            "View",
            format!("Show {}", tab.label().to_lowercase()),
            None,
            Command::ShowTab(tab),
        )
    }));
    if review.view == ReviewView::Diff {
        items.push(PaletteItem {
            group: "View",
            title: "Switch between split and unified diff".to_owned(),
            detail: None,
            action: PaletteAction::ToggleSplit,
        });
    }
    items.push(toggle_queue());
    items.extend(review.findings.iter().map(|finding| {
        let disposition = match finding.disposition {
            Disposition::NeedsInvestigation => "needs investigation",
            other => other.as_str(),
        };
        run(
            "Findings",
            finding.title.clone(),
            Some(format!("{} · {disposition}", finding.severity.as_str())),
            Command::SelectFinding(finding.id.clone()),
        )
    }));
    if let BreakdownView::Ready { sections, .. } = &review.breakdown {
        // The files are listed below, so what is left of them would be there twice.
        let listed = sections
            .iter()
            .filter(|(section, _)| *section != Section::Other);
        items.extend(listed.flat_map(|(_, rows)| rows).map(|row| {
            run(
                "Changes",
                row.name.clone(),
                Some(row.what.clone()),
                Command::OpenItem(row.position),
            )
        }));
    }
    items.extend(review.files.iter().enumerate().map(|(position, file)| {
        run(
            "Files",
            file.path.clone(),
            Some(format!("{} · {}", file.change, file.counts)),
            Command::GoToFile(position),
        )
    }));
    items
}

#[cfg(test)]
mod tests {
    use docket_domain::id::ReviewId;

    use super::*;
    use crate::screen::InboxRow;

    fn inbox(titles: &[&str]) -> Screen {
        Screen::Inbox(InboxScreen {
            reviews: titles
                .iter()
                .enumerate()
                .map(|(position, title)| InboxRow {
                    id: ReviewId::new(format!("review-{position}")).expect("valid"),
                    title: (*title).to_owned(),
                    repository: "atlas".to_owned(),
                    status: "Reviewing",
                    detail: String::new(),
                    selected: position == 0,
                })
                .collect(),
            damaged: 0,
            deleting: None,
            notice: None,
        })
    }

    fn titles(screen: &Screen, query: &str) -> Vec<String> {
        PaletteResults::search(screen, &Queue::default(), query)
            .items
            .into_iter()
            .map(|item| item.title)
            .collect()
    }

    #[test]
    fn without_a_search_everything_is_listed_in_order() {
        assert_eq!(
            titles(&inbox(&["Beta", "Alpha"]), "  "),
            [
                "Beta",
                "Alpha",
                "Open the demo review",
                "Delete the selected review…",
                "Show or hide the decision queue"
            ]
        );
        assert_eq!(
            titles(&inbox(&[]), ""),
            ["Open the demo review", "Show or hide the decision queue"]
        );
    }

    #[test]
    fn better_matches_come_first() {
        let screen = inbox(&["Analyze again", "Bandage", "Big agenda", "Agent"]);
        assert_eq!(
            titles(&screen, "AG"),
            [
                "Agent",
                "Analyze again",
                "Big agenda",
                "Bandage",
                // Only its detail matches: the title of the selected review.
                "Delete the selected review…"
            ]
        );
    }

    #[test]
    fn beginnings_of_words_match_but_scattered_letters_do_not() {
        let screen = inbox(&["Analyze again", "src/api/updateProject.ts"]);
        assert_eq!(titles(&screen, "anag"), ["Analyze again"]);
        assert_eq!(titles(&screen, "aprts"), ["src/api/updateProject.ts"]);
        assert_eq!(titles(&screen, "nlz"), [""; 0]);
        assert_eq!(titles(&screen, "agan"), [""; 0]);
    }

    #[test]
    fn every_word_has_to_match_somewhere() {
        let screen = inbox(&["Fix login", "Fix logout"]);
        assert_eq!(titles(&screen, "login atlas"), ["Fix login"]);
        assert_eq!(titles(&screen, "login elsewhere"), [""; 0]);
    }

    #[test]
    fn the_group_of_the_best_match_comes_first_and_stays_together() {
        let screen = inbox(&["Undo delete", "Redo"]);
        let results = PaletteResults::search(&screen, &Queue::default(), "de");
        let found: Vec<(&str, &str)> = results
            .items
            .iter()
            .map(|item| (item.group, item.title.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Actions", "Delete the selected review…"),
                ("Actions", "Open the demo review"),
                ("Reviews", "Undo delete"),
                ("View", "Show or hide the decision queue"),
            ]
        );
    }

    #[test]
    fn a_long_list_is_cut_but_searched_whole() {
        let names: Vec<String> = (0..150).map(|number| format!("Change {number}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let screen = inbox(&names);
        let all = PaletteResults::search(&screen, &Queue::default(), "");
        assert_eq!((all.items.len(), all.hidden), (100, 53));
        assert_eq!(titles(&screen, "149"), ["Change 149"]);
    }

    #[test]
    fn deleting_goes_through_the_question() {
        let results = PaletteResults::search(&inbox(&["Beta"]), &Queue::default(), "delete");
        assert_eq!(
            results.items.first().map(|item| &item.action),
            Some(&PaletteAction::Run(Command::AskToDelete))
        );
    }
}
