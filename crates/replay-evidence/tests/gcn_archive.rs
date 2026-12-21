#[path = "../fixtures/gcn_index.rs"]
mod fixture;
use fixture::INDEX;
use replay_evidence::adapters::circulars::archive::{
    ArchiveError, check_document, parse_page, request_url,
};
use replay_evidence::app::gcn::{ArchivePage::*, CircularRequest, Request};
use replay_evidence::app::{MAX_DATA_BYTES, Rejection};

#[test]
fn latest_cannot_fill_a_requested_first_version() -> Result<(), Rejection> {
    let first = CircularRequest::new("765", Some("1"))?;
    for reply in [
        r#"{"circularId":765,"version":2}"#,
        r#"{"circularId":765,"version":"01"}"#,
        r#"{"circularId":765}"#,
    ] {
        assert!(matches!(
            check_document(&first, reply.as_bytes()),
            Err(Rejection::WrongVersion)
        ));
    }
    assert_eq!(
        check_document(&first, br#"{"circularId":765,"version":1}"#)?.as_deref(),
        Some("1")
    );
    let current = CircularRequest::new("765", None)?;
    assert_eq!(check_document(&current, br#"{"circularId":765}"#)?, None);
    assert!(matches!(
        check_document(&current, br#"{"circularId":"0765"}"#),
        Err(Rejection::WrongIdentity)
    ));
    assert!(matches!(
        check_document(&first, br#"{"circularId":765,"version":1,"version":2}"#),
        Err(Rejection::InvalidEvidence)
    ));
    Ok(())
}

#[test]
fn routes_accept_only_bounded_decimal_tokens_and_fixed_pages() -> Result<(), Rejection> {
    for invalid in [
        "",
        "+1",
        "1.0",
        "7 ",
        "１２",
        "-3",
        "1?x=3",
        "../2",
        "4%2F9",
        &"8".repeat(129),
    ] {
        assert!(matches!(
            CircularRequest::new(invalid, None),
            Err(Rejection::InvalidCircularId)
        ));
        assert!(matches!(
            CircularRequest::new("1", Some(invalid)),
            Err(Rejection::InvalidVersion)
        ));
    }
    let number = "0".repeat(128);
    for (version, path) in [
        (None, format!("{number}.json")),
        (Some("001"), format!("{number}/001.json")),
    ] {
        let document = CircularRequest::new(&number, version)?;
        assert_eq!(
            request_url(&Request::Circular(document)),
            format!("https://gcn.nasa.gov/circulars/{path}")
        );
    }
    for (page, n) in [(First, 1), (Second, 2)] {
        assert_eq!(
            request_url(&Request::Archive(page)),
            format!("https://gcn.nasa.gov/circulars?page={n}&limit=5&view=index")
        );
    }
    Ok(())
}

#[test]
fn boundary_uses_actual_ordered_ids_and_page() -> Result<(), ArchiveError> {
    let page = parse_page(First, INDEX.as_bytes())?;
    assert_eq!(page.numbers, ["782", "002", "51", "913", "118"]);
    let edited = INDEX.replace("A correction", "A different subject");
    assert_eq!(page, parse_page(First, edited.as_bytes())?);
    let reordered = INDEX
        .replace("782", "888")
        .replace("002", "782")
        .replace("888", "002");
    assert_ne!(
        page.fingerprint,
        parse_page(First, reordered.as_bytes())?.fingerprint
    );
    let second = INDEX
        .replace("?page=1", "?page=2")
        .replace(
            " usa-current\" aria-label=\"Page 1\" aria-current=\"true\"",
            "\" aria-label=\"Page 1\" aria-current=\"false\"",
        )
        .replace(
            "\" aria-label=\"Page 2\" aria-current=\"false\"",
            " usa-current\" aria-label=\"Page 2\" aria-current=\"true\"",
        );
    let second = parse_page(Second, second.as_bytes())?;
    assert_eq!(page.numbers, second.numbers);
    assert_ne!(page.fingerprint, second.fingerprint);
    Ok(())
}

#[test]
fn broken_entry_or_pagination_invalidates_the_page() {
    for (before, after) in [
        (
            "href=\"/circulars/782",
            "href=\"https://elsewhere.invalid/circulars/782",
        ),
        (
            "href=\"/circulars/782",
            "href=\"//gcn.nasa.gov/circulars/782",
        ),
        (
            ">First &amp; second",
            " href=\"https://elsewhere.invalid/\">First &amp; second",
        ),
        ("href=\"/circulars/782", "data-href=\"/circulars/782"),
        ("value=\"782\"", "value=\"999\""),
        ("value=\"782\"", "role=\"navigation\" value=\"782\""),
        ("782?page=1", "782?page=2"),
        ("782?page=1", "782/../782?page=1"),
        ("limit=5", "limit=4"),
        ("view=index", "view=index&amp;token=private"),
        ("First &amp; second", " "),
        ("</li>", ""),
        ("<ol>", "<ul>"),
        ("usa-pagination__list", "new-pagination"),
        ("aria-current=\"true\"", "aria-current=\"false\""),
        (
            "Page 3\" aria-current=\"false\"",
            "Page 3\" aria-current=\"page\"",
        ),
        (
            "Page 3\" aria-current=\"false\"",
            "Page 3\" aria-current=\"TRUE\"",
        ),
        (
            "Page 3\" aria-current=\"false\"",
            "Page 3\" aria-current=\"unknown\"",
        ),
        (">3</a>", "><span aria-current=\"page\">3</span></a>"),
        (
            "href=\"/circulars?limit",
            "href=\"/circulars?page=2&amp;limit",
        ),
        ("<head>", "<head><base href=\"https://elsewhere.invalid/\">"),
        ("</body>", ""),
    ] {
        let broken = INDEX.replacen(before, after, 1);
        assert!(
            parse_page(First, broken.as_bytes()).is_err(),
            "{before} → {after}"
        );
    }
    let duplicate = INDEX.replace("002", "782");
    assert_eq!(
        parse_page(First, duplicate.as_bytes()),
        Err(ArchiveError::DuplicateEntry)
    );
    let other_page = INDEX.replace("?page=1", "?page=2");
    assert_eq!(
        parse_page(Second, other_page.as_bytes()),
        Err(ArchiveError::InvalidPagination)
    );
}

fn fixture_element<'a>(html: &'a str, open: &str, close: &str) -> Result<&'a str, String> {
    let start = html
        .find(open)
        .ok_or_else(|| format!("missing {open} in archive fixture"))?;
    let rest = &html[start..];
    let end = rest
        .find(close)
        .ok_or_else(|| format!("missing {close} after {open}"))?;
    Ok(&rest[..end + close.len()])
}

#[test]
fn list_and_pager_must_share_one_archive_container() -> Result<(), String> {
    let list = fixture_element(INDEX, "<ol>", "</ol>")?;
    let unrelated = list.replace("782", "444");
    let before_main = INDEX
        .replace(list, "")
        .replace("<main>", &format!("<section>{unrelated}</section><main>"));
    let split = INDEX.replace(
        "</ol>",
        "</ol></div><div class=\"grid-container usa-section\">",
    );
    for html in [
        before_main,
        split,
        INDEX.replace(list, &format!("<section>{unrelated}</section>")),
        INDEX.replace("grid-container usa-section", "grid-container"),
        INDEX.replace("class=\"usa-pagination\"", "class=\"other-navigation\""),
        INDEX.replace(
            "</ol>",
            r#"</ol><div><nav class="usa-pagination"><ul class="usa-pagination__list">
            <li><a class="usa-pagination__button usa-current" aria-current="true" aria-label="Page 2">2</a></li>
            </ul></nav></div>"#,
        ),
        INDEX.replace("</nav></div>", r#"</nav><nav class="usa-pagination"></nav></div>"#),
        INDEX.replace("</ol>", r#"</ol><div><ul class="usa-pagination__list"></ul></div>"#),
    ] {
        assert!(parse_page(First, html.as_bytes()).is_err());
    }
    Ok(())
}

#[test]
fn non_results_cannot_supply_a_missing_or_partial_list() -> Result<(), String> {
    let list = fixture_element(INDEX, "<ol>", "</ol>")?;
    let first = fixture_element(list, "<li", "</li>")?;
    let spare = first.replace("782", "444");
    for replacement in [
        String::new(),
        list.replace(first, ""),
        list.replace(first, &first.repeat(2)),
        list.repeat(2),
        format!("{list}{spare}"),
        format!("{list}<div><ol>{spare}</ol></div>"),
        format!(
            "<section>{}</section>{list}",
            spare.replace(" value=\"444\"", "")
        ),
        format!("<!--{list}-->"),
        format!("<script>const content = '{list}'</script>"),
        format!("<textarea>{list}</textarea>"),
        format!("<nav>{list}</nav>"),
        format!("<nav/>{list}"),
        format!("<div role=\"NAVIGATION\">{list}</div>"),
        format!("<template>{list}</template>"),
        format!("<div hidden>{list}</div>"),
        list.replace('<', "&lt;"),
    ] {
        let fake = INDEX.replace(list, &replacement);
        assert!(parse_page(First, fake.as_bytes()).is_err());
    }
    let extra = INDEX.replace(
        list,
        &format!(
            r#"<nav>{list}</nav><script>{list}</script><template>{list}</template>
            <div hidden>{list}</div>
            <ul class="usa-button-group"><li class="usa-button-group__item">
            <form role="search"><input type="search" name="query"/></form>
            </li><li><a href="/circulars/new?page=1&amp;limit=5&amp;view=index">Submit</a></li></ul>
            {list}"#
        ),
    );
    assert_eq!(
        parse_page(First, INDEX.as_bytes()).map_err(|e| format!("archive fixture: {e:?}"))?,
        parse_page(First, extra.as_bytes())
            .map_err(|e| format!("archive with unrelated elements: {e:?}"))?
    );
    Ok(())
}

#[test]
fn malformed_or_oversized_input_fails_without_exposing_payloads() {
    assert_eq!(
        parse_page(First, b"private\xff"),
        Err(ArchiveError::InvalidMarkup)
    );
    let oversized = vec![b' '; MAX_DATA_BYTES + 1];
    assert_eq!(parse_page(First, &oversized), Err(ArchiveError::TooLarge));
    let nested = "<div>".repeat(65);
    assert_eq!(
        parse_page(First, nested.as_bytes()),
        Err(ArchiveError::TooLarge)
    );
}
