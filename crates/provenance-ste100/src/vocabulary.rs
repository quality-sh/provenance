use std::collections::HashMap;

use provenance_macros::rule;

use crate::inflection::{self, Inflection};
use crate::protected_spans::ProtectedSpans;
use crate::sentence;
use crate::word_class;
use crate::{DictionaryImport, DictionaryStatus, PartOfSpeech, Span, VocabularyCategory, WordUse};

/// One classified word or phrase, with the indices of the dictionary entries
/// that set its category.
pub struct Classified {
    pub word_use: WordUse,
    pub entries: Vec<usize>,
}

/// Classifies each word or phrase by dictionary membership only.
#[rule("rule_ste_dictionary_finding_categories")]
pub fn classify(
    text: &str,
    protected: &ProtectedSpans,
    dictionary: &DictionaryImport,
) -> Vec<Classified> {
    let index = VocabularyIndex::build(dictionary);
    let tokens = scan_tokens(text);
    let sentences = sentence::scan(text, protected);
    let mut uses = Vec::new();
    let mut position = 0;

    while position < tokens.len() {
        let token = &tokens[position];
        if token.identifier || protected.protects(token.start, token.end) {
            position += 1;
            continue;
        }
        if let Some(matched) = index.longest_phrase(text, protected, &tokens, position) {
            uses.push(Classified {
                word_use: WordUse {
                    span: Span {
                        start: token.start,
                        end: tokens[position + matched.length - 1].end,
                    },
                    category: matched.category,
                },
                entries: matched.entries,
            });
            position += matched.length;
            continue;
        }
        let (category, picked) = settle(index.word_matches(&token.folded), || {
            word_class::guess(text, &tokens, position, &sentences)
        });
        uses.push(Classified {
            word_use: WordUse {
                span: Span {
                    start: token.start,
                    end: token.end,
                },
                category,
            },
            entries: picked.iter().map(|found| found.entry).collect(),
        });
        position += 1;
    }

    uses
}

/// Finds each listed technical name in the text, independent of the
/// dictionary phrases. A name matches with the dictionary folding: case, the
/// spaces between words, and a possessive "'s" on the last word. The last
/// word also matches its regular inflections: the plural of a technical noun
/// and the regular verb forms of a technical verb.
#[rule("rule_ste_technical_names_accepted")]
pub fn technical_name_spans(
    text: &str,
    protected: &ProtectedSpans,
    technical_names: &[String],
) -> Vec<Span> {
    let names: Vec<Vec<String>> = technical_names
        .iter()
        .map(|name| {
            name.to_lowercase()
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        })
        .filter(|words: &Vec<String>| !words.is_empty())
        .collect();
    let tokens = scan_tokens(text);
    let mut spans = Vec::new();
    let excluded = |token: &Token| token.identifier || protected.protects(token.start, token.end);
    for group in tokens.chunk_by(|left, right| {
        !excluded(left)
            && !excluded(right)
            && text[left.end..right.start].chars().all(char::is_whitespace)
    }) {
        if excluded(&group[0]) {
            continue;
        }
        let words: Vec<_> = group.iter().map(|token| token.folded.as_str()).collect();
        for (position, token) in group.iter().enumerate() {
            let length = crate::technical::term_length(&words, position);
            let listed = names
                .iter()
                .filter(|name| name_matches(&words[position..], name))
                .filter(|name| {
                    name.len() > 1 || !crate::technical::wrong_role(&name[0], &words, position)
                })
                .map(Vec::len)
                .max()
                .unwrap_or(0);
            let length = length.max(listed);
            if length > 0 {
                spans.push(Span {
                    start: token.start,
                    end: group[position + length - 1].end,
                });
            }
        }
    }
    spans.extend(semver_list_spans(text, &tokens, &excluded));
    spans
}

/// Recognizes comma- or conjunction-separated SemVer component lists like
/// "major, minor, and patch" without relaxing punctuation boundaries for
/// general prose.
fn semver_list_spans(
    text: &str,
    tokens: &[Token],
    excluded: &impl Fn(&Token) -> bool,
) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if excluded(&tokens[i]) || !matches!(tokens[i].folded.as_str(), "major" | "minor") {
            i += 1;
            continue;
        }
        let mut list = vec![i];
        let mut j = i + 1;
        while j < tokens.len() {
            let prev = &tokens[j - 1];
            let cur = &tokens[j];
            if excluded(cur) {
                break;
            }
            let gap = &text[prev.end..cur.start];
            let valid_gap = gap
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, ',' | '/'));
            if !valid_gap {
                break;
            }
            if matches!(cur.folded.as_str(), "and" | "or") {
                j += 1;
                continue;
            }
            if matches!(cur.folded.as_str(), "major" | "minor" | "patch") {
                list.push(j);
                j += 1;
                continue;
            }
            break;
        }
        if list.len() >= 2 {
            for idx in list {
                spans.push(Span {
                    start: tokens[idx].start,
                    end: tokens[idx].end,
                });
            }
            i = j;
        } else {
            i += 1;
        }
    }
    spans
}

fn name_matches(tokens: &[&str], words: &[String]) -> bool {
    if words.len() > tokens.len() {
        return false;
    }
    words.iter().enumerate().all(|(offset, word)| {
        let token = tokens[offset];
        let last = offset + 1 == words.len();
        token == word
            || (last
                && (token.strip_suffix("\u{27}s") == Some(word.as_str())
                    || inflection::base_candidates(token)
                        .iter()
                        .any(|(base, _)| base == word)))
    })
}

pub struct Token {
    pub start: usize,
    pub end: usize,
    pub folded: String,
    identifier: bool,
}

fn scan_tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let literal_spans = cli_and_dotfile_spans(text);
    let characters: Vec<(usize, char)> = text.char_indices().collect();
    let mut position = 0;

    while position < characters.len() {
        let (start, character) = characters[position];
        if !character.is_alphabetic() {
            position += 1;
            continue;
        }
        let mut close = position;
        while close + 1 < characters.len() && continues_word(&characters, close + 1) {
            close += 1;
        }
        let end = characters[close].0 + characters[close].1.len_utf8();
        let before = characters[..position].last().map(|(_, prior)| *prior);
        let after = characters.get(close + 1).map(|(_, next)| *next);
        let in_literal = literal_spans
            .iter()
            .any(|&(lit_start, lit_end)| lit_start <= start && end <= lit_end);
        tokens.push(Token {
            start,
            end,
            folded: text[start..end].to_lowercase(),
            identifier: in_literal || is_identifier_edge(before) || is_identifier_edge(after),
        });
        position = close + 1;
    }

    tokens
}

/// Finds byte ranges of CLI option literals (`--files`, `--smart-case`, `-c`, `-S`)
/// and dotfiles (`.rgignore`, `.ignore`) so their alphabetic parts are treated as
/// code identifiers rather than English prose words. Ordinary hyphenated prose
/// (`pre-release`, `user-defined`) and bullet lists (`- Ensure ...`) are excluded.
fn cli_and_dotfile_spans(text: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let prev_ok = i == 0 || is_literal_boundary(bytes[i - 1]);
        if prev_ok && bytes[i] == b'-' {
            // Long option: --foo, --smart-case, --raw-output0, --output=file
            if i + 2 < bytes.len() && bytes[i + 1] == b'-' && bytes[i + 2].is_ascii_alphabetic() {
                let mut end = i + 3;
                while end < bytes.len() && is_flag_body(bytes[end]) {
                    end += 1;
                }
                while end > i + 2 && bytes[end - 1] == b'.' {
                    end -= 1;
                }
                spans.push((i, end));
                i = end;
                continue;
            }
            // Short option: -c, -S, -0, optionally followed by =value (e.g. -n=1)
            if i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphanumeric() {
                let mut end = i + 2;
                let next_ok = end == bytes.len() || is_flag_end(bytes[end]);
                if next_ok {
                    spans.push((i, end));
                    i = end;
                    continue;
                }
                if bytes[end] == b'=' {
                    end += 1;
                    while end < bytes.len() && is_flag_body(bytes[end]) {
                        end += 1;
                    }
                    while end > i + 2 && bytes[end - 1] == b'.' {
                        end -= 1;
                    }
                    spans.push((i, end));
                    i = end;
                    continue;
                }
            }
        }
        // Dotfile literal: .ignore, .rgignore, .gitignore (no space after '.')
        if prev_ok && bytes[i] == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_alphabetic()
        {
            let mut end = i + 2;
            while end < bytes.len() && is_flag_body(bytes[end]) {
                end += 1;
            }
            while end > i + 1 && bytes[end - 1] == b'.' {
                end -= 1;
            }
            spans.push((i, end));
            i = end;
            continue;
        }
        i += 1;
    }
    spans
}

const fn is_literal_boundary(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'(' | b'[' | b'{' | b'/' | b'`' | b'"' | b'\'' | b',')
}

const fn is_flag_end(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(
            b,
            b')' | b']' | b'}' | b'/' | b'`' | b'"' | b'\'' | b',' | b';' | b':' | b'.'
        )
}

const fn is_flag_body(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'=' | b'.' | b'+')
}

fn continues_word(characters: &[(usize, char)], position: usize) -> bool {
    let (_, character) = characters[position];
    if character.is_alphabetic() {
        return true;
    }
    if character != '\u{27}' && character != '\u{2019}' {
        return false;
    }
    characters
        .get(position + 1)
        .is_some_and(|(_, next)| next.is_alphabetic())
}

fn is_identifier_edge(character: Option<char>) -> bool {
    character.is_some_and(|character| character == '_' || character.is_ascii_digit())
}

struct PhraseMatch {
    length: usize,
    category: VocabularyCategory,
    entries: Vec<usize>,
}

/// One dictionary entry that a token can stand for, with its index in the
/// dictionary.
#[derive(Clone, Copy, PartialEq, Eq)]
struct EntryMatch {
    part_of_speech: PartOfSpeech,
    status: DictionaryStatus,
    entry: usize,
}

/// One dictionary phrase: its words, its status, and its entry index.
type PhraseEntry = (Vec<String>, DictionaryStatus, usize);

struct VocabularyIndex {
    words: HashMap<String, Vec<EntryMatch>>,
    phrases: HashMap<String, Vec<PhraseEntry>>,
}

impl VocabularyIndex {
    fn build(dictionary: &DictionaryImport) -> Self {
        let mut index = Self {
            words: HashMap::new(),
            phrases: HashMap::new(),
        };
        for (position, entry) in dictionary.entries.iter().enumerate() {
            for form in &entry.word_forms {
                let folded = form.to_lowercase();
                let words: Vec<String> = folded.split_whitespace().map(str::to_owned).collect();
                match words.as_slice() {
                    [] => {}
                    [word] => {
                        let matches = index.words.entry(word.clone()).or_default();
                        let found = EntryMatch {
                            part_of_speech: entry.part_of_speech,
                            status: entry.status,
                            entry: position,
                        };
                        if !matches.contains(&found) {
                            matches.push(found);
                        }
                    }
                    [first, ..] => {
                        index.phrases.entry(first.clone()).or_default().push((
                            words,
                            entry.status,
                            position,
                        ));
                    }
                }
            }
        }
        index
    }

    /// Gives the entries that a token can stand for. A printed form wins.
    /// Otherwise a regular ending is removed: a verb ending matches only an
    /// unapproved verb, and a plural matches a noun of either status.
    fn word_matches(&self, folded: &str) -> Vec<EntryMatch> {
        let base = folded.strip_suffix("\u{27}s").unwrap_or(folded);
        let printed: Vec<EntryMatch> = [folded, base]
            .iter()
            .filter_map(|candidate| self.words.get(*candidate))
            .flatten()
            .copied()
            .collect();
        if !printed.is_empty() {
            return printed;
        }
        inflection::base_candidates(folded)
            .into_iter()
            .filter_map(|(candidate, ending)| {
                self.words.get(&candidate).map(|matches| (matches, ending))
            })
            .flat_map(|(matches, ending)| {
                matches
                    .iter()
                    .copied()
                    .filter(move |found| derives(ending, *found))
            })
            .collect()
    }

    fn longest_phrase(
        &self,
        text: &str,
        protected: &ProtectedSpans,
        tokens: &[Token],
        position: usize,
    ) -> Option<PhraseMatch> {
        let candidates = self.phrases.get(&tokens[position].folded)?;
        let matching: Vec<&PhraseEntry> = candidates
            .iter()
            .filter(|(words, _, _)| phrase_matches(text, protected, tokens, position, words))
            .collect();
        let length = matching.iter().map(|(words, _, _)| words.len()).max()?;
        let longest: Vec<&PhraseEntry> = matching
            .into_iter()
            .filter(|(words, _, _)| words.len() == length)
            .collect();
        let status_present =
            |wanted: DictionaryStatus| longest.iter().any(|(_, status, _)| *status == wanted);
        Some(PhraseMatch {
            length,
            category: category_of(
                status_present(DictionaryStatus::Approved),
                status_present(DictionaryStatus::Unapproved),
            ),
            entries: longest.iter().map(|(_, _, entry)| *entry).collect(),
        })
    }
}

fn phrase_matches(
    text: &str,
    protected: &ProtectedSpans,
    tokens: &[Token],
    position: usize,
    words: &[String],
) -> bool {
    if position + words.len() > tokens.len() {
        return false;
    }
    for (offset, word) in words.iter().enumerate() {
        let token = &tokens[position + offset];
        if token.identifier || protected.protects(token.start, token.end) || token.folded != *word {
            return false;
        }
        if offset > 0 {
            let gap = &text[tokens[position + offset - 1].end..token.start];
            if !gap.chars().all(char::is_whitespace) {
                return false;
            }
        }
    }
    true
}

fn derives(ending: Inflection, found: EntryMatch) -> bool {
    found.part_of_speech == ending.part_of_speech()
        && (ending == Inflection::Plural || found.status == DictionaryStatus::Unapproved)
}

/// Gives the category of a word and the entries that set it. When the word
/// has approved and unapproved entries, and each entry is a noun or a verb,
/// the word class from the sentence picks the entries. Otherwise the word
/// stays uncertain.
fn settle(
    matches: Vec<EntryMatch>,
    guess: impl FnOnce() -> Option<word_class::WordClass>,
) -> (VocabularyCategory, Vec<EntryMatch>) {
    let category = status_category(&matches);
    let noun_or_verb = matches.iter().all(|found| {
        matches!(
            found.part_of_speech,
            PartOfSpeech::Noun | PartOfSpeech::Verb
        )
    });
    if category != VocabularyCategory::Uncertain || !noun_or_verb {
        return (category, matches);
    }
    let Some(class) = guess() else {
        return (category, matches);
    };
    let picked: Vec<EntryMatch> = matches
        .iter()
        .copied()
        .filter(|found| found.part_of_speech == class.part_of_speech())
        .collect();
    if picked.is_empty() {
        (category, matches)
    } else {
        (status_category(&picked), picked)
    }
}

fn status_category(matches: &[EntryMatch]) -> VocabularyCategory {
    category_of(
        matches
            .iter()
            .any(|found| found.status == DictionaryStatus::Approved),
        matches
            .iter()
            .any(|found| found.status == DictionaryStatus::Unapproved),
    )
}

const fn category_of(approved: bool, unapproved: bool) -> VocabularyCategory {
    match (approved, unapproved) {
        (true, true) => VocabularyCategory::Uncertain,
        (true, false) => VocabularyCategory::Approved,
        (false, true) => VocabularyCategory::Unapproved,
        (false, false) => VocabularyCategory::Unknown,
    }
}
