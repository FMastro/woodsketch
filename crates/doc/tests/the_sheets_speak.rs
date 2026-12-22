//! The shop sheets are the one thing WoodSketch makes that is printed and carried to the bench,
//! so they are written in the language the app is set to. Nothing holds that but a test: a
//! sentence written into `doc` as a literal still renders, still looks right in English, and is
//! the one piece of the page a translation can never reach.
//!
//! So this speaks a catalog where every key the sheets ask for says a marker instead of words,
//! renders every sheet, and fails if any English is left standing. It is `doc`'s half of
//! `i18n::nothing_on_screen_is_written_into_the_code`, which reads `ui-egui` and `tools` for
//! literals handed to a widget; here there are no widgets, only a page of HTML, so what it reads
//! is the page.
//!
//! It is an integration test rather than a unit one because the language is global and `doc`'s
//! unit tests run in parallel threads asserting English.

use woodsketch_doc::{cutlist, cutplan, cutsheet, movement, samples};

/// English, read where `i18n` keeps it: the keys are what the markers are built from.
const ENGLISH_CATALOG: &str = include_str!("../../i18n/i18n/en-US.ftl");

/// What a translated page is allowed to say besides the markers: a part's name, a material, a
/// number. Anything built from English words belongs in the catalog.
const ENGLISH: [&str; 24] = [
    "the", "and", "from", "with", "into", "each", "this", "that", "their", "there", "them", "its", "for", "are", "was", "were", "have", "has", "been", "make",
    "cut", "glue", "size", "parts",
];

/// Every key in the catalog, said as `[key]` and nothing else, so anything else on the page is a
/// word the code wrote itself.
fn markers() -> String {
    let mut out = String::new();
    for line in ENGLISH_CATALOG.lines() {
        let line = line.trim_end();
        // A key's own line: `name = value`. Continuations are indented, comments start with #.
        let Some((key, _)) = line.split_once(" = ") else { continue };
        if key.starts_with('#') || key.starts_with(' ') || key.starts_with('-') || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        out.push_str(key);
        out.push_str(" = [");
        out.push_str(key);
        out.push_str("]\n");
    }
    out
}

/// The page with its tags, styles, scripts and markers taken out: the words left are the words
/// the code wrote.
fn prose(html: &str) -> String {
    // A whole `<style>`, `<script>` or `<svg>` block is not prose.
    let mut text = html.to_owned();
    for tag in ["style", "script", "svg"] {
        let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
        let mut kept = String::new();
        let mut at = text.as_str();
        while let Some(i) = at.find(&open) {
            kept.push_str(&at[..i]);
            at = match at[i..].find(&close) {
                Some(j) => &at[i + j + close.len()..],
                None => "",
            };
        }
        kept.push_str(at);
        text = kept;
    }
    // Then the tags themselves, and then the markers, which are `[key]`.
    let mut words = String::new();
    let mut inside = false;
    for c in text.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => words.push(c),
            _ => {}
        }
    }
    let mut cleaned = String::new();
    let mut at = words.as_str();
    while let Some(i) = at.find('[') {
        cleaned.push_str(&at[..i]);
        at = match at[i..].find(']') {
            Some(j) => &at[i + j + 1..],
            None => "",
        };
    }
    cleaned.push_str(at);
    cleaned
}

/// The lines of a page that still carry English, so a failure names them rather than naming the
/// words it found and leaving somebody to go looking.
fn english_left(html: &str) -> Vec<String> {
    let english = |line: &str| line.split(|c: char| !c.is_ascii_alphabetic()).any(|w| ENGLISH.contains(&w.to_ascii_lowercase().as_str()));
    prose(html).lines().map(str::trim).filter(|l| !l.is_empty()).filter(|l| english(l)).map(|l| l.chars().take(120).collect()).collect()
}

#[test]
fn every_word_on_a_shop_sheet_comes_from_the_catalog() {
    // `speak_source` is what a translator previewing their own file uses, and it starts speaking
    // what it is given: every key here says its own name, so a word on the page that isn't a
    // marker is a word the code wrote.
    assert!(woodsketch_i18n::speak_source("xx-XX", &markers()), "the marker catalog has to parse");

    let doc = samples::SAMPLES[0].build().expect("the first sample builds");
    let scene = doc.scene();
    let list = cutlist::cut_list(scene);

    // The build sheets: a page per part, then how it goes together.
    let sheets = woodsketch_doc::buildsheet::to_html(scene, &list, "[title]");
    let left = english_left(&sheets);
    assert!(left.is_empty(), "the build sheets still say this in English:\n{}", left.join("\n"));

    // The cut sheet: what to buy and how to cut it.
    let plans = cutplan::plan_all(scene, &list);
    let cut = cutsheet::to_html(scene, &list, &plans, "[title]");
    let left = english_left(&cut);
    assert!(left.is_empty(), "the cut sheet still says this in English:\n{}", left.join("\n"));

    // The movement check, which is sentences rather than a page.
    let report = movement::check(scene, scene.moisture_swing());
    for part in &report.parts {
        assert!(english_left(&part.name).is_empty(), "a moving part: {}", part.name);
    }
    for conflict in &report.conflicts {
        assert!(english_left(&conflict.describe()).is_empty(), "a movement conflict: {}", conflict.describe());
    }
    for allowed in &report.allowed {
        assert!(english_left(&allowed.describe()).is_empty(), "something free to move: {}", allowed.describe());
    }

    woodsketch_i18n::set_language(woodsketch_i18n::BASE);
}
