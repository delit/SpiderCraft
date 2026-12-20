//! First HTML pass: scan the raw token stream for document-structure faults.
//!
//! A standards-compliant parser repairs broken documents, so the finished tree cannot show that
//! a second `<head>` or a stray `<div>` in the head was ever there. This scan runs only the
//! tokenizer and tracks just enough state to see those faults (ARCHITECTURE §4.2).

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StructureFacts {
    /// Number of `<head>` start tags written in the source.
    pub head_tags: u32,
    /// Number of `<body>` start tags written in the source.
    pub body_tags: u32,
    /// First thing inside `<head>` that isn't allowed there, e.g. `<div>` or `text`.
    pub invalid_in_head: Option<String>,
    pub invalid_in_head_line: Option<u64>,
    /// Description of the first ordering fault, e.g. `<p> before <html>`.
    pub order_problem: Option<String>,
    /// Deepest element nesting, estimated from start and end tags.
    pub max_depth: u32,
}

#[derive(Default)]
struct State {
    facts: StructureFacts,
    depth: u32,
    seen_html: bool,
    in_head: bool,
    /// First start tag (or text) seen, other than `<html>`.
    first_content: Option<String>,
    /// Something not allowed in the head; only a fault if `</head>` or `<body>` follows, because
    /// HTML lets authors leave those tags out.
    candidate: Option<(String, u64)>,
    /// Inside `<svg>`, `<math>` or `<template>`: (element name, nesting depth).
    nested: Option<(String, u32)>,
    /// Inside an element whose content is plain text (`<title>`, `<script>`, …).
    raw_element: Option<String>,
}

impl State {
    fn confirm_candidate(&mut self) {
        if let Some((what, line)) = self.candidate.take()
            && self.facts.invalid_in_head.is_none()
        {
            self.facts.invalid_in_head = Some(what);
            self.facts.invalid_in_head_line = Some(line);
        }
    }

    fn order(&mut self, before: &str) {
        if self.facts.order_problem.is_none()
            && let Some(first) = &self.first_content
        {
            self.facts.order_problem = Some(format!("{first} before {before}"));
        }
    }
}

struct Scan(RefCell<State>);

fn raw_kind(name: &str) -> Option<RawKind> {
    match name {
        "title" | "textarea" => Some(RawKind::Rcdata),
        "style" | "xmp" | "iframe" | "noembed" | "noframes" => Some(RawKind::Rawtext),
        "script" => Some(RawKind::ScriptData),
        _ => None,
    }
}

/// Metadata content: what the HTML parser keeps inside `<head>`.
fn allowed_in_head(name: &str) -> bool {
    matches!(
        name,
        "base"
            | "basefont"
            | "bgsound"
            | "link"
            | "meta"
            | "noframes"
            | "noscript"
            | "script"
            | "style"
            | "template"
            | "title"
    )
}

impl Scan {
    fn start(&self, tag: &Tag, line: u64) -> TokenSinkResult<()> {
        let mut s = self.0.borrow_mut();
        let name = tag.name.to_string();

        if let Some((outer, depth)) = &mut s.nested {
            let breaks_out = outer != "template" && matches!(name.as_str(), "head" | "body");
            if !breaks_out {
                if *outer == name && !tag.self_closing {
                    *depth += 1;
                }
                // Raw-text rules apply inside <template>, but not inside SVG or MathML.
                if outer == "template"
                    && let Some(k) = raw_kind(&name)
                {
                    return TokenSinkResult::RawData(k);
                }
                return TokenSinkResult::Continue;
            }
            s.nested = None;
        }

        match name.as_str() {
            "html" => {
                if !s.seen_html {
                    s.order("<html>");
                }
                s.seen_html = true;
                return TokenSinkResult::Continue;
            }
            "head" => {
                s.facts.head_tags += 1;
                if s.facts.head_tags == 1 {
                    s.order("<head>");
                    s.in_head = s.facts.body_tags == 0;
                }
            }
            "body" => {
                s.facts.body_tags += 1;
                if s.in_head {
                    s.confirm_candidate();
                    s.in_head = false;
                }
            }
            _ => {
                if s.in_head && s.candidate.is_none() && !allowed_in_head(&name) {
                    s.candidate = Some((format!("<{name}>"), line));
                }
            }
        }
        if s.first_content.is_none() {
            s.first_content = Some(format!("<{name}>"));
        }
        if matches!(name.as_str(), "svg" | "math" | "template") && !tag.self_closing {
            s.nested = Some((name, 1));
            return TokenSinkResult::Continue;
        }
        if name == "plaintext" {
            return TokenSinkResult::Plaintext;
        }
        if let Some(k) = raw_kind(&name) {
            s.raw_element = Some(name);
            return TokenSinkResult::RawData(k);
        }
        TokenSinkResult::Continue
    }

    fn end(&self, tag: &Tag) {
        let mut s = self.0.borrow_mut();
        let name: &str = &tag.name;
        if let Some((outer, depth)) = &mut s.nested {
            if outer == name {
                *depth -= 1;
                if *depth == 0 {
                    s.nested = None;
                }
            }
            return;
        }
        if s.raw_element.as_deref() == Some(name) {
            s.raw_element = None;
        }
        if name == "head" && s.in_head {
            s.confirm_candidate();
            s.in_head = false;
        }
    }

    fn text(&self, text: &str, line: u64) {
        let mut s = self.0.borrow_mut();
        if s.nested.is_some() || s.raw_element.is_some() || text.trim().is_empty() {
            return;
        }
        if s.in_head && s.candidate.is_none() {
            s.candidate = Some(("text".into(), line));
        }
        if s.first_content.is_none() {
            s.first_content = Some("text".into());
        }
    }
}

/// Elements without content, or whose end tag is routinely left out; they don't build depth.
fn adds_no_depth(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
            | "p"
            | "li"
            | "dt"
            | "dd"
            | "option"
            | "optgroup"
            | "tr"
            | "td"
            | "th"
            | "thead"
            | "tbody"
            | "tfoot"
    )
}

impl TokenSink for Scan {
    type Handle = ();

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<()> {
        if let Token::TagToken(tag) = &token
            && !tag.self_closing
            && !adds_no_depth(&tag.name)
        {
            let mut s = self.0.borrow_mut();
            s.depth = match tag.kind {
                TagKind::StartTag => s.depth + 1,
                TagKind::EndTag => s.depth.saturating_sub(1),
            };
            s.facts.max_depth = s.facts.max_depth.max(s.depth);
        }
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => return self.start(&tag, line),
            Token::TagToken(tag) => self.end(&tag),
            Token::CharacterTokens(t) => self.text(&t, line),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// Scan a decoded HTML document.
pub fn scan_structure(html: &str) -> StructureFacts {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));
    let tok = Tokenizer::new(
        Scan(RefCell::new(State::default())),
        TokenizerOpts::default(),
    );
    while !input.is_empty() {
        let _ = tok.feed(&input);
    }
    tok.end();
    tok.sink.0.into_inner().facts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_documents_have_no_faults() {
        for html in [
            "<!doctype html><html><head><title>a</title></head><body><p>x</p></body></html>",
            // Optional tags left out, as HTML allows.
            "<!doctype html><html><head><title>a</title><body><p>x</p>",
            "<html><head><title>a</title><p>x</p>",
            // Tags inside scripts, titles, comments and SVG are not document structure.
            "<html><head><script>var a='<body><head><div>';</script><title>the <body> tag</title>\
             <!-- <head> --></head><body><svg><title>icon</title></svg><textarea><body></textarea></body></html>",
            "<html><head><template><body><div>x</div></template></head><body></body></html>",
        ] {
            let f = scan_structure(html);
            assert_eq!(f.head_tags, 1, "{html}");
            assert!(f.body_tags <= 1, "{html}");
            assert_eq!(f.invalid_in_head, None, "{html}");
            assert_eq!(f.order_problem, None, "{html}");
        }
    }

    #[test]
    fn finds_invalid_elements_and_text_in_head() {
        let f =
            scan_structure("<html><head>\n<div>x</div><title>a</title></head><body></body></html>");
        assert_eq!(f.invalid_in_head.as_deref(), Some("<div>"));
        assert_eq!(f.invalid_in_head_line, Some(2));
        let f = scan_structure("<html><head><title>a</title>oops</head><body></body></html>");
        assert_eq!(f.invalid_in_head.as_deref(), Some("text"));
        let f = scan_structure(
            "<html><head><noscript><img src=p.gif></noscript><title>a</title></head><body></body></html>",
        );
        assert_eq!(f.invalid_in_head.as_deref(), Some("<img>"));
    }

    #[test]
    fn counts_head_and_body_and_checks_order() {
        let f = scan_structure("<html><head></head><head></head><body></body><body></body></html>");
        assert_eq!((f.head_tags, f.body_tags), (2, 2));
        let f = scan_structure("<html><title>a</title><p>x</p></html>");
        assert_eq!((f.head_tags, f.body_tags), (0, 0));
        let f = scan_structure("<p>x</p><html><head></head><body></body></html>");
        assert_eq!(f.order_problem.as_deref(), Some("<p> before <html>"));
        let f = scan_structure("<html><body><head></head></body></html>");
        assert_eq!(f.order_problem.as_deref(), Some("<body> before <head>"));
    }
}
