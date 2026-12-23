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

pub fn ranges(description: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Url)> + '_ {
    // Whole lines and double-quoted paths may include spaces. All offsets
    // refer to the saved text, including when the target needs URL escaping.
    let mut base = 0;
    description
        .split_inclusive(['\n', '"', '<', '>'])
        .flat_map(move |piece| {
            let start = base;
            base += piece.len();
            let text = piece.trim_end_matches(['\n', '"', '<', '>']).trim();
            let offset = start + piece.len() - piece.trim_start().len();
            let file = text.split_once(' ').and_then(|(first, rest)| {
                // A complete filename followed by prose is a single token.
                // Quoting the path makes the whole string unambiguous.
                let quoted = piece.ends_with('"') && description[..start].ends_with('"');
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
