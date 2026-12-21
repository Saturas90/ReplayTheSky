//! Validate the GCN index and responses without interpreting report links as
//! destinations. Only a typed selection can produce a request URL.
use crate::app::gcn::{ArchivePage, CircularRequest, Request};
use crate::app::{MAX_DATA_BYTES, Rejection, bounded_decimal_id};
use html5gum::{DefaultEmitter, HtmlString, StartTag, Token, Tokenizer};
use sha2::{Digest, Sha256};

pub const GCN_HOST: &str = "gcn.nasa.gov";
const PAGE_SIZE: usize = 5;

fn query(page: ArchivePage) -> String {
    format!("page={}&limit={PAGE_SIZE}&view=index", page.number())
}

pub fn request_url(request: &Request) -> String {
    match request {
        Request::Archive(page) => format!("https://{GCN_HOST}/circulars?{}", query(*page)),
        Request::Circular(document) => circular_url(document),
    }
}

pub(crate) fn circular_url(document: &CircularRequest) -> String {
    let id = document.number();
    match document.version() {
        Some(version) => format!("https://{GCN_HOST}/circulars/{id}/{version}.json"),
        None => format!("https://{GCN_HOST}/circulars/{id}.json"),
    }
}

/// Check the exact bytes before capture. An unversioned request can return
/// an unknown version. A historical request needs explicit confirmation.
pub fn check_document(
    request: &CircularRequest,
    bytes: &[u8],
) -> Result<Option<String>, Rejection> {
    let report = super::decode::document(bytes, request.number())?;
    if request.version().is_some() && request.version() != report.version.as_deref() {
        return Err(Rejection::WrongVersion);
    }
    Ok(report.version)
}

#[derive(Debug, PartialEq, Eq)]
pub struct PageEntries {
    pub numbers: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveError {
    TooLarge,
    InvalidMarkup,
    InvalidEntry,
    DuplicateEntry,
    InvalidPagination,
}

use ArchiveError::*;

fn attr<'a>(tag: &'a StartTag<()>, key: &str) -> Option<&'a str> {
    let value = tag.attributes.get(key.as_bytes())?;
    std::str::from_utf8(value).ok()
}

fn class(tag: &StartTag<()>, name: &str) -> bool {
    attr(tag, "class").is_some_and(|s| s.split_ascii_whitespace().any(|c| c == name))
}

fn hidden(tag: &StartTag<()>) -> bool {
    attr(tag, "hidden").is_some()
        || attr(tag, "inert").is_some()
        || attr(tag, "aria-hidden").is_some_and(|s| s.eq_ignore_ascii_case("true"))
}

fn navigation(tag: &StartTag<()>) -> bool {
    tag.name == b"nav"
        || attr(tag, "role").is_some_and(|s| {
            s.split_ascii_whitespace()
                .any(|role| role.eq_ignore_ascii_case("navigation"))
        })
}

fn start(
    tokens: &mut impl Iterator<Item = Token>,
    name: &[u8],
) -> Result<StartTag<()>, ArchiveError> {
    match tokens.next() {
        Some(Token::StartTag(tag))
            if tag.name == name && !tag.self_closing && !hidden(&tag) && !navigation(&tag) =>
        {
            Ok(tag)
        }
        _ => Err(InvalidEntry),
    }
}

fn end(tokens: &mut impl Iterator<Item = Token>, name: &[u8]) -> Result<(), ArchiveError> {
    match tokens.next() {
        Some(Token::EndTag(tag)) if tag.name == name => Ok(()),
        _ => Err(InvalidEntry),
    }
}

// Require every row and closing tag. A partially recognized page cannot
// supply a shorter list by silently dropping a broken row.
fn rows(
    tokens: &mut impl Iterator<Item = Token>,
    page: ArchivePage,
) -> Result<Vec<String>, ArchiveError> {
    let mut numbers = Vec::with_capacity(PAGE_SIZE);
    let query = query(page);
    for _ in 0..PAGE_SIZE {
        let item = start(tokens, b"li")?;
        let number = attr(&item, "value")
            .filter(|s| bounded_decimal_id(s))
            .ok_or(InvalidEntry)?;
        let link = start(tokens, b"a")?;
        let expected = format!("/circulars/{number}?{query}");
        if !class(&link, "usa-link")
            || attr(&link, "href") != Some(&expected)
            || !matches!(tokens.next(), Some(Token::String(_)))
        {
            return Err(InvalidEntry);
        }
        end(tokens, b"a")?;
        end(tokens, b"li")?;
        if numbers.iter().any(|id| id == number) {
            return Err(DuplicateEntry);
        }
        numbers.push(number.to_owned());
    }
    end(tokens, b"ol")?;
    Ok(numbers)
}

#[derive(Default)]
struct Pager {
    first: bool,
    second: bool,
}

fn current_marker(tag: &StartTag<()>) -> bool {
    class(tag, "usa-current") || attr(tag, "aria-current").is_some_and(|value| value != "false")
}

impl Pager {
    fn button(&mut self, tag: &StartTag<()>, page: ArchivePage) -> Result<(), ArchiveError> {
        let (seen, target, href) = match attr(tag, "aria-label") {
            Some("Page 1") => (
                &mut self.first,
                ArchivePage::First,
                format!("/circulars?limit={PAGE_SIZE}&view=index"),
            ),
            Some("Page 2") => (
                &mut self.second,
                ArchivePage::Second,
                format!("/circulars?{}", query(ArchivePage::Second)),
            ),
            _ if current_marker(tag) => return Err(InvalidPagination),
            _ => return Ok(()),
        };
        let current = target == page;
        if *seen
            || !class(tag, "usa-pagination__button")
            || class(tag, "usa-current") != current
            || attr(tag, "aria-current") != Some(if current { "true" } else { "false" })
            || attr(tag, "href") != Some(&href)
        {
            return Err(InvalidPagination);
        }
        *seen = true;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Area {
    Root,
    Html,
    Body,
    Main,
    Archive,
    PagerRow,
    PagerCell,
    Navigation,
    Pager,
    PagerItem,
    Menu,
    Inactive,
    Other,
}

// Check the entire visible archive subtree, even below an unfamiliar wrapper.
// The five accepted rows are consumed together by rows() and never reach here.
fn check_archive_tag(tag: &StartTag<()>, parent: Area, in_menu: bool) -> Result<(), ArchiveError> {
    let node = (parent, tag.name.as_slice());
    if (class(tag, "usa-pagination") && !matches!(node, (Area::PagerCell, b"nav")))
        || (class(tag, "usa-pagination__list") && !matches!(node, (Area::Navigation, b"ul")))
        || (class(tag, "usa-pagination__button") && !matches!(node, (Area::PagerItem, b"a")))
    {
        return Err(InvalidPagination);
    }
    if !in_menu
        && ((tag.name == b"ol" && parent != Area::Archive)
            || (tag.name == b"li" && attr(tag, "value").is_some())
            || (tag.name == b"a"
                && attr(tag, "href")
                    .and_then(|href| href.strip_prefix("/circulars/"))
                    .is_some_and(|path| path.starts_with(|c: char| c.is_ascii_digit()))))
    {
        return Err(InvalidEntry);
    }
    Ok(())
}

fn void(name: &[u8]) -> bool {
    matches!(
        name,
        b"area"
            | b"base"
            | b"br"
            | b"col"
            | b"embed"
            | b"hr"
            | b"img"
            | b"input"
            | b"link"
            | b"meta"
            | b"param"
            | b"source"
            | b"track"
            | b"wbr"
    )
}

/// Parse the two newest full index pages. Check explicit nesting instead of
/// allowing browser recovery to invent missing list items or close links.
pub fn parse_page(page: ArchivePage, bytes: &[u8]) -> Result<PageEntries, ArchiveError> {
    if bytes.len() > MAX_DATA_BYTES {
        return Err(TooLarge);
    }
    let html = std::str::from_utf8(bytes).map_err(|_| InvalidMarkup)?;
    let mut emitter = DefaultEmitter::default();
    // Keep script, textarea, title and other raw text out of the tag stream.
    emitter.naively_switch_states(true);
    let mut tokens = Tokenizer::new_with_emitter(html, emitter)
        .flatten()
        .filter(|t| !matches!(t, Token::Comment(_)))
        .filter(|t| !matches!(t, Token::String(s) if s.trim_ascii().is_empty()));
    let mut stack: Vec<(HtmlString, Area)> = Vec::new();
    let mut numbers = None;
    let mut pager: Option<Pager> = None;
    while let Some(token) = tokens.next() {
        let tag = match token {
            Token::StartTag(tag) => tag,
            Token::EndTag(tag) => {
                let (name, area) = stack.pop().ok_or(InvalidMarkup)?;
                if name != tag.name {
                    return Err(InvalidMarkup);
                }
                // A later sibling with the same classes cannot supply the pager.
                if pager.is_none()
                    && (area == Area::Navigation || (area == Area::Archive && numbers.is_some()))
                {
                    return Err(InvalidPagination);
                }
                continue;
            }
            Token::Error(_) | Token::ProcessingInstruction(_) => return Err(InvalidMarkup),
            _ => continue,
        };
        if tag.name == b"base" {
            return Err(InvalidMarkup);
        }
        let parent = stack.last().map_or(Area::Root, |&(_, area)| area);
        let inactive = parent == Area::Inactive || hidden(&tag) || tag.name == b"template";
        if !inactive && stack.iter().any(|(_, area)| *area == Area::Archive) {
            check_archive_tag(
                &tag,
                parent,
                stack.iter().any(|(_, area)| *area == Area::Menu),
            )?;
        }
        if parent == Area::PagerItem && tag.name == b"a" && !inactive && !navigation(&tag) {
            pager
                .as_mut()
                .ok_or(InvalidPagination)?
                .button(&tag, page)?;
        } else if current_marker(&tag) && stack.iter().any(|(_, area)| *area == Area::Navigation) {
            // A marker on a wrapper or another control is ambiguous.
            return Err(InvalidPagination);
        }
        if void(&tag.name) {
            continue;
        }
        // A trailing slash on an HTML container does not end its scope.
        // Only foreign SVG or MathML elements may use that spelling.
        if tag.self_closing {
            if matches!(tag.name.as_slice(), b"svg" | b"math")
                || stack
                    .iter()
                    .any(|(name, _)| matches!(name.as_slice(), b"svg" | b"math"))
            {
                continue;
            }
            return Err(InvalidMarkup);
        }
        if stack.len() >= 64 {
            return Err(TooLarge);
        }
        let area = match (parent, tag.name.as_slice()) {
            _ if inactive => Area::Inactive,
            (Area::PagerCell, b"nav") if class(&tag, "usa-pagination") => {
                if pager.is_some() || current_marker(&tag) {
                    return Err(InvalidPagination);
                }
                Area::Navigation
            }
            _ if navigation(&tag) => Area::Menu,
            (Area::Root, b"html") => Area::Html,
            (Area::Html, b"body") => Area::Body,
            (Area::Body, b"main") => Area::Main,
            (Area::Main, b"div") if class(&tag, "grid-container") && class(&tag, "usa-section") => {
                Area::Archive
            }
            (Area::Archive, b"div") => Area::PagerRow,
            (Area::PagerRow, b"div") => Area::PagerCell,
            (Area::Archive, b"ol") => {
                if numbers.is_some() {
                    return Err(InvalidMarkup);
                }
                numbers = Some(rows(&mut tokens, page)?);
                continue;
            }
            (Area::Navigation, b"ul") if class(&tag, "usa-pagination__list") => {
                if numbers.is_none() || pager.is_some() {
                    return Err(InvalidPagination);
                }
                pager = Some(Pager::default());
                Area::Pager
            }
            (Area::Pager, b"li") => Area::PagerItem,
            _ => Area::Other,
        };
        stack.push((tag.name, area));
    }
    if !stack.is_empty() {
        return Err(InvalidMarkup);
    }
    let numbers = numbers.ok_or(InvalidMarkup)?;
    if !pager.is_some_and(|p| p.first && p.second) {
        return Err(InvalidPagination);
    }
    // The ordered decimal IDs and requested page define the boundary.
    // Volatile tooltip IDs, titles and navigation never enter this digest.
    let mut digest = Sha256::new();
    digest.update([page.number()]);
    for number in &numbers {
        digest.update(number.as_bytes());
        digest.update([0]);
    }
    Ok(PageEntries {
        numbers,
        fingerprint: format!("{:x}", digest.finalize()),
    })
}
