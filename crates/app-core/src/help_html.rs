//! Reads a GMAT help page (ISO-8859-1 HTML) as plain text blocks.
//!
//! This is a small tag scanner. It never recurses, so deeply nested or broken
//! markup cannot overflow the stack, and every index is checked, so it cannot
//! panic on any input.

use crate::help_library::HelpBlock;

/// The title and the text blocks of one page.
pub(crate) struct ParsedPage {
    pub(crate) title: String,
    pub(crate) blocks: Vec<HelpBlock>,
}

/// Title text kept, in bytes (the title is trimmed to this on a broken page).
const MAX_TITLE_BYTES: usize = 1200;
/// Longest entity name (without `&` and `;`) that is decoded.
const MAX_ENTITY_CHARS: usize = 12;
/// Elements whose whole content is dropped.
const RAW_SKIP: &[&str] = &["script", "style"];
/// DocBook navigation classes. An element with one of them is dropped whole.
const NAV_CLASSES: &[&str] = &["navheader", "navfooter"];
/// Elements with no closing tag. They never open a skip.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];
/// Elements that end the current text block.
const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "table",
    "tr",
    "td",
    "th",
    "ul",
    "ol",
    "dl",
    "dt",
    "dd",
    "blockquote",
    "section",
    "article",
    "hr",
    "caption",
];

/// The kind of text block being collected.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Paragraph,
    Heading,
    Item,
    Code,
}

/// An element whose content is dropped until its closing tag. `depth` counts
/// nested elements with the same name.
struct Skip {
    tag: String,
    depth: u32,
}

struct Scanner {
    chars: Vec<char>,
    pos: usize,
    title: String,
    in_title: bool,
    in_head: bool,
    skip: Option<Skip>,
    kind: Kind,
    pre: bool,
    buf: String,
    blocks: Vec<HelpBlock>,
}

/// Parses the bytes of one help page. Each byte is one ISO-8859-1 code point.
pub(crate) fn parse_page(bytes: &[u8]) -> ParsedPage {
    let chars: Vec<char> = bytes.iter().map(|&byte| char::from(byte)).collect();
    let mut scanner = Scanner::new(chars);
    scanner.run();
    ParsedPage {
        title: scanner.title.trim().to_string(),
        blocks: scanner.blocks,
    }
}

impl Scanner {
    fn new(chars: Vec<char>) -> Self {
        Self {
            chars,
            pos: 0,
            title: String::new(),
            in_title: false,
            in_head: false,
            skip: None,
            kind: Kind::Paragraph,
            pre: false,
            buf: String::new(),
            blocks: Vec::new(),
        }
    }

    fn run(&mut self) {
        while self.pos < self.chars.len() {
            if self.chars[self.pos] == '<' {
                self.markup();
            } else {
                self.text();
            }
        }
        self.break_block();
    }

    /// Handles a run of text up to the next `<`. The run is never empty.
    fn text(&mut self) {
        let start = self.pos;
        let mut end = start;
        while end < self.chars.len() && self.chars[end] != '<' {
            end += 1;
        }
        self.pos = end;
        let decoded = decode_entities(&self.chars[start..end]);
        for c in decoded {
            self.emit(c);
        }
    }

    /// Routes one character to the title, the text block, or nowhere.
    fn emit(&mut self, c: char) {
        if self.in_title {
            self.push_title(c);
        } else if !self.in_head && self.skip.is_none() {
            self.push_text(c);
        }
    }

    fn push_text(&mut self, c: char) {
        if c == '\r' {
            return;
        }
        if self.pre {
            self.buf.push(c);
        } else if c.is_whitespace() {
            if !self.buf.is_empty() && !self.buf.ends_with(' ') {
                self.buf.push(' ');
            }
        } else {
            self.buf.push(c);
        }
    }

    fn push_title(&mut self, c: char) {
        if self.title.len() >= MAX_TITLE_BYTES {
            return;
        }
        if c.is_whitespace() {
            if !self.title.is_empty() && !self.title.ends_with(' ') {
                self.title.push(' ');
            }
        } else {
            self.title.push(c);
        }
    }

    /// Handles a tag, comment, declaration or a stray `<` at `self.pos`.
    /// Always moves `self.pos` forward.
    fn markup(&mut self) {
        let start = self.pos;
        if self.starts_with(start, "<!--") {
            let end = self
                .find_seq(start + 4, "-->")
                .map_or(self.chars.len(), |index| index + 3);
            self.pos = end;
            return;
        }
        let next = self.chars.get(start + 1).copied();
        if matches!(next, Some('!') | Some('?')) {
            let end = self
                .find_char(start + 1, '>')
                .map_or(self.chars.len(), |i| i + 1);
            self.pos = end;
            return;
        }
        let closing = next == Some('/');
        let name_start = if closing { start + 2 } else { start + 1 };
        let starts_name = self
            .chars
            .get(name_start)
            .is_some_and(|c| c.is_ascii_alphabetic());
        if !starts_name {
            self.pos = start + 1;
            self.emit('<');
            return;
        }
        let mut name_end = name_start;
        while name_end < self.chars.len() && is_name_char(self.chars[name_end]) {
            name_end += 1;
        }
        let name: String = self.chars[name_start..name_end]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        let end = self.tag_end(name_end);
        let attrs: String = self.chars[name_end..end]
            .iter()
            .collect::<String>()
            .to_ascii_lowercase();
        let self_closing = end > name_end && self.chars.get(end - 1) == Some(&'/');
        self.pos = (end + 1).min(self.chars.len());
        self.apply_tag(&name, &attrs, closing, self_closing);
    }

    fn apply_tag(&mut self, name: &str, attrs: &str, closing: bool, self_closing: bool) {
        if self.skip.is_some() {
            self.skip_tag(name, closing, self_closing);
            return;
        }
        if self.in_title {
            // Any tag ends the title, so a missing `</title>` cannot swallow the page.
            self.in_title = false;
            if closing && name == "title" {
                return;
            }
            // Any other tag here is body content, so the head is over too.
            self.in_head = false;
        }
        if closing {
            self.close_tag(name);
        } else {
            self.open_tag(name, attrs, self_closing);
        }
    }

    /// Index of the `>` that ends a tag, or the input length. A quote counts
    /// only after `=`, so a stray apostrophe cannot hide the rest of the page.
    /// A quote that never closes, or a `<` inside one, falls back to the first
    /// `>`, so an unclosed quote cannot swallow the rest of the page.
    fn tag_end(&self, from: usize) -> usize {
        let mut quote: Option<char> = None;
        let mut prev = ' ';
        for (index, &c) in self.chars.iter().enumerate().skip(from) {
            quote = match quote {
                Some(open) if c == open => None,
                Some(_) if c == '<' => return self.first_gt(from),
                Some(open) => Some(open),
                None if c == '>' => return index,
                None if (c == '"' || c == '\'') && prev == '=' => Some(c),
                None => None,
            };
            prev = c;
        }
        self.first_gt(from)
    }

    /// Index of the first `>` at or after `from`, or the input length.
    fn first_gt(&self, from: usize) -> usize {
        self.find_char(from, '>').unwrap_or(self.chars.len())
    }

    fn skip_tag(&mut self, name: &str, closing: bool, self_closing: bool) {
        let Some(skip) = self.skip.as_mut() else {
            return;
        };
        if skip.tag != name {
            return;
        }
        if closing {
            skip.depth = skip.depth.saturating_sub(1);
        } else if !self_closing {
            skip.depth = skip.depth.saturating_add(1);
        }
        if skip.depth == 0 {
            self.skip = None;
            self.break_block();
        }
    }

    fn open_tag(&mut self, name: &str, attrs: &str, self_closing: bool) {
        if !self_closing && RAW_SKIP.contains(&name) {
            self.skip = Some(Skip {
                tag: name.to_string(),
                depth: 1,
            });
            return;
        }
        let has_nav_class = NAV_CLASSES.iter().any(|class| class_has(attrs, class));
        if !self_closing && !VOID_TAGS.contains(&name) && has_nav_class {
            self.break_block();
            self.skip = Some(Skip {
                tag: name.to_string(),
                depth: 1,
            });
            return;
        }
        match name {
            "head" => self.in_head = true,
            "body" => self.in_head = false,
            "title" => {
                if self.title.is_empty() {
                    self.in_title = true;
                }
            }
            "pre" => {
                self.break_block();
                self.kind = Kind::Code;
                self.pre = true;
            }
            "li" => {
                self.break_block();
                self.kind = Kind::Item;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.break_block();
                self.kind = Kind::Heading;
            }
            "br" => {
                let c = if self.pre { '\n' } else { ' ' };
                self.emit(c);
            }
            _ => {
                if BLOCK_TAGS.contains(&name) {
                    self.break_block();
                }
            }
        }
    }

    fn close_tag(&mut self, name: &str) {
        match name {
            "head" => self.in_head = false,
            "pre" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.break_block();
                self.kind = Kind::Paragraph;
                if name == "pre" {
                    self.pre = false;
                }
            }
            _ => {
                if BLOCK_TAGS.contains(&name) {
                    self.break_block();
                }
            }
        }
    }

    /// Ends the current text block and stores it if it has text.
    fn break_block(&mut self) {
        let raw = std::mem::take(&mut self.buf);
        let text = if self.kind == Kind::Code {
            raw.trim_matches('\n').to_string()
        } else {
            raw.trim().to_string()
        };
        if text.trim().is_empty() {
            return;
        }
        let block = match self.kind {
            Kind::Paragraph => HelpBlock::Paragraph(text),
            Kind::Heading => HelpBlock::Heading(text),
            Kind::Item => HelpBlock::ListItem(text),
            Kind::Code => HelpBlock::Code(text),
        };
        self.blocks.push(block);
    }

    fn starts_with(&self, at: usize, pattern: &str) -> bool {
        pattern
            .chars()
            .enumerate()
            .all(|(offset, c)| self.chars.get(at + offset) == Some(&c))
    }

    fn find_seq(&self, from: usize, pattern: &str) -> Option<usize> {
        (from..self.chars.len()).find(|&index| self.starts_with(index, pattern))
    }

    fn find_char(&self, from: usize, wanted: char) -> Option<usize> {
        (from..self.chars.len()).find(|&index| self.chars[index] == wanted)
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == ':' || c == '_'
}

/// True when the `class` attribute (not `data-class`) has `class` as a whole class name.
fn class_has(attrs: &str, class: &str) -> bool {
    const KEY: &str = "class=";
    let mut from = 0;
    while let Some(found) = attrs[from..].find(KEY) {
        let pos = from + found;
        let whole_name = attrs[..pos]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let value = attr_value(&attrs[pos + KEY.len()..]);
        if whole_name && value.split_whitespace().any(|token| token == class) {
            return true;
        }
        from = pos + KEY.len();
    }
    false
}

/// The value of the attribute whose value starts at `text`: the text inside its
/// quotes, or the first word when it is not quoted.
fn attr_value(text: &str) -> &str {
    match text.chars().next() {
        Some(quote @ ('"' | '\'')) => text[1..].split(quote).next().unwrap_or(""),
        _ => text.split_whitespace().next().unwrap_or(""),
    }
}

/// Decodes `&name;`, `&#n;` and `&#xh;` entities. Unknown ones stay as text.
fn decode_entities(chars: &[char]) -> Vec<char> {
    let mut out = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        let entity = if chars[index] == '&' {
            entity_at(chars, index)
        } else {
            None
        };
        match entity {
            Some((decoded, used)) => {
                out.extend(decoded);
                index += used;
            }
            None => {
                out.push(chars[index]);
                index += 1;
            }
        }
    }
    out
}

/// The decoded text of the entity that starts at `amp`, and how many input
/// characters it used.
fn entity_at(chars: &[char], amp: usize) -> Option<(Vec<char>, usize)> {
    let limit = (amp + MAX_ENTITY_CHARS + 2).min(chars.len());
    let semi = (amp + 1..limit).find(|&index| chars[index] == ';')?;
    let name_chars = &chars[amp + 1..semi];
    if name_chars.iter().any(|c| c.is_whitespace()) {
        return None;
    }
    let name: String = name_chars.iter().collect();
    let decoded: Vec<char> = match name.strip_prefix('#') {
        Some(number) => vec![numeric_entity(number)?],
        None => named_entity(&name)?.chars().collect(),
    };
    Some((decoded, semi + 1 - amp))
}

fn numeric_entity(number: &str) -> Option<char> {
    let value = match number
        .strip_prefix('x')
        .or_else(|| number.strip_prefix('X'))
    {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => number.parse::<u32>().ok()?,
    };
    char::from_u32(value)
}

fn named_entity(name: &str) -> Option<&'static str> {
    let text = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "copy" => "\u{a9}",
        "reg" => "\u{ae}",
        "trade" => "\u{2122}",
        "deg" => "\u{b0}",
        "plusmn" => "\u{b1}",
        "times" => "\u{d7}",
        "middot" => "\u{b7}",
        "micro" => "\u{b5}",
        "sup2" => "\u{b2}",
        "sup3" => "\u{b3}",
        "pi" => "\u{3c0}",
        "le" => "\u{2264}",
        "ge" => "\u{2265}",
        "ne" => "\u{2260}",
        "minus" => "\u{2212}",
        "ndash" => "\u{2013}",
        "mdash" => "\u{2014}",
        "hellip" => "\u{2026}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201c}",
        "rdquo" => "\u{201d}",
        _ => return None,
    };
    Some(text)
}
