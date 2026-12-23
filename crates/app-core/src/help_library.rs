//! GMAT's help pages: read one page as text blocks, or search them.
//!
//! The pages are the HTML files in `<engine folder>/docs/help/html`. A page
//! name is the file stem. Only plain stems are accepted, and a symbolic link
//! is never followed, so a name from a model or a user cannot reach a file
//! outside the help folder.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::help_html::parse_page;

/// Most bytes read from one help page file (2 MiB).
pub const MAX_PAGE_BYTES: u64 = 2 * 1024 * 1024;
/// Most hits one search returns.
pub const MAX_HITS: usize = 20;
/// Longest page name accepted, in characters.
const MAX_NAME_CHARS: usize = 100;
/// Excerpt length, in characters.
const EXCERPT_CHARS: usize = 200;
/// Characters shown before the first match in an excerpt.
const EXCERPT_LEAD: usize = 60;

/// One text block of a help page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpBlock {
    Heading(String),
    Paragraph(String),
    Code(String),
    ListItem(String),
}

impl HelpBlock {
    /// The text of the block, without its kind.
    pub fn text(&self) -> &str {
        match self {
            Self::Heading(text)
            | Self::Paragraph(text)
            | Self::Code(text)
            | Self::ListItem(text) => text,
        }
    }
}

/// One help page as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPage {
    pub name: String,
    pub title: String,
    pub blocks: Vec<HelpBlock>,
}

/// One page that matched a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpHit {
    pub name: String,
    pub title: String,
    pub excerpt: String,
}

/// Errors from the help library.
#[derive(Debug, Error)]
pub enum HelpError {
    #[error("help is not installed")]
    NotInstalled,
    #[error("unknown help page: {0}")]
    UnknownPage(String),
    #[error("help page {name} cannot be read: {source}")]
    Unreadable {
        name: String,
        #[source]
        source: io::Error,
    },
}

/// The GMAT help pages in one folder.
#[derive(Debug, Clone)]
pub struct HelpLibrary {
    dir: PathBuf,
}

impl HelpLibrary {
    /// A library over the folder that holds the `.html` files. Nothing is read yet.
    pub fn open(help_dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: help_dir.into(),
        }
    }

    /// A library over `<engine_dir>/docs/help/html`.
    pub fn from_engine_dir(engine_dir: &Path) -> Self {
        Self::open(engine_dir.join("docs").join("help").join("html"))
    }

    /// Reads one page. `name` is a file stem such as `Achieve`.
    pub fn page(&self, name: &str) -> Result<HelpPage, HelpError> {
        if !is_plain_name(name) {
            return Err(HelpError::UnknownPage(name.to_string()));
        }
        let bytes = self.read_bytes(name)?;
        let parsed = parse_page(&bytes);
        let title = if parsed.title.is_empty() {
            name.to_string()
        } else {
            parsed.title
        };
        Ok(HelpPage {
            name: name.to_string(),
            title,
            blocks: parsed.blocks,
        })
    }

    /// Finds pages that contain every word of `query` (case-insensitive).
    /// Title matches come first. `limit` is capped at `MAX_HITS`. An empty
    /// query gives no hits.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<HelpHit>, HelpError> {
        let names = self.page_names()?;
        let words = query_words(query);
        let limit = limit.min(MAX_HITS);
        if words.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let mut ranked: Vec<(u8, HelpHit)> = Vec::new();
        for name in names {
            // A page that cannot be read is left out of the search.
            let Ok(page) = self.page(&name) else {
                continue;
            };
            if let Some(entry) = rank_page(&page, &words) {
                ranked.push(entry);
            }
        }
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(ranked.into_iter().take(limit).map(|(_, hit)| hit).collect())
    }

    fn read_bytes(&self, name: &str) -> Result<Vec<u8>, HelpError> {
        if !self.dir.is_dir() {
            return Err(HelpError::NotInstalled);
        }
        let path = self.dir.join(format!("{name}.html"));
        // symlink_metadata does not follow a link, so a link is not a file here.
        let is_file = fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
        if !is_file {
            return Err(HelpError::UnknownPage(name.to_string()));
        }
        let file = File::open(&path).map_err(|source| HelpError::Unreadable {
            name: name.to_string(),
            source,
        })?;
        let mut limited = file.take(MAX_PAGE_BYTES);
        let mut bytes = Vec::new();
        limited
            .read_to_end(&mut bytes)
            .map_err(|source| HelpError::Unreadable {
                name: name.to_string(),
                source,
            })?;
        Ok(bytes)
    }

    /// Stems of the `.html` regular files in the folder, sorted.
    fn page_names(&self) -> Result<Vec<String>, HelpError> {
        if !self.dir.is_dir() {
            return Err(HelpError::NotInstalled);
        }
        let entries = fs::read_dir(&self.dir).map_err(|source| HelpError::Unreadable {
            name: "help folder".to_string(),
            source,
        })?;
        let mut names = Vec::new();
        for entry in entries.flatten() {
            let os_name = entry.file_name();
            let Some(file_name) = os_name.to_str() else {
                continue;
            };
            let Some(stem) = file_name.strip_suffix(".html") else {
                continue;
            };
            let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
            if is_plain_name(stem) && is_file {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }
}

/// True for a name made of ASCII letters, digits, `_` and `-` only.
pub(crate) fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The lowercase character of `c` (one character for one, so offsets match the original).
pub(crate) fn lower_char(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn query_words(query: &str) -> Vec<Vec<char>> {
    query
        .split_whitespace()
        .map(|word| word.chars().map(lower_char).collect::<Vec<char>>())
        .collect()
}

/// The rank (0 for a title match) and hit for a page that has every word.
fn rank_page(page: &HelpPage, words: &[Vec<char>]) -> Option<(u8, HelpHit)> {
    let body: Vec<&str> = page.blocks.iter().map(HelpBlock::text).collect();
    let original: Vec<char> = format!("{}\n{}", page.title, body.join("\n"))
        .chars()
        .collect();
    let folded: Vec<char> = original.iter().map(|&c| lower_char(c)).collect();
    if !contains_all(&folded, words) {
        return None;
    }
    let title_folded: Vec<char> = page.title.chars().map(lower_char).collect();
    let rank = if contains_all(&title_folded, words) {
        0
    } else {
        1
    };
    let first = find(&folded, words.first()?)?;
    let start = first.saturating_sub(EXCERPT_LEAD);
    let end = (start + EXCERPT_CHARS).min(original.len());
    let excerpt: String = original[start..end]
        .iter()
        .map(|&c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    Some((
        rank,
        HelpHit {
            name: page.name.clone(),
            title: page.title.clone(),
            excerpt: excerpt.trim().to_string(),
        },
    ))
}

fn contains_all(haystack: &[char], words: &[Vec<char>]) -> bool {
    words.iter().all(|word| find(haystack, word).is_some())
}

/// Index of the first occurrence of `needle` in `haystack`.
fn find(haystack: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len())
        .find(|&index| haystack[index..index + needle.len()] == *needle)
}
