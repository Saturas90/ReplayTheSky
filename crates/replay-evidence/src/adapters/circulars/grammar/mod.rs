//! gcn-text-1 accepts small, explicit clauses. An unsupported assertion
//! remains source text. It never falls back to paragraph-wide matching.
mod measurements;
pub(super) use measurements::location;

use super::MAX_ID;
use crate::adapters::digits;
use crate::app::Rejection;
use crate::core::reports::{Detail, Reading, Span};
use std::collections::BTreeSet;

const MAX_CLAIMS: usize = 512;
const MAX_CLAUSE_BYTES: usize = 2048;

#[derive(Clone, Copy)]
struct Token<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

impl Token<'_> {
    fn subject(self, field: &'static str) -> Span {
        Span {
            field,
            role: "subject",
            start: self.start,
            end: self.end,
            text: self.text.into(),
        }
    }
}

struct Clause<'a, 'words> {
    field: &'static str,
    source: &'a str,
    words: &'words [Token<'a>],
}

impl Clause<'_, '_> {
    fn word(&self, n: usize) -> &str {
        self.words.get(n).map_or("", |token| token.text)
    }

    fn indices(&self, name: &str) -> Vec<usize> {
        self.words
            .iter()
            .enumerate()
            .filter_map(|(i, t)| t.text.eq_ignore_ascii_case(name).then_some(i))
            .collect()
    }

    fn span(&self, role: &'static str, first: usize, last: usize) -> Span {
        let start = self.words[first].start;
        let end = self.words[last].end;
        Span {
            field: self.field,
            role,
            start,
            end,
            text: self.source[start..end].to_owned(),
        }
    }

    fn passage(&self) -> Span {
        self.span("clause", 0, self.words.len() - 1)
    }

    fn unresolved(&self, reason: &'static str) -> Reading {
        Reading {
            kind: "unresolved",
            target: None,
            detail: Detail::Gap { reason },
            passage: self.passage(),
            context: vec![],
        }
    }
}

fn label(kind: &'static str, target: &str, passage: Span) -> Reading {
    Reading {
        kind,
        target: Some(target.to_owned()),
        detail: Detail::None,
        passage,
        context: vec![],
    }
}

#[derive(Default)]
struct Extractor {
    claims: Vec<Reading>,
    references: BTreeSet<String>,
    clauses: usize,
}

#[derive(Default)]
struct Scope<'a> {
    object: Option<Token<'a>>,
    ambiguous: bool,
}

impl<'a> Scope<'a> {
    fn add(&mut self, subject: Token<'a>) {
        if self.object.is_some_and(|s| s.text != subject.text) {
            self.ambiguous = true;
        }
        self.object = Some(subject);
    }
    fn single(&self) -> Option<Token<'a>> {
        self.object.filter(|_| !self.ambiguous)
    }
}

pub(super) fn extract(
    subject: Option<&str>,
    body: Option<&str>,
) -> Result<Vec<Reading>, Rejection> {
    let mut parser = Extractor::default();
    for (field, source) in [("subject", subject), ("body", body)] {
        if let Some(source) = source {
            parser.field(field, source)?;
        }
    }
    // Validate every anchor in the exact decoded field, including context
    // carried from a different clause. Invalid spans cannot be published.
    for claim in &parser.claims {
        for span in std::iter::once(&claim.passage).chain(&claim.context) {
            let source = if span.field == "body" { body } else { subject };
            if source.and_then(|s| s.get(span.start..span.end)) != Some(&span.text) {
                return Err(Rejection::InvalidEvidence);
            }
        }
    }
    Ok(parser.claims)
}

impl Extractor {
    fn push(&mut self, claim: Reading) -> Result<(), Rejection> {
        if self.claims.len() >= MAX_CLAIMS {
            return Err(Rejection::TooLarge);
        }
        self.claims.push(claim);
        Ok(())
    }

    fn field(&mut self, field: &'static str, source: &str) -> Result<(), Rejection> {
        let mut scope = Scope::default();
        let mut start = 0;
        let mut quoted = false;
        let mut in_quote = false;
        let mut quote_block = false;
        for (i, ch) in source.char_indices().chain([(source.len(), '\0')]) {
            if matches!(ch, '"' | '“' | '”') {
                in_quote = match ch {
                    '“' => true,
                    '”' => false,
                    _ => !in_quote,
                };
                quoted = true;
            }
            if i < source.len() && !matches!(ch, '.' | ';' | '!' | '?' | '\n') {
                continue;
            }
            if ch == '.'
                && (source[start..i].ends_with("Circ")
                    || (i >= start + 2
                        && source
                            .get(i - 2..i)
                            .is_some_and(|s| s.eq_ignore_ascii_case("vs"))
                        && source[start..i - 2]
                            .chars()
                            .next_back()
                            .is_none_or(char::is_whitespace))
                    || (i > start
                        && source.as_bytes()[i - 1].is_ascii_digit()
                        && source.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)))
            {
                continue;
            }
            let part = &source[start..i];
            if part.len() > MAX_CLAUSE_BYTES {
                let end = start + part.floor_char_boundary(256);
                self.push(Reading {
                    kind: "unresolved",
                    target: None,
                    detail: Detail::Gap {
                        reason: "Clause exceeds the grammar limit. Excerpt only",
                    },
                    passage: Span {
                        field,
                        role: "excerpt",
                        start,
                        end,
                        text: source[start..end].into(),
                    },
                    context: vec![],
                })?;
                scope = Scope::default();
            } else {
                // A block header owns the whole paragraph. Only a comparison
                // without such a header can consume the newline as a soft wrap.
                let header =
                    (ch == '\n' && part.trim_end().ends_with(':')).then(|| tokens(part, start));
                let starts_block = header.as_deref().is_some_and(quote_header);
                if ch == '\n' && !starts_block && comparison_wrap(part, &source[i + 1..]) {
                    continue;
                }
                let words = header.unwrap_or_else(|| tokens(part, start));
                let mut from = 0;
                let mut restricted = quoted || quote_block || ch == '?';
                for to in 0..=words.len() {
                    if to != words.len() && !split(&words, from, to) {
                        continue;
                    }
                    let mut fragment = &words[from..to];
                    if fragment.last().is_some_and(|t| t.text == ",") {
                        fragment = &fragment[..fragment.len() - 1];
                    }
                    if !fragment.is_empty() {
                        let c = Clause {
                            field,
                            source,
                            words: fragment,
                        };
                        self.clause(&c, restricted, &mut scope)?;
                        restricted |= uncertain(fragment);
                    }
                    from = to + 1;
                }
                if starts_block || (ch == '\n' && words.last().is_some_and(|w| comparison(w.text)))
                {
                    quote_block = true;
                }
            }
            if ch == '\n' && part.trim().is_empty() && source[..start].ends_with('\n') {
                scope = Scope::default();
                quote_block = false;
            }
            quoted = in_quote;
            start = i + ch.len_utf8();
        }
        Ok(())
    }

    fn references(&mut self, c: &Clause<'_, '_>) -> Result<(), Rejection> {
        for i in 0..c.words.len() {
            let Some(first) = citation_number(c, i) else {
                continue;
            };
            let last = citation_end(c, i, first);
            for j in (first..=last).filter(|&j| digits(c.word(j))) {
                if c.word(j).len() > MAX_ID {
                    return Err(Rejection::TooLarge);
                }
                if self.references.insert(c.word(j).into()) {
                    let mut reference = label("reference", c.word(j), c.span("number", j, j));
                    reference.context.push(c.span("citation", i, first - 1));
                    self.push(reference)?;
                }
            }
        }
        Ok(())
    }

    fn clause<'a>(
        &mut self,
        c: &Clause<'a, '_>,
        quoted: bool,
        scope: &mut Scope<'a>,
    ) -> Result<(), Rejection> {
        self.clauses += 1;
        if self.clauses > 4096 {
            return Err(Rejection::TooLarge);
        }
        let before = self.claims.len();
        self.references(c)?;
        if !quoted
            && c.word(0) == "Rubin"
            && matches!(c.word(1), "warning" | "caution")
            && !c.words[1..]
                .iter()
                .any(|w| object(w.text) || instrument(w.text).is_some())
        {
            *scope = Scope::default();
            return self.push(label("caution", "Rubin", c.passage()));
        }
        if quoted || uncertain(c.words) {
            *scope = Scope::default();
            return self.push(c.unresolved("Comparison, quotation, plan or uncertain statement"));
        }

        let negative = [
            "not", "no", "never", "without", "neither", "failed", "unlikely",
        ]
        .iter()
        .any(|word| !c.indices(word).is_empty());
        let mut objects = vec![];
        let mut instruments = vec![];
        for (i, token) in c.words.iter().enumerate() {
            if !negative && let Some((name, end)) = event(c, i) {
                self.push(label("event", &name, c.span("event", i, end)))?;
            }
            if let Some(name) = instrument(token.text) {
                if i > 0 && c.word(i - 1) == "/" && (i < 2 || !valid_prefix(c.word(i - 2), name)) {
                    *scope = Scope::default();
                    return self.push(c.unresolved("Unsupported instrument namespace"));
                }
                let span = c.span("instrument", i, i);
                instruments.push((i, name));
                self.push(label("instrument", name, span))?;
            }
            if object(token.text) {
                objects.push(i);
            }
        }

        if objects.len() > 1 {
            scope.ambiguous = true;
            return self.push(c.unresolved("Multiple possible subjects"));
        }
        if let Some(&i) = objects.first() {
            let prior_candidate = scope.single().is_some()
                && self.claims.last().is_some_and(|r| r.kind == "proposed");
            let token = c.words[i];
            let predicate: Vec<_> = c
                .words
                .iter()
                .skip(1)
                .map(|w| w.text.to_ascii_lowercase())
                .collect();
            let kind = if i == 0
                && (predicate == ["is", "a", "candidate"]
                    || predicate == ["is", "a", "candidate", "counterpart"])
            {
                Some("proposed")
            } else if i == 0
                && (predicate == ["is", "not", "a", "candidate"]
                    || (prior_candidate && predicate == ["is", "not"])
                    || predicate == ["is", "not", "a", "counterpart"]
                    || predicate == ["is", "not", "a", "candidate", "counterpart"])
            {
                Some("denied")
            } else {
                None
            };
            if let Some(kind) = kind {
                if negative {
                    scope.ambiguous = true;
                } else {
                    scope.add(token);
                }
                let mut reading = label(kind, c.word(i), c.passage());
                reading.context.push(token.subject(c.field));
                return self.push(reading);
            }
            scope.add(token);
        }

        if c.field == "body"
            && !negative
            && instruments.is_empty()
            && let Some(reading) = measurements::photometry(c, scope, objects.first().copied())
        {
            return self.push(reading);
        }
        *scope = Scope::default();
        if negative || !objects.is_empty() || !c.indices("mag").is_empty() {
            return self.push(c.unresolved("Unsupported subject, polarity or measurement"));
        }
        if c.field == "body" {
            if !c.indices("RA").is_empty()
                || !c.indices("Dec").is_empty()
                || !c.indices("radius").is_empty()
            {
                return self.push(measurements::position(c, &instruments).unwrap_or_else(|| {
                    c.unresolved("Unsupported or ambiguous instrument, coordinates, radius or unit")
                }));
            }
            if !c.indices("trigger").is_empty() {
                return self.push(
                    measurements::trigger(c, &instruments)
                        .unwrap_or_else(|| c.unresolved("Unscoped or unsupported trigger")),
                );
            }
            if let [(_, "Rubin")] = instruments.as_slice()
                && ["warning", "caution", "artifact", "artefact", "spurious"]
                    .iter()
                    .any(|w| !c.indices(w).is_empty())
            {
                return self.push(label("caution", "Rubin", c.passage()));
            }
        }
        if self.claims.len() == before {
            self.push(c.unresolved("Outside the supported grammar"))?;
        }
        Ok(())
    }
}

fn citation_number(c: &Clause<'_, '_>, marker: usize) -> Option<usize> {
    if !matches!(c.word(marker), "GCN" | "GCNs") {
        return None;
    }
    let mut first = marker + 1;
    if matches!(c.word(first), "Circ." | "Circular" | "Circulars") {
        first += 1;
    }
    (digits(c.word(first)) && c.word(first + 1) != "%").then_some(first)
}

// A comparison can end a list only when its connector leads directly
// to another numbered citation. A word like "similar" can modify a count.
fn citation_comparison(c: &Clause<'_, '_>, at: usize) -> bool {
    let target = match c.word(at).to_ascii_lowercase().as_str() {
        "vs" | "vs." | "versus" | "like" | "unlike" => at + 1,
        "compared" if c.word(at + 1).eq_ignore_ascii_case("with") => at + 2,
        "compared" | "similar" if c.word(at + 1).eq_ignore_ascii_case("to") => at + 2,
        _ => return false,
    };
    citation_number(c, target).is_some()
}

// The marker identifies the first number. Validate each comma-delimited
// continuation as a whole before emitting any of it. "3 and 4 sources"
// shares one noun, just as "3 and 4%" shares one unit.
fn citation_end(c: &Clause<'_, '_>, marker: usize, first: usize) -> usize {
    // The report subject may follow a comparison heading. A citation in
    // a prepositional phrase can instead precede a numeric subject, as
    // in "Of the sources in GCNs ..., 5 and 6 agree".
    const PREDICATES: &[&str] = &[
        "agree", "are", "cite", "confirm", "describe", "differ", "disagree", "discuss", "give",
        "have", "indicate", "list", "mention", "provide", "quote", "refer", "report", "show",
        "suggest", "support", "were",
    ];
    let mut start = marker;
    if start > 0 && c.word(start - 1).eq_ignore_ascii_case("both") {
        start -= 1;
    }
    let subject = start == 0
        || (start == 3
            && matches!(c.word(0).to_ascii_lowercase().as_str(), "for" | "by" | "in")
            && c.word(1).eq_ignore_ascii_case("comparison")
            && c.word(2) == ",");
    let plural = c.word(marker) == "GCNs" || c.word(first - 1) == "Circulars";
    let mut last = first;
    while matches!(c.word(last + 1), "," | "and") {
        let mut end = last + 2;
        if c.word(last + 1) == "," && c.word(end) == "and" {
            end += 1;
        }
        if !digits(c.word(end)) {
            break;
        }
        while c.word(end + 1) == "and" {
            if c.word(end + 3) == "%" {
                // In "GCNs A, B and P%" the plural label scopes A and B.
                // After a singular citation or an already complete list,
                // leave the coordinated percentages together in the prose.
                return if plural && last == first { end } else { last };
            }
            if !digits(c.word(end + 2)) {
                break;
            }
            end += 2;
        }
        let next = c.word(end + 1);
        if !(matches!(next, "" | ")" | "]" | "," | ":" | "and")
            || citation_comparison(c, end + 1)
            || (subject && PREDICATES.contains(&next)))
        {
            break;
        }
        last = end;
        if c.word(last - 1) == "and" {
            break;
        }
    }
    last
}

fn comparison(word: &str) -> bool {
    [
        "compared",
        "comparison",
        "unlike",
        "similar",
        "versus",
        "vs",
        "vs.",
        "like",
    ]
    .iter()
    .any(|marker| word.eq_ignore_ascii_case(marker))
}

fn quote_header(words: &[Token<'_>]) -> bool {
    words.last().is_some_and(|w| w.text == ":")
        && words.iter().any(|w| {
            comparison(w.text)
                || matches!(
                    w.text.to_ascii_lowercase().as_str(),
                    "quote" | "quotes" | "quoted"
                )
        })
}

fn comparison_wrap(before: &str, after: &str) -> bool {
    let after = after.trim_start_matches(|ch: char| ch != '\n' && ch.is_whitespace());
    if after.starts_with('\n') || after.is_empty() || before.trim().is_empty() {
        return false;
    }
    let last = before
        .split_whitespace()
        .next_back()
        .unwrap_or("")
        .trim_end_matches([',', ':']);
    let first = after.split_whitespace().next().unwrap_or("");
    comparison(last) || comparison(first)
}

fn uncertain(words: &[Token<'_>]) -> bool {
    words.iter().any(|t| {
        comparison(t.text)
            || matches!(
                t.text.to_ascii_lowercase().as_str(),
                "plans"
                    | "plan"
                    | "planned"
                    | "planning"
                    | "will"
                    | "would"
                    | "could"
                    | "may"
                    | "might"
                    | "if"
                    | "possibly"
                    | "possible"
                    | "perhaps"
                    | "quote"
                    | "quotes"
                    | "quoted"
                    | "future"
                    | "example"
                    | "hypothetical"
            )
            || t.text.contains(['<', '>'])
    })
}

fn instrument(word: &str) -> Option<&'static str> {
    Some(match word {
        "FXT" => "Einstein Probe/FXT",
        "WXT" => "Einstein Probe/WXT",
        "ECLAIRs" => "SVOM/ECLAIRs",
        "MXT" => "SVOM/MXT",
        "VT" => "SVOM/VT",
        "COLIBRÍ" => "COLIBRÍ",
        "ZTF" => "ZTF",
        "Rubin" => "Rubin",
        _ => return None,
    })
}

fn valid_prefix(prefix: &str, name: &str) -> bool {
    match prefix {
        "EP" => name.starts_with("Einstein Probe/"),
        "SVOM" => name.starts_with("SVOM/"),
        _ => false,
    }
}

pub(in crate::adapters) fn object(token: &str) -> bool {
    token.strip_prefix("ZTF").is_some_and(|tail| {
        !tail.is_empty() && token.len() <= MAX_ID && tail.bytes().all(|c| c.is_ascii_alphanumeric())
    })
}

fn event(c: &Clause<'_, '_>, i: usize) -> Option<(String, usize)> {
    let name = c.word(i);
    let (prefix, token, last) = if name == "GRB" {
        ("GRB", c.word(i + 1), i + 1)
    } else if let Some(tail) = name.strip_prefix("GRB") {
        ("GRB", tail, i)
    } else {
        ("EP", name.strip_prefix("EP")?, i)
    };
    (matches!(token.len(), 6 | 7)
        && token.as_bytes()[..6].iter().all(u8::is_ascii_digit)
        && token.as_bytes().get(6).is_none_or(u8::is_ascii_alphabetic))
    .then(|| (format!("{prefix}{token}"), last))
}

fn split(words: &[Token<'_>], from: usize, i: usize) -> bool {
    let word = words[i].text;
    if matches!(word, "but" | "whereas" | "while") {
        return true;
    }
    if !matches!(word, "and" | ",") {
        return false;
    }
    let Some(next) = words.get(i + 1) else {
        return false;
    };
    let left = &words[from..i];
    (object(next.text)
        && left
            .iter()
            .any(|w| matches!(w.text, "candidate" | "counterpart")))
        || (instrument(next.text).is_some()
            && left
                .iter()
                .any(|w| matches!(w.text, "Dec" | "trigger" | "candidate")))
}

fn tokens(part: &str, offset: usize) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut push = |start: usize, end: usize| {
        if start < end {
            tokens.push(Token {
                text: &part[start..end],
                start: offset + start,
                end: offset + end,
            });
        }
    };
    let mut from = 0;
    for (i, ch) in part.char_indices() {
        let separator = matches!(
            ch,
            '(' | ')' | '[' | ']' | ',' | '=' | '%' | '°' | '′' | '″' | '±' | '/' | '"' | '“' | '”'
        ) || (ch == ':'
            && !(i > 0
                && part.as_bytes()[i - 1].is_ascii_digit()
                && part.as_bytes().get(i + 1).is_some_and(u8::is_ascii_digit)));
        if ch.is_whitespace() || separator {
            push(from, i);
            from = i + ch.len_utf8();
            if separator {
                push(i, from);
            }
        }
    }
    push(from, part.len());
    tokens
}
