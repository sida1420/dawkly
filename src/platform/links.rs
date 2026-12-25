mod file;
use url::Url;

pub fn first(block: &dawkly_core::workspace::Block) -> Option<Url> {
    links(block.profile.description.as_deref()?).next()
}

pub fn links(description: &str) -> impl Iterator<Item = Url> + '_ {
    ranges(description).map(|(_, url)| url)
}

// The sorted IANA snapshot keeps detection local, including for private descriptions.
// Refresh from https://data.iana.org/TLD/tlds-alpha-by-domain.txt (lowercase entries).
fn bare_address(text: &str) -> Option<Url> {
    let authority = text.split(['/', '?', '#']).next()?;
    if !authority.contains('.') || authority.contains(['@', '%']) {
        return None;
    }
    let target = Url::parse(&format!("https://{text}")).ok()?;
    let domain = target.domain()?;
    if domain.len() > 253
        || domain.split('.').any(|s| {
            s.is_empty()
                || s.len() > 63
                || s.starts_with('-')
                || s.ends_with('-')
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return None;
    }
    let (_, suffix) = domain.rsplit_once('.')?;
    static SUFFIXES: std::sync::OnceLock<Vec<&str>> = std::sync::OnceLock::new();
    let suffixes = SUFFIXES.get_or_init(|| include_str!("tlds.txt").lines().skip(1).collect());
    suffixes.binary_search(&suffix).ok().map(|_| target)
}

fn parse_explicit_web(text: &str) -> Option<Url> {
    if text.is_empty() || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let has_scheme = text
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("http://"))
        || text
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("https://"));
    let url = if has_scheme {
        Url::parse(text).ok()?
    } else {
        bare_address(text)?
    };
    validate_web_url(&url).ok().map(|()| url)
}

struct TaggedLink<'a> {
    tag_start: usize,
    tag_end: usize,
    inner_range: std::ops::Range<usize>,
    label: Option<&'a str>,
    parsed: Option<Url>,
}

fn find_tag_ci(haystack: &str, tag: &str) -> Option<usize> {
    let len = tag.len();
    haystack.char_indices().find_map(|(i, _)| {
        haystack
            .get(i..i + len)
            .is_some_and(|s| s.eq_ignore_ascii_case(tag))
            .then_some(i)
    })
}

fn parse_open_tag(line: &str, at: usize) -> Option<(usize, &'static str, bool, Option<&str>)> {
    let rest = &line[at..];
    let (prefix, close_tag, is_file) = if rest
        .get(..4)
        .is_some_and(|s| s.eq_ignore_ascii_case("<web"))
    {
        (4, "<web>", false)
    } else if rest
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("<file"))
    {
        (5, "<file>", true)
    } else {
        return None;
    };
    let after = &rest[prefix..];
    let first = after.chars().next()?;
    if first == '>' {
        return Some((at + prefix + 1, close_tag, is_file, None));
    }
    if !matches!(first, ' ' | '\t') {
        return None;
    }
    let gt = after.find('>')?;
    let label_raw = &after[..gt];
    if label_raw.contains('<') {
        return None;
    }
    let label = label_raw.trim();
    Some((
        at + prefix + gt + 1,
        close_tag,
        is_file,
        (!label.is_empty()).then_some(label),
    ))
}

fn next_tagged_link(line: &str, from: usize) -> Option<TaggedLink<'_>> {
    let mut scan = from;
    while let Some(rel) = line[scan..].find('<') {
        let tag_start = scan + rel;
        let Some((inner_start, close_tag, is_file, label)) = parse_open_tag(line, tag_start) else {
            scan = tag_start + 1;
            continue;
        };
        let Some(rel_end) = find_tag_ci(&line[inner_start..], close_tag) else {
            scan = tag_start + 1;
            continue;
        };
        let inner_end = inner_start + rel_end;
        let raw = &line[inner_start..inner_end];
        if raw.contains(['<', '>']) {
            scan = tag_start + 1;
            continue;
        }
        let trimmed = raw.trim();
        let trim_start = inner_start + (raw.len() - raw.trim_start().len());
        let trim_end = trim_start + trimmed.len();
        let parsed = if is_file {
            file::parse(trimmed)
        } else {
            parse_explicit_web(trimmed)
        };
        return Some(TaggedLink {
            tag_start,
            tag_end: inner_end + close_tag.len(),
            inner_range: trim_start..trim_end,
            label,
            parsed,
        });
    }
    None
}

fn auto_ranges(
    segment: &str,
    base_offset: usize,
) -> impl Iterator<Item = (std::ops::Range<usize>, Url)> + '_ {
    // Whole lines and double-quoted paths may include spaces. All offsets
    // refer to the saved text, including when the target needs URL escaping.
    let mut base = base_offset;
    segment
        .split_inclusive(['\n', '"', '<', '>'])
        .flat_map(move |piece| {
            let start = base;
            base += piece.len();
            let text = piece.trim_end_matches(['\n', '"', '<', '>']).trim();
            let offset = start + piece.len() - piece.trim_start().len();
            let file = text.split_once(' ').and_then(|(first, rest)| {
                // A complete filename followed by prose is a single token.
                // Quoting the path makes the whole string unambiguous.
                let rel_start = start - base_offset;
                let quoted = piece.ends_with('"') && segment[..rel_start].ends_with('"');
                if !quoted
                    && (std::path::Path::new(first).extension().is_some()
                        || rest
                            .split_whitespace()
                            .any(|p| p.contains("://") || std::path::Path::new(p).is_absolute()))
                {
                    return None;
                }
                file::parse(text)
            });
            let remaining = if file.is_some() { "" } else { text };
            file.into_iter()
                .map(move |url| (offset..offset + text.len(), url))
                .chain(words(remaining, offset))
        })
}

pub fn ranges(description: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Url)> + '_ {
    let mut out = Vec::new();
    let mut line_start = 0;
    for raw_line in description.split_inclusive('\n') {
        let line = raw_line.trim_end_matches('\n');
        let mut cursor = 0;
        while let Some(tag) = next_tagged_link(line, cursor) {
            if tag.tag_start > cursor {
                out.extend(auto_ranges(
                    &line[cursor..tag.tag_start],
                    line_start + cursor,
                ));
            }
            if let Some(url) = tag.parsed {
                out.push((
                    line_start + tag.inner_range.start..line_start + tag.inner_range.end,
                    url,
                ));
            }
            cursor = tag.tag_end;
        }
        if cursor < line.len() {
            out.extend(auto_ranges(&line[cursor..], line_start + cursor));
        }
        line_start += raw_line.len();
    }
    out.into_iter()
}

/// Formats text for read-only previews: valid `<web>url<web>` / `<file>path<file>`
/// render as just the inner link, and `<web name>url<web>` / `<file name>path<file>`
/// render as just `name`, with link byte ranges mapped into the returned string.
pub fn display(description: &str) -> (String, Vec<(std::ops::Range<usize>, Url)>) {
    let mut out = String::with_capacity(description.len());
    let mut links = Vec::new();
    for raw_line in description.split_inclusive('\n') {
        let has_nl = raw_line.ends_with('\n');
        let line = raw_line.trim_end_matches('\n');
        let mut cursor = 0;
        while let Some(tag) = next_tagged_link(line, cursor) {
            if tag.tag_start > cursor {
                let plain = &line[cursor..tag.tag_start];
                let base = out.len();
                out.push_str(plain);
                links.extend(auto_ranges(plain, base));
            }
            if let Some(url) = tag.parsed {
                let shown = tag.label.unwrap_or(&line[tag.inner_range]);
                let start = out.len();
                out.push_str(shown);
                links.push((start..out.len(), url));
            } else {
                out.push_str(&line[tag.tag_start..tag.tag_end]);
            }
            cursor = tag.tag_end;
        }
        if cursor < line.len() {
            let plain = &line[cursor..];
            let base = out.len();
            out.push_str(plain);
            links.extend(auto_ranges(plain, base));
        }
        if has_nl {
            out.push('\n');
        }
    }
    (out, links)
}

fn words(
    description: &str,
    mut base: usize,
) -> impl Iterator<Item = (std::ops::Range<usize>, Url)> + '_ {
    let delimiter = char::is_whitespace;
    description
        .split_inclusive(delimiter)
        .filter_map(move |piece| {
            let pos = base;
            base += piece.len();
            let word = piece.trim_end_matches(delimiter);
            let candidate = word.trim_start_matches(['(', '[', '{', '“', '‘']);
            let raw = candidate.trim_end_matches(['.', ',', ';', '”', '’']);
            let raw = if candidate.len() < word.len() {
                raw.trim_end_matches([')', ']', '}'])
            } else {
                raw
            };
            if let Some(url) = file::parse(raw) {
                let at = pos + word.len() - candidate.len();
                return Some((at..at + raw.len(), url));
            }
            // Never interpret a Windows path component as a bare hostname.
            if word.contains('\\') {
                return None;
            }
            let explicit = word.char_indices().find_map(|(i, c)| {
                (c.eq_ignore_ascii_case(&'h')
                    && word[..i]
                        .chars()
                        .next_back()
                        .is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
                    && [7, 8].iter().any(|n| {
                        word[i..].get(..*n).is_some_and(|s| {
                            s.eq_ignore_ascii_case("http://") || s.eq_ignore_ascii_case("https://")
                        })
                    }))
                .then_some(i)
            });
            let offset = explicit.unwrap_or_else(|| {
                word.len() - word.trim_start_matches(['(', '[', '{', '“', '‘']).len()
            });
            let mut link = word[offset..]
                .trim_end_matches([']', '}', '”', '’'])
                .trim_end_matches(['.', ',', ';', '!', '?', ':']);
            if link.ends_with(')') {
                let extra = link
                    .matches(')')
                    .count()
                    .saturating_sub(link.matches('(').count());
                let balanced = link.trim_end_matches(')').len().max(link.len() - extra);
                link = &link[..balanced];
            }
            if link.chars().any(char::is_control) {
                return None;
            }
            (if explicit.is_some() {
                Url::parse(link).ok()
            } else {
                bare_address(link)
            })
            .filter(|url| url.has_host() && url.username().is_empty() && url.password().is_none())
            .map(|url| (pos + offset..pos + offset + link.len(), url))
        })
}

fn validate_web_url(url: &Url) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Choose a valid HTTP or HTTPS link.".into());
    }
    Ok(())
}

pub fn open(handle: isize, url: &Url) -> Result<(), String> {
    if url.scheme() == "file" {
        return file::open(handle, url);
    }
    validate_web_url(url)?;
    shell_open(handle, url.as_str())
}

fn shell_open(handle: isize, target: &str) -> Result<(), String> {
    use std::ptr::null;
    use windows_sys::{
        core::w,
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    let path: Vec<_> = target.encode_utf16().chain([0]).collect();
    // SAFETY: `w!("open")` is a static null-terminated UTF-16 string and `path` is a
    // null-terminated UTF-16 buffer live for the synchronous `ShellExecuteW` call.
    let result = unsafe {
        ShellExecuteW(
            handle as _,
            w!("open"),
            path.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open this link.".into());
    }
    Ok(())
}

#[test]
fn web_links_reject_credentials_and_invalid_schemes() {
    let urls:Vec<_>=links("no file:relative https://me:pw@host.com/ https:bad xhttps://example.org/\n(HTTP://example.org/a(b)). https://second.example/?a=2!").collect();
    let padded = format!("http://example.org/a(b){}", ")".repeat(4096));
    assert_eq!(links(&padded).next().unwrap(), urls[0]);
    assert_eq!(urls.len(), 2);
    assert_eq!(urls[0].as_str(), "http://example.org/a(b)");
    assert_eq!(urls[1].as_str(), "https://second.example/?a=2");
}

#[test]
fn bare_domains_keep_original_ranges_and_only_infer_https_for_web_addresses() {
    let desc =
        "📘 (Example.COM/notes), www.example.org:8080/a?x=2#b\nHTTP://example.net/ bücher.de";
    let found: Vec<_> = ranges(desc)
        .map(|(r, u)| (&desc[r], u.to_string()))
        .collect();
    assert_eq!(
        found,
        [
            ("Example.COM/notes", "https://example.com/notes".to_owned()),
            (
                "www.example.org:8080/a?x=2#b",
                "https://www.example.org:8080/a?x=2#b".to_owned()
            ),
            ("HTTP://example.net/", "http://example.net/".to_owned()),
            ("bücher.de", "https://xn--bcher-kva.de/".to_owned()),
        ]
    );
    assert_eq!(links("name@example.org report.pdf x.txt 2.5 127.0.0.1 file:///example.com ftp://example.com bad..com javascript:example.com").count(),0);
}

#[test]
fn file_and_web_links_preserve_order_and_spelling() {
    let desc = "See \"C:\\My Files\\a.txt\" then example.org\nD:\\notes and files\\b.pdf\n\\\\server\\share\\a.zip\nfile:///C:/Work/a%20b.md";
    let found: Vec<_> = ranges(desc)
        .map(|(r, u)| (&desc[r], u.scheme().to_owned()))
        .collect();
    assert_eq!(
        found,
        [
            (r"C:\My Files\a.txt", "file".into()),
            ("example.org", "https".into()),
            (r"D:\notes and files\b.pdf", "file".into()),
            (r"\\server\share\a.zip", "file".into()),
            ("file:///C:/Work/a%20b.md", "file".into())
        ]
    );
    assert_eq!(
        links(r".\foo.zip ./example.com ../readme.md C:readme.md \test.txt").count(),
        0
    );
}

#[test]
fn filenames_do_not_turn_into_websites() {
    for text in [
        r"C:\Documents\Meeting Notes.md",
        r#""C:\Work v1.0\April Notes.zip""#,
        r"C:\O'Brien\notes.txt",
    ] {
        let mut found = ranges(text);
        let (range, url) = found.next().unwrap();
        assert_eq!(&text[range], text.trim_matches('"'));
        assert_eq!(url.scheme(), "file");
        assert!(found.next().is_none());
    }
    let s = r"C:\docs\a.txt and example.org";
    assert_eq!(
        ranges(s).map(|(r, _)| &s[r]).collect::<Vec<_>>(),
        [r"C:\docs\a.txt", "example.org"]
    );
}

#[test]
fn explicit_ipv4_web_urls_are_allowed_while_bare_ipv4_stays_rejected() {
    let desc = "Local http://127.0.0.1:8080 and (https://192.168.0.1/path?a=1#frag).";
    let found: Vec<_> = ranges(desc)
        .map(|(r, u)| (&desc[r], u.to_string()))
        .collect();
    assert_eq!(
        found,
        [
            ("http://127.0.0.1:8080", "http://127.0.0.1:8080/".to_owned()),
            (
                "https://192.168.0.1/path?a=1#frag",
                "https://192.168.0.1/path?a=1#frag".to_owned()
            ),
        ]
    );
    for (_, url) in ranges(desc) {
        assert!(validate_web_url(&url).is_ok(), "{url}");
    }
    assert_eq!(
        links(
            "127.0.0.1:8080 192.168.0.1/path http://me:pw@127.0.0.1:8080 http://999.999.999.999/"
        )
        .count(),
        0
    );
    assert!(validate_web_url(&Url::parse("http://me:pw@127.0.0.1:8080").unwrap()).is_err());
    assert!(open(0, &Url::parse("ftp://example.org/").unwrap()).is_err());
    assert!(open(
        0,
        &Url::parse("file:///C:/nonexistent-dawkly-test-path-99999.txt").unwrap()
    )
    .is_err());
}

#[test]
fn explicit_web_and_file_tags_parse_inner_links_and_enforce_type() {
    let desc = "Read <file>C:\\My Folder\\April Notes.pdf<file> and <web>example.org/docs<web> plus <WEB>http://127.0.0.1:8080<WEB>\nNamed <web Project Docs>https://example.org/a<web> and <file Q4 Report>C:\\Docs\\q4.pdf<file>\nWrong <file>https://example.org<file> and <web Fake>C:\\Docs\\a.txt<web> and <web>http://u:p@host.com<web> and <file>..\\rel.txt<file>";
    let found: Vec<_> = ranges(desc)
        .map(|(r, u)| (&desc[r], u.scheme().to_owned()))
        .collect();
    assert_eq!(
        found,
        [
            (r"C:\My Folder\April Notes.pdf", "file".into()),
            ("example.org/docs", "https".into()),
            ("http://127.0.0.1:8080", "http".into()),
            ("https://example.org/a", "https".into()),
            (r"C:\Docs\q4.pdf", "file".into()),
        ]
    );
    let (shown, mapped) = display(desc);
    assert_eq!(
        shown,
        "Read C:\\My Folder\\April Notes.pdf and example.org/docs plus http://127.0.0.1:8080\nNamed Project Docs and Q4 Report\nWrong <file>https://example.org<file> and <web Fake>C:\\Docs\\a.txt<web> and <web>http://u:p@host.com<web> and <file>..\\rel.txt<file>"
    );
    let labels: Vec<_> = mapped.iter().map(|(r, _)| &shown[r.clone()]).collect();
    assert_eq!(
        labels,
        [
            r"C:\My Folder\April Notes.pdf",
            "example.org/docs",
            "http://127.0.0.1:8080",
            "Project Docs",
            "Q4 Report",
        ]
    );
}

#[test]
fn unclosed_and_nested_tags_do_not_swallow_following_links() {
    let web_line = "<web foo> and <web Docs>https://example.com<web>";
    let mut web_block = dawkly_core::workspace::Block {
        id: "b1".into(),
        activity_id: "a1".into(),
        start: 0,
        end: 60,
        color: "#000000".into(),
        profile: Default::default(),
    };
    web_block.profile.description = Some(web_line.into());
    assert_eq!(first(&web_block).unwrap().as_str(), "https://example.com/");
    assert_eq!(
        links(web_line).map(|u| u.to_string()).collect::<Vec<_>>(),
        ["https://example.com/"]
    );
    assert_eq!(
        ranges(web_line)
            .map(|(r, u)| (&web_line[r], u.to_string()))
            .collect::<Vec<_>>(),
        [("https://example.com", "https://example.com/".to_owned())]
    );
    let (shown_web, mapped_web) = display(web_line);
    assert_eq!(shown_web, "<web foo> and Docs");
    assert_eq!(
        mapped_web
            .iter()
            .map(|(r, u)| (&shown_web[r.clone()], u.as_str()))
            .collect::<Vec<_>>(),
        [("Docs", "https://example.com/")]
    );

    let file_line = r"<file foo> then <file Spec>C:\notes.txt<file>";
    let mut file_block = web_block.clone();
    file_block.profile.description = Some(file_line.into());
    assert_eq!(first(&file_block).unwrap().as_str(), "file:///C:/notes.txt");
    assert_eq!(
        links(file_line).map(|u| u.to_string()).collect::<Vec<_>>(),
        ["file:///C:/notes.txt"]
    );
    assert_eq!(
        ranges(file_line)
            .map(|(r, u)| (&file_line[r], u.to_string()))
            .collect::<Vec<_>>(),
        [(r"C:\notes.txt", "file:///C:/notes.txt".to_owned())]
    );
    let (shown_file, mapped_file) = display(file_line);
    assert_eq!(shown_file, "<file foo> then Spec");
    assert_eq!(
        mapped_file
            .iter()
            .map(|(r, u)| (&shown_file[r.clone()], u.as_str()))
            .collect::<Vec<_>>(),
        [("Spec", "file:///C:/notes.txt")]
    );

    let nested = "<web a<b>c<web> <web>x<y<web> <file p>q<file> <web Ok>https://example.org/1<web> & <file Plan>D:\\plan.md<file>";
    assert_eq!(
        ranges(nested)
            .map(|(r, u)| (&nested[r], u.scheme().to_owned()))
            .collect::<Vec<_>>(),
        [
            ("https://example.org/1", "https".into()),
            (r"D:\plan.md", "file".into()),
        ]
    );
    let (shown_nested, mapped_nested) = display(nested);
    assert_eq!(
        shown_nested,
        "<web a<b>c<web> <web>x<y<web> <file p>q<file> Ok & Plan"
    );
    assert_eq!(
        mapped_nested
            .iter()
            .map(|(r, u)| (&shown_nested[r.clone()], u.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Ok", "https://example.org/1"),
            ("Plan", "file:///D:/plan.md"),
        ]
    );
}
