//! Local evidence for technical uses. The spelling alone does not give a
//! dictionary word a second meaning or a different part of speech.

use provenance_macros::rule;

use crate::inflection::{self, Inflection};
use crate::word_class::{DETERMINERS, PREPOSITIONS};

/// Recognizes a technical term in a sequence of unprotected words with
/// only whitespace between them. The result covers only the term itself.
#[rule("rule_ste_technical_context")]
pub fn term_length(words: &[&str], position: usize) -> usize {
    let before = &words[..position];
    let word = words[position];
    let after = &words[position + 1..];
    if let [head, ..] = after {
        if compound(word, singular(head)) {
            return 2;
        }
    }
    if word == "drag"
        && matches!(after, ["and", "drop", rest @ ..] if accepts("drag", object(rest)))
    {
        return 3;
    }
    usize::from(noun(before, word, after) || process(before, word, after))
}

// A project noun cannot authorize an action. A direct object can start
// with a determiner or a bare plural, as in "File complaints".
pub fn wrong_role(name: &str, words: &[&str], position: usize) -> bool {
    let word = words[position];
    if name == "file" && matches!(word, "filing" | "filed") {
        return true;
    }
    let Some(next) = words.get(position + 1) else {
        return false;
    };
    let verb_position = position == 0
        || matches!(
            words[position - 1],
            "to" | "must" | "can" | "will" | "should" | "not"
        );
    matches!(name, "file" | "enter" | "filter")
        && (determiner(next) || (verb_position && word == name && next.ends_with('s')))
}

fn determiner(word: &str) -> bool {
    DETERMINERS.contains(&word) || matches!(word, "her" | "another" | "both")
}

fn singular(word: &str) -> &str {
    let word = word
        .strip_suffix("'s")
        .or_else(|| word.strip_suffix("’s"))
        .unwrap_or(word);
    match word {
        "entries" => "entry",
        "boxes" => "box",
        "addresses" => "address",
        "directories" => "directory",
        "queries" => "query",
        "properties" => "property",
        "matches" => "match",
        "prefixes" => "prefix",
        "suffixes" => "suffix",
        "branches" => "branch",
        "indices" => "index",
        "statuses" => "status",
        "zeros" | "zeroes" => "zero",
        _ if word.ends_with("ss") || word.ends_with("us") => word,
        _ => word.strip_suffix('s').unwrap_or(word),
    }
}

fn compound(modifier: &str, head: &str) -> bool {
    match head {
        "file" => FILE_MODIFIERS.contains(&modifier),
        "filter" => FILTER_MODIFIERS.contains(&modifier),
        "name" => matches!(
            modifier,
            "file" | "user" | "flag" | "option" | "key" | "path"
        ),
        "path" | "format" | "extension" | "size" | "type" | "system" | "replacement" => {
            modifier == "file"
        }
        "engine" | "box" | "field" | "result" | "query" | "term" | "bar" | "pattern" | "setup" => {
            modifier == "search"
        }
        "key" => KEY_MODIFIERS.contains(&modifier),
        "option" | "flag" => OPTION_MODIFIERS.contains(&modifier),
        "prompt" => modifier == "command",
        "application" | "program" => PROGRAM_MODIFIERS.contains(&modifier),
        "backup" => matches!(modifier, "database" | "system" | "file" | "data" | "disk"),
        "copy" => modifier == "backup",
        "button" => matches!(modifier, "save" | "delete" | "search" | "enter"),
        _ => software_compound(modifier, head),
    }
}

fn software_compound(modifier: &str, head: &str) -> bool {
    match head {
        "metadata" => matches!(
            modifier,
            "build" | "link" | "file" | "version" | "prerelease" | "release"
        ),
        "version" | "number" | "part" | "release" | "segment" | "component" | "band" | "series" => {
            matches!(
                modifier,
                "major" | "minor" | "patch" | "build" | "prerelease" | "port"
            )
        }
        "port" => PORT_MODIFIERS.contains(&modifier),
        "range" | "binding" | "selection" => {
            matches!(modifier, "version" | "release" | "prerelease" | "port")
        }
        "requirement" | "comparator" => {
            matches!(modifier, "version" | "release" | "prerelease")
        }
        "link" => matches!(
            modifier,
            "symbolic" | "hard" | "soft" | "broken" | "file" | "directory" | "target"
        ),
        "tag" | "label" => matches!(
            modifier,
            "build" | "metadata" | "version" | "prerelease" | "release" | "type" | "html" | "xml"
        ),
        "order" => ORDER_MODIFIERS.contains(&modifier),
        "case" => CASE_MODIFIERS.contains(&modifier),
        "sensitivity" | "sensitive" | "insensitive" | "folding" | "matching" => modifier == "case",
        "route" | "handler" | "request" => ROUTE_MODIFIERS.contains(&modifier),
        "code" | "status" | "value" => CODE_VALUE_MODIFIERS.contains(&modifier),
        "zero" => matches!(modifier, "leading" | "trailing" | "non" | "unsigned"),
        "match" => MATCH_MODIFIERS.contains(&modifier),
        _ => false,
    }
}

fn noun(before: &[&str], word: &str, after: &[&str]) -> bool {
    let prior = before.last().copied().unwrap_or_default();
    let next = after.first().copied().unwrap_or_default();
    let noun_cue = determiner(prior)
        || PREPOSITIONS.contains(&prior)
        || prior.ends_with("'s")
        || prior.ends_with("’s");
    match singular(word) {
        "file" | "filter" => file_or_filter_noun(before, prior, next, noun_cue),
        "backup" => {
            matches!(before, [.., "file" | "disk", "is", "a"])
                || matches!(
                    after,
                    [
                        "of",
                        "the" | "your" | "a",
                        "computer" | "system" | "data" | "database" | "files",
                        ..
                    ]
                )
                || matches!(before, [.., "create" | "make" | "restore" | "delete" | "save" | "load", det] if determiner(det))
                    && (next.is_empty() || PREPOSITIONS.contains(&next))
        }
        "program" | "application" => {
            noun_cue
                && (matches!(before, [.., verb, _] if PROGRAM_PRE_VERBS.contains(verb))
                    || PROGRAM_NEXT_VERBS.contains(&next)
                    || matches!(after, [verb, rest @ ..] if process(&[], verb, rest)))
        }
        "enter" => matches!(prior, "press" | "hit" | "tap"),
        "base" => noun_cue && matches!(after, ["of", "the" | "a", "triangle", ..]),
        _ => software_noun(before, word, after, noun_cue),
    }
}

fn file_or_filter_noun(before: &[&str], prior: &str, next: &str, noun_cue: bool) -> bool {
    !determiner(next)
        && (noun_cue
            || matches!(before, [.., det, "provided" | "specified" | "selected" | "given"] if determiner(det))
            || matches!(prior, "that" | "two" | "three" | "multiple" | "several")
            || takes_file_or_filter(prior)
            || FILE_NEXT_VERBS.contains(&next))
}

fn software_noun(before: &[&str], word: &str, after: &[&str], noun_cue: bool) -> bool {
    let prior = before.last().copied().unwrap_or_default();
    let next = after.first().copied().unwrap_or_default();
    match singular(word) {
        "option" | "flag" => {
            matches!(before, [.., verb, det] if OPTION_PRE_CUES.contains(verb) && determiner(det))
                || (noun_cue && OPTION_NEXT_CUES.contains(&next))
        }
        "key" => {
            noun_cue
                && (matches!(after, ["in" | "of" | "from", det, ..] if KEY_AFTER_TARGETS.contains(det))
                    || before.iter().any(|w| KEY_BEFORE_CUES.contains(w))
                    || matches!(next, "equals" | "matches" | "sorts" | "maps"))
        }
        "label" => {
            (noun_cue && before.iter().any(|w| LABEL_CUES.contains(w)))
                || LABEL_CUES.contains(&prior)
        }
        "order" => prior == "in" && (next.is_empty() || ORDER_NEXT_CUES.contains(&next)),
        "default" => {
            matches!(prior, "by" | "as")
                || (determiner(prior) && DEFAULT_NEXT_CUES.contains(&next))
                || (word == "defaults" && next == "to")
        }
        "zero" => ZERO_PRIOR_CUES.contains(&prior) || ZERO_NEXT_CUES.contains(&next),
        "true" | "false" => BOOL_PRIOR_CUES.contains(&prior),
        "major" | "minor" => MAJOR_MINOR_NEXT.contains(&next) || MAJOR_MINOR_PRIOR.contains(&prior),
        "list" => noun_cue && matches!(after, ["of", item, ..] if LIST_OF_TARGETS.contains(item)),
        "request" => {
            matches!(before, [.., verb, det] if REQUEST_PRE_VERBS.contains(verb) && determiner(det))
        }
        _ => false,
    }
}

fn takes_file_or_filter(word: &str) -> bool {
    FILE_FILTER_ACTIONS.contains(&word)
        || inflection::base_candidates(word)
            .iter()
            .any(|(base, ending)| {
                *ending != Inflection::Plural && FILE_FILTER_ACTIONS.contains(&base.as_str())
            })
}

// A past participle can follow its object in a passive clause or precede
// the noun that it modifies. A base verb needs an object, not a noun cue.
fn process(before: &[&str], word: &str, after: &[&str]) -> bool {
    let noun_position = before.last().is_some_and(|prior| determiner(prior));
    if !noun_position && software_intransitive(before, word, after) {
        return true;
    }
    let target = object(after);
    if !noun_position && accepts(word, target) {
        return true;
    }
    inflection::base_candidates(word).iter().any(|(base, ending)| {
        match ending {
            Inflection::Plural => false,
            Inflection::ThirdPerson | Inflection::PresentParticiple => {
                !noun_position && accepts(base, target)
            }
            Inflection::Past => accepts(base, target)
                || (noun_position && matches!(after, [head, ..] if accepts(base, singular(head))))
                || matches!(before, [.., subject, "is" | "are" | "was" | "were" | "be" | "been"] if accepts(base, singular(subject))),
        }
    })
}

fn software_intransitive(before: &[&str], word: &str, after: &[&str]) -> bool {
    let prior = before.last().copied().unwrap_or_default();
    let next = after.first().copied().unwrap_or_default();
    match word {
        "fail" | "fails" | "failing" => {
            FAIL_NEXT_CUES.contains(&next) || FAIL_PRIOR_CUES.contains(&prior)
        }
        "failed" => FAILED_NEXT_CUES.contains(&next) || FAILED_PRIOR_CUES.contains(&prior),
        "match" | "matches" | "matching" => {
            MATCH_INTRANS_NEXT.contains(&next)
                || MATCH_INTRANS_PRIOR.contains(&prior)
                || (word == "matching" && MATCHING_MODIFIED_NOUNS.contains(&next))
        }
        "search" | "searches" | "searching" => {
            matches!(next, "for" | "across" | "through" | "in" | "by")
        }
        "return" | "returns" | "returning" => {
            matches!(next, "true" | "false" | "null" | "nothing" | "early")
        }
        _ => false,
    }
}

fn object<'a>(mut words: &[&'a str]) -> &'a str {
    if matches!(words, [first, ..] if determiner(first)) {
        words = &words[1..];
    }
    while matches!(words, [first, _, ..] if OBJECT_MODIFIERS.contains(first)) {
        words = &words[1..];
    }
    // The head of "data center" is not "data". Stop if an unknown word
    // could extend the object instead of ending the noun phrase.
    let (head, tail) = match words {
        [modifier, head, tail @ ..] if compound(modifier, singular(head)) => (head, tail),
        [word, tail @ ..] => (word, tail),
        [] => return "",
    };
    match tail {
        [] => singular(head),
        [next, ..] if OBJECT_TAIL_BOUNDARIES.contains(next) || PREPOSITIONS.contains(next) => {
            singular(head)
        }
        _ => "",
    }
}

fn accepts(verb: &str, target: &str) -> bool {
    match verb {
        "run" => RUN_TARGETS.contains(&target),
        "enter" | "type" => ENTER_TARGETS.contains(&target),
        "filter" | "sort" => FILTER_SORT_TARGETS.contains(&target),
        "order" => ORDER_TARGETS.contains(&target),
        "return" => RETURN_TARGETS.contains(&target),
        "match" => MATCH_TARGETS.contains(&target),
        "search" => SEARCH_TARGETS.contains(&target),
        "ignore" | "skip" => IGNORE_SKIP_TARGETS.contains(&target),
        "evaluate" => EVALUATE_TARGETS.contains(&target),
        "escape" => ESCAPE_TARGETS.contains(&target),
        "register" => REGISTER_TARGETS.contains(&target),
        "dispatch" => DISPATCH_TARGETS.contains(&target),
        "press" | "tap" | "click" => PRESS_TARGETS.contains(&target),
        "enable" | "disable" | "deselect" => TOGGLE_TARGETS.contains(&target),
        "minimize" | "maximize" => target == "window",
        "clear" => CLEAR_TARGETS.contains(&target),
        "save" | "store" | "delete" | "copy" | "paste" | "drag" | "drop" | "load" | "encrypt"
        | "print" => SAVE_PRINT_TARGETS.contains(&target),
        _ => false,
    }
}

const FILE_MODIFIERS: &[&str] = &[
    "backup",
    "log",
    "input",
    "output",
    "text",
    "source",
    "data",
    "config",
    "configuration",
    "settings",
    "json",
    "xml",
    "csv",
    "project",
    "script",
    "image",
    "system",
    "temporary",
    "local",
    "remote",
    "binary",
    "archive",
    "hidden",
    "saved",
    "selected",
    "ignore",
    "ignored",
    "matched",
    "matching",
];

const FILTER_MODIFIERS: &[&str] = &[
    "jq", "search", "query", "data", "input", "output", "text", "date", "status", "air",
];

const KEY_MODIFIERS: &[&str] = &[
    "enter",
    "return",
    "shift",
    "escape",
    "delete",
    "tab",
    "control",
    "arrow",
    "api",
    "object",
    "json",
    "map",
    "sort",
    "sorted",
    "hash",
    "lookup",
    "primary",
    "foreign",
    "cache",
    "config",
    "header",
    "query",
    "parameter",
    "string",
    "duplicate",
    "matching",
    "short",
    "long",
    "public",
    "private",
    "secret",
];

const OPTION_MODIFIERS: &[&str] = &[
    "menu",
    "default",
    "caller",
    "user",
    "match",
    "matching",
    "command",
    "cli",
    "short",
    "long",
    "boolean",
    "string",
    "slice",
    "repeated",
    "unknown",
    "deprecated",
    "hidden",
    "custom",
    "configured",
    "config",
    "configuration",
    "parse",
    "search",
    "output",
    "input",
    "filter",
    "sort",
    "bare",
    "omitted",
    "strict",
];

const PROGRAM_MODIFIERS: &[&str] = &[
    "computer", "software", "web", "jq", "rust", "go", "python", "cli", "shell", "user", "calling",
    "caller", "host",
];

const ORDER_MODIFIERS: &[&str] = &[
    "sorted",
    "alphabetical",
    "source",
    "total",
    "ascending",
    "descending",
    "lexicographic",
    "numeric",
    "version",
    "ascii",
    "insertion",
    "reverse",
    "deterministic",
    "matching",
    "input",
];

const CASE_MODIFIERS: &[&str] = &[
    "letter", "smart", "upper", "lower", "ignore", "mixed", "camel", "snake", "kebab", "exact",
    "ascii", "unicode",
];

const ROUTE_MODIFIERS: &[&str] = &[
    "http", "url", "path", "static", "dynamic", "named", "matched", "matching", "incoming",
    "client", "server", "route", "panic", "error", "default", "fallback", "api", "web",
];

const PORT_MODIFIERS: &[&str] = &[
    "tcp",
    "udp",
    "http",
    "https",
    "default",
    "server",
    "listen",
    "network",
    "proxy",
    "target",
    "destination",
    "source",
    "explicit",
    "numeric",
    "custom",
    "local",
    "remote",
    "same",
    "original",
    "different",
];

const REQUEST_PRE_VERBS: &[&str] = &[
    "send",
    "sends",
    "repeat",
    "repeats",
    "retry",
    "retries",
    "forward",
    "forwards",
    "redirect",
    "redirects",
    "handle",
    "handles",
    "dispatch",
    "dispatches",
    "issue",
    "issues",
    "cancel",
    "cancels",
    "abort",
    "aborts",
    "parse",
    "parses",
    "route",
    "routes",
    "serve",
    "serves",
];

const CODE_VALUE_MODIFIERS: &[&str] = &[
    "exit", "return", "error", "http", "status", "zero", "nonzero", "boolean", "default",
    "matched", "matching", "sorted", "escaped", "parsed", "null", "json", "string", "numeric",
    "integer", "decimal",
];

const MATCH_MODIFIERS: &[&str] = &[
    "exact", "pattern", "path", "string", "wildcard", "prefix", "suffix", "first", "full",
    "partial", "route", "version", "file", "line", "text", "failed", "regex", "glob",
];

const FILE_NEXT_VERBS: &[&str] = &[
    "is", "are", "was", "were", "contains", "contain", "has", "have", "can", "must",
];

const PROGRAM_PRE_VERBS: &[&str] = &[
    "open", "close", "start", "run", "install", "launch", "every", "each",
];

const PROGRAM_NEXT_VERBS: &[&str] = &[
    "reads", "writes", "opens", "runs", "must", "can", "has", "have", "uses", "calls", "exits",
    "returns", "outputs", "parses", "matches",
];

const OPTION_PRE_CUES: &[&str] = &[
    "enable",
    "disable",
    "select",
    "deselect",
    "click",
    "pass",
    "passes",
    "specify",
    "specifies",
    "set",
    "sets",
    "use",
    "uses",
    "accept",
    "accepts",
    "ignore",
    "ignores",
    "support",
    "supports",
    "with",
    "without",
    "under",
    "from",
];

const OPTION_NEXT_CUES: &[&str] = &[
    "is",
    "are",
    "sets",
    "enables",
    "disables",
    "controls",
    "changes",
    "overrides",
    "takes",
    "accepts",
    "requires",
    "name",
    "names",
    "value",
    "values",
    "syntax",
];

const KEY_AFTER_TARGETS: &[&str] = &[
    "the", "each", "an", "a", "its", "sorted", "json", "object", "map",
];

const KEY_BEFORE_CUES: &[&str] = &[
    "sort", "sorts", "sorting", "sorted", "compare", "compares", "lookup", "match", "matches",
];

const LABEL_CUES: &[&str] = &[
    "release",
    "prerelease",
    "build",
    "version",
    "empty",
    "optional",
];

const ORDER_NEXT_CUES: &[&str] = &["of", "by", "from", "without", "when", "that", "and"];

const DEFAULT_NEXT_CUES: &[&str] = &[
    "",
    "is",
    "for",
    "to",
    "of",
    "in",
    "when",
    "unless",
    "value",
    "behavior",
    "behaviour",
    "mode",
    "setting",
    "settings",
    "option",
    "options",
    "order",
    "rule",
    "rules",
    "call",
    "calls",
];

const ZERO_PRIOR_CUES: &[&str] = &[
    "from", "to", "of", "is", "are", "equals", "or", "non", "no", "with", "without",
];

const ZERO_NEXT_CUES: &[&str] = &[
    "or", "to", "upward", "upwards", "code", "exit", "status", "result", "value", "major", "minor",
];

const BOOL_PRIOR_CUES: &[&str] = &[
    "is",
    "are",
    "be",
    "to",
    "as",
    "return",
    "returns",
    "returning",
    "or",
    "and",
    "set",
    "sets",
    "default",
    "defaults",
];

const MAJOR_MINOR_NEXT: &[&str] = &[
    "minor",
    "patch",
    "version",
    "number",
    "numbers",
    "part",
    "parts",
    "component",
    "components",
    "release",
    "releases",
    "band",
    "bands",
    "series",
    "and",
    "or",
    "is",
    "are",
];

const MAJOR_MINOR_PRIOR: &[&str] = &[
    "major", "minor", "nonzero", "zero", "same", "higher", "when", "and", "or",
];

const LIST_OF_TARGETS: &[&str] = &[
    "files", "records", "results", "values", "flags", "options", "keys", "paths", "items", "lines",
    "entries", "methods", "names", "errors", "matches", "rules",
];

const FILE_FILTER_ACTIONS: &[&str] = &[
    "open", "read", "write", "save", "delete", "copy", "select", "apply", "use", "create", "store",
    "load", "filter", "modify", "search", "ignore", "skip", "match", "parse", "check", "run",
];

const FAIL_NEXT_CUES: &[&str] = &["with", "when", "on", "if", "to", "immediately", "during"];

const FAIL_PRIOR_CUES: &[&str] = &[
    "parsing",
    "validation",
    "matching",
    "lookup",
    "compilation",
    "search",
    "check",
    "read",
    "write",
    "request",
    "delivery",
    "refresh",
    "command",
    "operation",
    "it",
    "that",
    "can",
    "must",
    "will",
];

const FAILED_NEXT_CUES: &[&str] = &[
    "parse",
    "match",
    "request",
    "check",
    "read",
    "write",
    "delivery",
    "refresh",
    "lookup",
    "search",
    "command",
    "operation",
    "attempt",
];

const FAILED_PRIOR_CUES: &[&str] = &[
    "parsing",
    "validation",
    "matching",
    "lookup",
    "compilation",
    "has",
    "have",
];

const MATCH_INTRANS_NEXT: &[&str] = &["nothing", "anything", "literally", "against", "on", "in"];

const MATCH_INTRANS_PRIOR: &[&str] = &[
    "version",
    "pattern",
    "route",
    "filter",
    "expression",
    "query",
    "line",
    "file",
    "path",
    "string",
    "character",
    "key",
    "value",
    "rule",
    "comparator",
    "requirement",
    "input",
    "output",
    "it",
    "that",
    "can",
    "must",
    "will",
    "not",
    "does",
    "do",
];

const MATCHING_MODIFIED_NOUNS: &[&str] = &[
    "line",
    "lines",
    "file",
    "files",
    "path",
    "paths",
    "entry",
    "entries",
    "result",
    "results",
    "route",
    "routes",
    "rule",
    "rules",
    "behavior",
    "behaviour",
    "option",
    "options",
    "call",
    "calls",
    "pattern",
    "patterns",
    "check",
    "checks",
    "value",
    "values",
    "key",
    "keys",
    "character",
    "characters",
    "string",
    "strings",
];

const OBJECT_MODIFIERS: &[&str] = &[
    "new",
    "current",
    "old",
    "valid",
    "selected",
    "single",
    "hidden",
    "empty",
    "raw",
    "literal",
    "exact",
    "full",
    "partial",
    "first",
    "each",
    "every",
    "all",
    "any",
    "optional",
    "unknown",
    "malformed",
    "invalid",
    "individual",
    "standalone",
    "leading",
    "trailing",
    "nested",
    "numeric",
    "arbitrary",
    "ordinary",
    "plain",
    "standard",
    "custom",
    "matched",
    "matching",
    "sorted",
    "escaped",
    "parsed",
    "compiled",
    "unreadable",
    "broken",
    "symbolic",
    "duplicate",
    "missing",
    "incoming",
    "boolean",
    "unrestricted",
    "non",
    "nonzero",
    "zero",
    "upper",
    "lower",
    "ascii",
    "unicode",
    "utf",
    "json",
    "http",
    "url",
    "cli",
    "rust",
    "go",
    "python",
    "cargo",
    "unix",
    "windows",
    "jq",
];

const OBJECT_TAIL_BOUNDARIES: &[&str] = &[
    "to",
    "and",
    "or",
    "that",
    "then",
    "before",
    "after",
    "now",
    "again",
    "when",
    "if",
    "unless",
    "while",
    "during",
    "without",
    "against",
    "as",
    "across",
    "within",
    "outside",
    "per",
    "where",
    "until",
    "since",
    "instead",
    "rather",
    "only",
    "first",
    "last",
    "directly",
    "literally",
    "numerically",
    "alphabetically",
    "simultaneously",
    "immediately",
    "once",
];

const RUN_TARGETS: &[&str] = &[
    "filter",
    "program",
    "application",
    "command",
    "script",
    "query",
    "search",
    "check",
    "test",
    "code",
    "handler",
    "callback",
    "matcher",
    "server",
    "tool",
    "job",
    "task",
    "expression",
    "parser",
    "pipeline",
];

const ENTER_TARGETS: &[&str] = &[
    "password", "passcode", "username", "name", "code", "pin", "value", "number", "text", "data",
    "command", "address", "query", "date",
];

const FILTER_SORT_TARGETS: &[&str] = &[
    "result",
    "data",
    "record",
    "row",
    "entry",
    "file",
    "list",
    "output",
    "input",
    "stream",
    "event",
    "object",
    "array",
    "message",
    "value",
    "item",
    "key",
    "version",
    "path",
    "name",
    "line",
    "string",
    "collection",
    "release",
    "segment",
    "identifier",
];

const ORDER_TARGETS: &[&str] = &[
    "version",
    "release",
    "segment",
    "identifier",
    "key",
    "path",
    "result",
    "item",
    "entry",
    "line",
    "record",
    "value",
    "element",
    "collection",
    "output",
];

const RETURN_TARGETS: &[&str] = &[
    "error", "value", "result", "list", "array", "object", "string", "number", "code", "status",
    "path", "match", "true", "false", "null", "output", "entry", "item", "line", "version",
    "response", "header", "handler", "route", "iterator", "matcher", "count", "index", "position",
    "offset", "data", "record", "text", "key", "name", "element",
];

const MATCH_TARGETS: &[&str] = &[
    "pattern",
    "path",
    "string",
    "version",
    "character",
    "route",
    "file",
    "directory",
    "line",
    "text",
    "input",
    "expression",
    "query",
    "requirement",
    "comparator",
    "wildcard",
    "name",
    "value",
    "key",
    "header",
    "host",
    "scheme",
    "method",
    "segment",
    "prefix",
    "suffix",
    "entry",
    "metacharacter",
    "prerelease",
    "release",
    "component",
    "element",
    "item",
    "record",
    "data",
    "token",
    "range",
    "set",
    "band",
    "series",
];

const SEARCH_TARGETS: &[&str] = &[
    "directory",
    "filesystem",
    "file",
    "path",
    "text",
    "input",
    "stream",
    "tree",
    "disk",
    "pattern",
    "line",
    "buffer",
    "string",
    "index",
    "archive",
    "repository",
    "repo",
    "project",
    "workspace",
    "subdirectory",
];

const IGNORE_SKIP_TARGETS: &[&str] = &[
    "file",
    "directory",
    "line",
    "case",
    "metadata",
    "whitespace",
    "comment",
    "error",
    "flag",
    "option",
    "pattern",
    "rule",
    "entry",
    "symlink",
    "link",
    "dot",
    "character",
    "field",
    "key",
    "header",
    "parameter",
    "argument",
    "path",
    "match",
    "item",
    "step",
    "check",
    "test",
    "record",
    "value",
    "tag",
    "label",
    "segment",
];

const EVALUATE_TARGETS: &[&str] = &[
    "requirement",
    "expression",
    "filter",
    "query",
    "pattern",
    "operator",
    "comparator",
    "condition",
    "rule",
    "version",
    "path",
    "string",
    "argument",
    "predicate",
    "text",
];

const ESCAPE_TARGETS: &[&str] = &[
    "character",
    "metacharacter",
    "string",
    "pattern",
    "quote",
    "sequence",
    "text",
    "delimiter",
    "input",
    "output",
    "value",
    "html",
    "json",
    "wildcard",
];

const REGISTER_TARGETS: &[&str] = &[
    "route",
    "handler",
    "callback",
    "flag",
    "option",
    "hook",
    "command",
    "middleware",
    "listener",
    "extension",
    "plugin",
    "filter",
    "parser",
];

const DISPATCH_TARGETS: &[&str] = &[
    "request", "route", "handler", "event", "command", "message", "call", "task", "job",
];

const PRESS_TARGETS: &[&str] = &[
    "button", "key", "link", "icon", "tab", "menu", "option", "box", "enter",
];

const TOGGLE_TARGETS: &[&str] = &[
    "option",
    "setting",
    "filter",
    "feature",
    "button",
    "box",
    "flag",
    "case",
    "matching",
    "cleaning",
    "modifier",
    "extension",
    "logging",
];

const CLEAR_TARGETS: &[&str] = &[
    "field", "cache", "screen", "history", "box", "filter", "buffer",
];

const SAVE_PRINT_TARGETS: &[&str] = &[
    "file", "folder", "backup", "data", "document", "text", "record", "image", "icon", "message",
    "password", "setting", "change", "result", "output", "filter", "usage", "line", "string",
    "value", "json", "path",
];
