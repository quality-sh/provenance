use provenance_macros::verifies;
use provenance_ste100::{
    DictionaryEntry, DictionaryImport, DictionaryImportIdentity, DictionaryStatus, PartOfSpeech,
    RuleNumber, StandardIssue, check_descriptive_with_dictionary,
};

// Give the checker only adverse evidence. No project glossary or PDF is necessary.
fn dictionary() -> DictionaryImport {
    let mut entries = Vec::new();
    for (class, words) in [
        (
            PartOfSpeech::Noun,
            "backup program application option base flag key label order default zero case route request match port link",
        ),
        (
            PartOfSpeech::Adjective,
            "main prompt major minor build true false",
        ),
        (PartOfSpeech::Conjunction, "provided"),
        (
            PartOfSpeech::Verb,
            "file filter enter search log key save delete click drag drop press copy store enable clear minimize run list modify bzorple return match ignore skip sort order evaluate escape register dispatch fail",
        ),
    ] {
        entries.extend(words.split_whitespace().map(|word| DictionaryEntry {
            headword: word.into(),
            word_forms: vec![word.into()],
            part_of_speech: class,
            status: DictionaryStatus::Unapproved,
            approved_meaning_or_alternatives: "ITEM (n)".into(),
            ste_example: String::new(),
            non_ste_example: None,
        }));
    }
    DictionaryImport {
        identity: DictionaryImportIdentity {
            issue: StandardIssue::Nine,
            source_sha256: "0".repeat(64),
            data_sha256: "0".repeat(64),
            extractor_version: "test".into(),
        },
        entries,
    }
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn a_modifier_or_a_transitive_verb_can_identify_the_noun() {
    for text in [
        "Show hidden files.",
        "Use in-file replacement.",
        "Replace the air filter.",
        "Air filters stop dust.",
    ] {
        assert_eq!(rejected(text, &[]), Vec::<&str>::new(), "{text}");
    }
    assert_eq!(rejected("Use the provided filter.", &[]), ["provided"]);
    assert_eq!(rejected("It modifies files.", &[]), ["modifies"]);
    assert_eq!(rejected("It modifies hidden files.", &[]), ["modifies"]);
    assert_eq!(rejected("Use in-file complaints.", &[]), ["file"]);
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn a_bare_project_noun_does_not_allow_an_ordinary_action() {
    for names in [vec![], vec!["file".into(), "filter".into()]] {
        for (text, word) in [
            ("File complaints.", "File"),
            ("You must file complaints.", "file"),
            ("It is necessary to file complaints.", "file"),
            ("Filter the oil.", "Filter"),
            ("It is necessary to filter the oil.", "filter"),
        ] {
            assert_eq!(rejected(text, &names), [word], "{text}");
        }
    }
}

fn rejected<'a>(text: &'a str, names: &[String]) -> Vec<&'a str> {
    check_descriptive_with_dictionary(text, &dictionary(), names)
        .findings
        .into_iter()
        .filter(|finding| finding.rule == RuleNumber::OneOne)
        .map(|finding| &text[finding.span.start..finding.span.end])
        .collect()
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn a_technical_noun_can_have_only_a_verb_entry() {
    for text in [
        "Keep the backup file in a safe area.",
        "Do the backup of the computer at regular intervals.",
        "Open the file.",
        "Open the files.",
        "Open files.",
        "Open the file that contains the data.",
        "The user opens two files.",
        "The file's name is here.",
        "Files contain data.",
        "The jq filter reads the input file.",
        "Apply the filter to the results.",
        "The filters are in this file.",
        "Save the BACKUP  files.",
        "Open the log file.",
        "The search engine uses a search filter.",
        "The file name is long.",
        "The file is a backup.",
        "Open the saved file.",
        "Select the menu option.",
        "Open the application.",
        "The base of the triangle is short.",
    ] {
        assert_eq!(rejected(text, &[]), Vec::<&str>::new(), "{text}");
    }
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn a_computer_process_has_a_matching_object() {
    for text in [
        "Enter your password.",
        "Enter the new password.",
        "Enter the user name.",
        "You must enter a value.",
        "The user enters the code.",
        "She entered her password.",
        "The user is entering data.",
        "The password was entered.",
        "Filter the results by date.",
        "Filter files by date.",
        "Filter the list of records.",
        "Run the jq filter.",
        "It filters the records.",
        "The program filtered the data.",
        "The filtered results are here.",
        "The results are filtered by date.",
        "Click the button.",
        "Press the Enter key.",
        "Press Enter.",
        "Drag and drop the file.",
        "Copy the text.",
        "Enable the option.",
        "Clear the field.",
        "Minimize the window.",
        "Delete the backup.",
        "Store the files.",
    ] {
        assert_eq!(rejected(text, &[]), Vec::<&str>::new(), "{text}");
    }
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn only_the_technical_use_gets_an_exception() {
    for (text, expected) in [
        ("File a complaint.", "File"),
        ("She files a complaint.", "files"),
        ("The user filed the report.", "filed"),
        ("Enter the engine test area.", "Enter"),
        ("Enter the data center.", "Enter"),
        ("Enter the command room.", "Enter"),
        ("Do not enter the file room.", "enter"),
        ("He enters the room.", "enters"),
        ("The enter of the data.", "enter"),
        ("Filter the oil.", "Filter"),
        ("The pump filters water.", "filters"),
        ("Save the child.", "Save"),
        ("Press the seal.", "Press"),
        ("A person is available as backup.", "backup"),
        ("The backup pilot is here.", "backup"),
        ("The laptop has these main parts.", "main"),
        ("The base of the unit is flat.", "base"),
        ("Open the file. Enter the area.", "Enter"),
        ("Enter. The password is here.", "Enter"),
        ("Filter \"the data\" now.", "Filter"),
        ("Enter the password_id.", "Enter"),
        ("Keep a backup, \"file\" or disk.", "backup"),
        ("Bzorple the file.", "Bzorple"),
    ] {
        assert_eq!(rejected(text, &[]), [expected], "{text}");
    }
    assert_eq!(
        rejected("File a complaint. Open the files.", &["file".into()]),
        ["File"]
    );
    assert_eq!(
        rejected("Filter the water. Filter the results.", &["filter".into()]),
        ["Filter"]
    );
    assert_eq!(
        rejected("Enter the room. Enter the code.", &["enter".into()]),
        ["Enter"]
    );
}

#[test]
#[verifies("rule_ste_technical_context", examples)]
fn software_technical_lexicon_accepts_software_context_and_rejects_general_prose() {
    for text in [
        "By default, ripgrep ignores hidden files when it searches a directory.",
        "The jq program runs the filter and returns an error on invalid input.",
        "Sort object keys in alphabetical order.",
        "Match a single character against the pattern.",
        "Escape metacharacters in the input string.",
        "The parser fails with an error when validation fails.",
        "Return true when the major version matches.",
        "Skip hidden files in the directory.",
        "Handle HTTP requests with a route handler.",
        "Register a route handler for incoming requests.",
        "Use default options for case sensitivity.",
        "Build metadata tags allow leading zeros.",
        "Evaluate the version requirement against a release.",
        "Order versions by major, minor, and patch numbers.",
        "The command returns an exit code of zero.",
        "Keep the same port number when it repeats the request.",
        "Skip broken symbolic links during directory traversal.",
    ] {
        assert_eq!(rejected(text, &[]), Vec::<&str>::new(), "{text}");
    }
    // General non-software uses MUST still be rejected!
    for (text, expected) in [
        ("Turn the brass key.", "key"),
        ("Give the order.", "order"),
        ("In that case, stop.", "case"),
        ("Search the cabin.", "Search"),
        ("Return the wrench.", "Return"),
        ("Ignore the pilot.", "Ignore"),
        ("Skip the meal.", "Skip"),
        ("Escape the building.", "Escape"),
        ("Make a request.", "request"),
        ("Take the main route.", "main"),
        ("Inspect the port wing.", "port"),
        ("A minor scratch appeared.", "minor"),
    ] {
        let got = rejected(text, &[]);
        assert!(
            got.contains(&expected),
            "expected '{expected}' to be rejected in '{text}', got {got:?}"
        );
    }
}
