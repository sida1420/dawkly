//! Recognize Windows file references without accessing the filesystem.
use std::path::{Component, Path, PathBuf, Prefix};
use url::Url;

fn valid_path(path: &Path) -> bool {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    if !matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(_, _)) || !path.is_absolute() {
        return false;
    }
    let Some(raw) = path.to_str() else {
        return false;
    };
    let tail = if matches!(prefix.kind(), Prefix::Disk(_)) {
        &raw[2..]
    } else {
        raw
    };
    !tail.contains([':', '*', '?', '"', '<', '>', '|'])
        && !tail.chars().any(char::is_control)
        && tail
            .split(['/', '\\'])
            .all(|part| !part.ends_with(['.', ' ']))
}

fn decode(url: &Url) -> Option<PathBuf> {
    if url.scheme() != "file"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.to_file_path().ok()?;
    valid_path(&path).then_some(path)
}

pub(super) fn parse(text: &str) -> Option<Url> {
    if text
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("file://"))
    {
        let url = Url::parse(text).ok()?;
        decode(&url)?;
        return Some(url);
    }
    let path = Path::new(text);
    if !valid_path(path) {
        return None;
    }
    Url::from_file_path(path).ok()
}

fn document(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "pdf"
            | "doc"
            | "docx"
            | "ppt"
            | "pptx"
            | "xls"
            | "xlsx"
            | "csv"
            | "rtf"
            | "odt"
            | "ods"
            | "odp"
            | "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "gif"
            | "bmp"
            | "wav"
            | "mp3"
            | "mp4"
            | "mkv"
            | "mov"
            | "flac"
            | "zip"
    )
}

fn confirm(handle: isize, path: &Path, warning: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO,
    };
    let question: Vec<_> = format!(
        "{warning}\n\n{}\n\nOpen only if you trust this location.",
        path.display()
    )
    .encode_utf16()
    .chain([0])
    .collect();
    // SAFETY: `question` and `w!("Open link?")` are null-terminated UTF-16 strings
    // live for the synchronous `MessageBoxW` call.
    unsafe {
        MessageBoxW(
            handle as _,
            question.as_ptr(),
            windows_sys::core::w!("Open link?"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

pub(super) fn open(handle: isize, url: &Url) -> Result<(), String> {
    let path = decode(url).ok_or("Invalid absolute path.")?;
    // Even a metadata lookup can contact the remote host.
    if url.has_host() && !confirm(handle, &path, "Opening this link contacts a network share.") {
        return Ok(());
    }
    let kind = std::fs::metadata(&path).map_err(|_| "File or folder not found or unavailable.")?;
    if kind.is_file() {
        if !document(&path) && !confirm(handle, &path, "This file type may run a program.") {
            return Ok(());
        }
    } else if !kind.is_dir() {
        return Err("Choose a file or folder.".into());
    }
    super::shell_open(handle, path.to_str().ok_or("Invalid path.")?)
}

#[test]
fn absolute_only_and_round_trip() {
    for raw in [
        r"C:\notes\Bài 1 #2.txt",
        r"\\server\team\Report.zip",
        r"D:\A%20B.txt",
        r"C:\Users\Example\OneDrive\Desktop",
        r"C:\My Documents\",
        r"C:\",
        r"\\server\team\",
        r"\\server\team\Folder",
        "C:/work/notes.txt",
    ] {
        assert_eq!(
            decode(&parse(raw).unwrap()).as_deref(),
            Some(Path::new(raw))
        );
    }
    assert_eq!(
        decode(&parse("file:///C:/Work/one%20two.pdf").unwrap()).unwrap(),
        Path::new(r"C:\Work\one two.pdf")
    );
    for raw in [
        r"..\example.com",
        r".\a.txt",
        "note.txt",
        "C:report.zip",
        r"\rooted.txt",
        r"\\.\COM1",
        r"\\?\C:\a.txt",
        r"C:\a.txt:stream",
        "file:///C:/test%00.txt",
        "file:notes.txt",
        "file:///notes.txt",
    ] {
        assert!(parse(raw).is_none(), "{raw}");
    }
}
