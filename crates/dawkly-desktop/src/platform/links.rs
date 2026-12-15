use url::Url;

pub fn links(description: &str) -> impl Iterator<Item = Url> + '_ {
    ranges(description).map(|(_, url)| url)
}

pub fn ranges(description: &str) -> impl Iterator<Item = (std::ops::Range<usize>, Url)> + '_ {
    let delimiter = |c: char| c.is_whitespace() || "<>\"'\\".contains(c);
    let mut base = 0;
    description
        .split_inclusive(delimiter)
        .filter_map(move |piece| {
            let pos = base;
            base += piece.len();
            let word = piece.trim_end_matches(delimiter);
            let offset = word.char_indices().find_map(|(i, c)| {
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
            })?;
            let mut link = word[offset..].trim_end_matches(['.', ',', ';', '!', '?', ':']);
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
            Url::parse(link)
                .ok()
                .filter(|url| {
                    url.has_host() && url.username().is_empty() && url.password().is_none()
                })
                .map(|url| (pos + offset..pos + offset + link.len(), url))
        })
}

pub fn open(handle: isize, url: &Url) -> Result<(), String> {
    use std::ptr::null;
    use windows_sys::{
        core::w,
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Choose a valid HTTP or HTTPS link.".into());
    }
    let path: Vec<_> = url.as_str().encode_utf16().chain([0]).collect();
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
fn only_description_web_links_can_open() {
    let urls:Vec<_>=links("no file:///C:/x https://me:pw@host.com/ https:bad xhttps://example.org/\n(HTTP://example.org/a(b)). https://second.example/?a=2!").collect();
    let padded = format!("http://example.org/a(b){}", ")".repeat(4096));
    assert_eq!(links(&padded).next().unwrap(), urls[0]);
    assert_eq!(urls.len(), 2);
    assert_eq!(urls[0].as_str(), "http://example.org/a(b)");
    assert_eq!(urls[1].as_str(), "https://second.example/?a=2");
}
