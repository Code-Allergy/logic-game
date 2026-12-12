//! Finding a part in the parts bar: its finder (the Find chip, or `/`)
//! holds the search box, the Pinned shelf and the Recent shelf, in the
//! place of the family tabs (`hud::parts_bar_system` draws them).
//!
//! ## Keys
//!
//! A part is named by a palette key, which is what the settings keep for
//! the two shelves (`crate::settings::Settings::pinned_parts` and
//! `recent_parts`): `kind:NAME` for a primitive (its
//! [`GateKind::display_name`], so a pinned AND is placed at whatever
//! width the bar is set to), `saved:NAME` for a saved workspace and
//! `demo:ID` for a demo or gallery item. A key whose part is gone (a
//! deleted workspace) is skipped when the shelf is shown, and kept.
//!
//! ## Search
//!
//! The query is matched against each part's name, its other name (`NAND`
//! for "NAND gate", `D-LATCH` for "D latch") and its category (the
//! parts bar's tab, or a gallery category), ignoring case. Each word of
//! the query must match; a part's rank is that of its worst word
//! ([`Match`], best first): the whole name, the start of the name, the
//! start of a word of it, inside it, the category, then a word one typo
//! away (one letter wrong, missing, extra or two swapped; words of four
//! letters or more). Equal ranks keep the bar's order.

use crate::sim::GateKind;

/// A shelf of the parts bar besides the family tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartShelf {
    /// The parts the player pinned (right-click a slot).
    Pinned,
    /// The parts placed most recently.
    Recent,
}

impl PartShelf {
    pub const ALL: [PartShelf; 2] = [PartShelf::Pinned, PartShelf::Recent];

    pub fn title(self) -> &'static str {
        match self {
            PartShelf::Pinned => "Pinned",
            PartShelf::Recent => "Recent",
        }
    }

    /// What the shelf says while it is empty.
    pub fn empty_text(self) -> &'static str {
        match self {
            PartShelf::Pinned => "Nothing pinned yet: right-click a part to pin it here.",
            PartShelf::Recent => "Parts you place show up here.",
        }
    }
}

/// How well a word of the query matches a part, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Match {
    Exact,
    Prefix,
    WordPrefix,
    Inside,
    Category,
    Typo,
}

/// The palette key of a primitive kind.
pub fn kind_key(kind: &GateKind) -> String {
    format!("kind:{}", kind.display_name())
}

/// The palette key of a saved workspace.
pub fn saved_key(name: &str) -> String {
    format!("saved:{name}")
}

/// The palette key of a demo or gallery item.
pub fn demo_key(id: &str) -> String {
    format!("demo:{id}")
}

/// What a part is searched by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Searchable<'a> {
    pub name: &'a str,
    /// Another name (a kind's short name); may be empty.
    pub alias: &'a str,
    pub category: &'a str,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

/// Whether `a` and `b` are at most one edit apart (a letter changed,
/// added or removed, or two neighbours swapped).
pub fn one_typo(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a == b {
        return true;
    }
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    match long.len() - short.len() {
        0 => {
            let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
            diff.len() == 1
                || (diff.len() == 2
                    && diff[1] == diff[0] + 1
                    && a[diff[0]] == b[diff[1]]
                    && a[diff[1]] == b[diff[0]])
        }
        1 => {
            let i = (0..short.len())
                .find(|&i| short[i] != long[i])
                .unwrap_or(short.len());
            short[i..] == long[i + 1..]
        }
        _ => false,
    }
}

/// How one lower-case query `word` matches `part`, if it does.
fn match_word(word: &str, part: &Searchable) -> Option<Match> {
    let name = part.name.to_lowercase();
    let alias = part.alias.to_lowercase();
    let category = part.category.to_lowercase();
    let names = [name.as_str(), alias.as_str()];
    let found = |m: Match, test: &dyn Fn(&str) -> bool| names.iter().any(|n| test(n)).then_some(m);
    found(Match::Exact, &|n| n == word)
        .or_else(|| found(Match::Prefix, &|n| n.starts_with(word)))
        .or_else(|| {
            found(Match::WordPrefix, &|n| {
                words(n).any(|w| w.starts_with(word))
            })
        })
        .or_else(|| found(Match::Inside, &|n| n.contains(word)))
        .or_else(|| {
            words(&category)
                .any(|w| w.starts_with(word))
                .then_some(Match::Category)
        })
        .or_else(|| {
            let len = word.chars().count();
            (len >= 4).then_some(())?;
            // Against a whole word, or its start as long as the query.
            let near = |w: &str| {
                let start: String = w.chars().take(len).collect();
                one_typo(word, w) || one_typo(word, &start)
            };
            found(Match::Typo, &|n| words(n).any(near))
        })
}

/// How `query` matches `part`: its worst word's match, or `None` when a
/// word does not match (an empty query matches nothing).
pub fn match_part(query: &str, part: &Searchable) -> Option<Match> {
    let query = query.to_lowercase();
    let mut worst = None;
    for word in query.split_whitespace() {
        let m = match_word(word, part)?;
        worst = worst.max(Some(m));
    }
    worst
}

/// The indices of the `parts` that match `query`, best first (equal
/// matches in their order).
pub fn search(query: &str, parts: &[Searchable]) -> Vec<usize> {
    let mut found: Vec<(Match, usize)> = parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match_part(query, p).map(|m| (m, i)))
        .collect();
    found.sort_by_key(|(m, i)| (*m, *i));
    found.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part<'a>(name: &'a str, alias: &'a str, category: &'a str) -> Searchable<'a> {
        Searchable {
            name,
            alias,
            category,
        }
    }

    fn parts() -> Vec<Searchable<'static>> {
        vec![
            part("AND gate", "AND", "Logic"),
            part("NAND gate", "NAND", "Logic"),
            part("Register", "REGISTER", "Memory"),
            part("D latch", "D-LATCH", "Memory"),
            part("Adder", "ADD", "Arithmetic"),
            part("Multiplexer", "MUX", "Routing"),
            part("Random access", "", "Gallery: memory"),
        ]
    }

    fn names(query: &str) -> Vec<&'static str> {
        let parts = parts();
        search(query, &parts)
            .into_iter()
            .map(|i| parts[i].name)
            .collect()
    }

    #[test]
    fn whole_names_and_starts_come_first() {
        assert_eq!(names("and"), ["AND gate", "NAND gate", "Random access"]);
        assert_eq!(names("AND"), names("and"), "case does not matter");
        // One letter off "and" and the start of "random": after the
        // whole name.
        assert_eq!(names("nand"), ["NAND gate", "AND gate", "Random access"]);
        assert_eq!(names("mux"), ["Multiplexer"], "by the other name");
        assert_eq!(names("latch"), ["D latch"], "a later word");
        assert_eq!(names("gate"), ["AND gate", "NAND gate"]);
    }

    #[test]
    fn categories_rank_after_names() {
        // "Register" by name, then the rest of Memory by category.
        assert_eq!(names("reg"), ["Register"]);
        assert_eq!(names("mem"), ["Register", "D latch", "Random access"]);
        assert_eq!(names("arith"), ["Adder"]);
    }

    #[test]
    fn every_word_must_match() {
        assert_eq!(names("d latch"), ["D latch"]);
        assert_eq!(names("latch logic"), Vec::<&str>::new());
        assert!(names("").is_empty() && names("   ").is_empty());
        assert!(names("zebra").is_empty());
    }

    #[test]
    fn one_typo_is_forgiven_in_longer_words() {
        assert_eq!(names("regsiter"), ["Register"], "swapped letters");
        assert_eq!(names("multiplxer"), ["Multiplexer"], "a missing letter");
        assert_eq!(names("addre"), ["Adder"], "a swap at the end");
        assert_eq!(names("regi"), ["Register"]);
        assert!(names("adr").is_empty(), "short words must match exactly");
        assert!(names("regxxter").is_empty(), "two typos");
        assert!(one_typo("abc", "abc") && one_typo("abc", "abd") && one_typo("abc", "ab"));
        assert!(one_typo("abc", "bac") && !one_typo("abc", "cba") && !one_typo("a", "abc"));
    }

    #[test]
    fn keys() {
        assert_eq!(kind_key(&GateKind::And { w: 8 }), "kind:AND");
        assert_eq!(
            kind_key(&GateKind::And { w: 1 }),
            kind_key(&GateKind::And { w: 8 })
        );
        assert_eq!(saved_key("My adder"), "saved:My adder");
        assert_eq!(demo_key("counter"), "demo:counter");
    }
}
