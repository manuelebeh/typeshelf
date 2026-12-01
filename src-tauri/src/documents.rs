//! The fonts of the documents open in design applications, as their plugins report them:
//! what is there, what Typeshelf turned on, what is missing or of another version.

use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Reports kept: the most recently updated documents.
const KEPT: usize = 20;

#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct DocumentFont {
    pub name: String,
    /// "available" | "activated" | "inactive" | "missing" | "otherVersion" | "error"
    pub state: &'static str,
    pub family: Option<String>,
    /// Version of the copy in use, or of the one that would be.
    pub version: Option<String>,
    pub wanted_version: Option<String>,
    /// Version turned off so that the right one could be used.
    pub replaced: Option<String>,
    /// "library" or "google" for fonts Typeshelf turned on.
    pub source: Option<&'static str>,
    pub in_library: bool,
    pub message: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub client: String,
    pub document: Option<String>,
    pub fonts: Vec<DocumentFont>,
    pub updated_at: i64,
}

/// What a request changed, for the main window.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub report: Report,
    /// Something the user has not been shown yet: the card opens on its own.
    pub open: bool,
    /// Fonts were turned on or off: the library view is out of date.
    pub activated: bool,
}

struct Entry {
    report: Report,
    /// The problems already shown, so that checking again does not open the card again.
    seen: BTreeSet<(String, &'static str)>,
}

#[derive(Default)]
pub struct Documents {
    /// Oldest first.
    entries: Vec<Entry>,
}

fn problems(fonts: &[DocumentFont]) -> BTreeSet<(String, &'static str)> {
    fonts.iter().filter(|f| !matches!(f.state, "available" | "activated")).map(|f| (f.name.clone(), f.state)).collect()
}

/// A font Typeshelf turned on for this document keeps saying so when the document is checked again.
fn remember(old: &DocumentFont, mut new: DocumentFont) -> DocumentFont {
    if new.state == "available" && old.state == "activated" {
        new.state = "activated";
        new.source = old.source;
    }
    if new.replaced.is_none() && new.version == old.version {
        new.replaced = old.replaced.clone();
    }
    new
}

impl Documents {
    /// Takes the entry of a document out, or makes one.
    fn take(&mut self, client: &str, document: Option<&str>) -> Entry {
        match self.entries.iter().position(|e| e.report.client == client && e.report.document.as_deref() == document) {
            Some(i) => self.entries.remove(i),
            None => Entry {
                report: Report { client: client.into(), document: document.map(Into::into), fonts: Vec::new(), updated_at: 0 },
                seen: BTreeSet::new(),
            },
        }
    }

    fn keep(&mut self, entry: Entry) {
        self.entries.push(entry);
        if self.entries.len() > KEPT {
            self.entries.remove(0);
        }
    }

    /// Every font of the document, as it stands: replaces the previous list.
    pub fn check(&mut self, client: &str, document: &str, fonts: Vec<DocumentFont>, now: i64) -> Change {
        let mut entry = self.take(client, Some(document));
        let old: BTreeMap<&str, &DocumentFont> = entry.report.fonts.iter().map(|f| (f.name.as_str(), f)).collect();
        let fonts: Vec<DocumentFont> = fonts
            .into_iter()
            .map(|f| match old.get(f.name.as_str()) {
                Some(before) => remember(before, f),
                None => f,
            })
            .collect();
        let found = problems(&fonts);
        let open = !found.is_empty() && !found.is_subset(&entry.seen);
        entry.seen = found;
        entry.report.fonts = fonts;
        entry.report.updated_at = now;
        let report = entry.report.clone();
        self.keep(entry);
        Change { report, open, activated: false }
    }

    /// What an activation did to some of the fonts of a document (or of an unnamed one).
    pub fn activated(&mut self, client: &str, document: Option<&str>, fonts: Vec<DocumentFont>, changed: bool, now: i64) -> Change {
        let mut entry = self.take(client, document);
        // Without a document there is nothing to add to.
        if document.is_none() {
            entry.report.fonts.clear();
        }
        for font in fonts {
            match entry.report.fonts.iter_mut().find(|f| f.name == font.name) {
                Some(before) => *before = remember(before, font),
                None => entry.report.fonts.push(font),
            }
        }
        let found = problems(&entry.report.fonts);
        let open = changed || !found.is_subset(&entry.seen);
        entry.seen = found;
        entry.report.updated_at = now;
        let report = entry.report.clone();
        self.keep(entry);
        Change { report, open, activated: changed }
    }

    /// Most recent first.
    pub fn reports(&self) -> Vec<Report> {
        self.entries.iter().rev().map(|e| e.report.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(name: &str, state: &'static str) -> DocumentFont {
        DocumentFont { name: name.into(), state, ..Default::default() }
    }

    #[test]
    fn opens_only_for_something_new() {
        let mut documents = Documents::default();
        assert!(!documents.check("Ps", "a", vec![font("A", "available")], 1).open);
        let missing = vec![font("A", "available"), font("B", "missing")];
        assert!(documents.check("Ps", "a", missing.clone(), 2).open);
        assert!(!documents.check("Ps", "a", missing.clone(), 3).open, "already shown");
        assert!(documents.check("Ps", "b", missing.clone(), 4).open, "another document");
        assert!(!documents.check("Ps", "a", vec![font("A", "available"), font("B", "available")], 5).open);
        assert!(documents.check("Ps", "a", missing, 6).open, "missing again");
        assert_eq!(documents.reports().iter().map(|r| r.document.clone().unwrap()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn keeps_what_was_turned_on() {
        let mut documents = Documents::default();
        documents.check("Ai", "a", vec![font("A", "inactive")], 1);
        let on = DocumentFont { source: Some("library"), ..font("A", "activated") };
        assert!(documents.activated("Ai", Some("a"), vec![on], true, 2).open);
        let again = documents.check("Ai", "a", vec![font("A", "available")], 3);
        assert!(!again.open);
        assert_eq!((again.report.fonts[0].state, again.report.fonts[0].source), ("activated", Some("library")));
    }

    #[test]
    fn forgets_the_oldest_documents() {
        let mut documents = Documents::default();
        for i in 0..KEPT + 3 {
            documents.check("Ps", &i.to_string(), vec![font("A", "available")], i as i64);
        }
        assert_eq!(documents.reports().len(), KEPT);
        assert_eq!(documents.reports()[0].document.as_deref(), Some("22"));
    }
}
