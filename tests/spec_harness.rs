use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

const PHASE_FILES: [(u64, &str); 4] = [
    (1, "specs/phase-1-data.json"),
    (2, "specs/phase-2-scheduling.json"),
    (3, "specs/phase-3-timetable.json"),
    (4, "specs/phase-4-windows.json"),
];

const EXPECTED_IDS: [&str; 35] = [
    "DATA-01", "DATA-02", "DATA-03", "DATA-04", "DATA-05", "DATA-06", "DATA-07", "DATA-08",
    "SCHED-01", "SCHED-02", "SCHED-03", "SCHED-04", "SCHED-05", "SCHED-06", "SCHED-07", "SCHED-08",
    "UI-01", "UI-02", "UI-03", "UI-04", "UI-05", "UI-06", "UI-07", "UI-08", "UI-09", "WIN-01",
    "WIN-02", "WIN-03", "WIN-04", "WIN-05", "WIN-06", "WIN-07", "WIN-08", "WIN-09", "WIN-10",
];

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_utf8(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

fn load_phase_files(root: &Path) -> Vec<(u64, String, Value)> {
    PHASE_FILES
        .iter()
        .map(|&(expected_phase, rel)| {
            let path = root.join(rel);
            let raw = read_utf8(&path);
            let json: Value =
                serde_json::from_str(&raw).unwrap_or_else(|e| panic!("invalid JSON in {rel}: {e}"));
            (expected_phase, rel.to_owned(), json)
        })
        .collect()
}

fn require_non_empty_trimmed_str<'a>(val: &'a Value, ctx: &str) -> &'a str {
    let s = val
        .as_str()
        .unwrap_or_else(|| panic!("{ctx}: expected string, got {val}"));
    assert!(
        !s.trim().is_empty(),
        "{ctx}: expected non-empty trimmed string"
    );
    assert_eq!(
        s,
        s.trim(),
        "{ctx}: string must not have leading or trailing whitespace: {s:?}"
    );
    s
}

fn require_string_array<'a>(
    obj: &'a serde_json::Map<String, Value>,
    field: &str,
    non_empty_array: bool,
    ctx: &str,
) -> Vec<&'a str> {
    let val = obj
        .get(field)
        .unwrap_or_else(|| panic!("{ctx}: missing required field `{field}`"));
    let arr = val
        .as_array()
        .unwrap_or_else(|| panic!("{ctx}.{field}: expected JSON array"));
    if non_empty_array {
        assert!(!arr.is_empty(), "{ctx}.{field}: expected non-empty array");
    }
    arr.iter()
        .enumerate()
        .map(|(i, item)| require_non_empty_trimmed_str(item, &format!("{ctx}.{field}[{i}]")))
        .collect()
}

fn is_valid_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let year: u32 = match s[0..4].parse() {
        Ok(y) if s[0..4].bytes().all(|c| c.is_ascii_digit()) => y,
        _ => return false,
    };
    let month: u32 = match s[5..7].parse() {
        Ok(m) if s[5..7].bytes().all(|c| c.is_ascii_digit()) && (1..=12).contains(&m) => m,
        _ => return false,
    };
    let day: u32 = match s[8..10].parse() {
        Ok(d) if s[8..10].bytes().all(|c| c.is_ascii_digit()) && d >= 1 => d,
        _ => return false,
    };
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= max_day
}

#[test]
fn spec_files_conform_to_schema_and_gate_rules() {
    let root = workspace_root();

    for rel in [
        "specs/README.md",
        "specs/oracle-gaps.md",
        "specs/phase-1-data.json",
        "specs/phase-2-scheduling.json",
        "specs/phase-3-timetable.json",
        "specs/phase-4-windows.json",
    ] {
        let p = root.join(rel);
        assert!(p.is_file(), "required spec file missing: {rel}");
    }

    let mut seen_ids = BTreeSet::new();

    for (expected_phase, rel, doc) in load_phase_files(&root) {
        let top = doc
            .as_object()
            .unwrap_or_else(|| panic!("{rel}: top-level value must be an object"));
        let top_phase = top
            .get("phase")
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("{rel}: missing integer `phase`"));
        assert_eq!(
            top_phase, expected_phase,
            "{rel}: top-level `phase` mismatch"
        );

        let area = top
            .get("area")
            .unwrap_or_else(|| panic!("{rel}: missing `area`"));
        require_non_empty_trimmed_str(area, &format!("{rel}.area"));

        let specs = top
            .get("specs")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("{rel}: `specs` must be an array"));
        assert!(!specs.is_empty(), "{rel}: `specs` must not be empty");

        for (idx, entry) in specs.iter().enumerate() {
            let ctx = format!("{rel}.specs[{idx}]");
            let obj = entry
                .as_object()
                .unwrap_or_else(|| panic!("{ctx}: spec entry must be an object"));

            let id = require_non_empty_trimmed_str(
                obj.get("id")
                    .unwrap_or_else(|| panic!("{ctx}: missing `id`")),
                &format!("{ctx}.id"),
            );
            assert!(
                seen_ids.insert(id.to_owned()),
                "{ctx}: duplicate spec id `{id}`"
            );

            let spec_ctx = format!("{rel}:{id}");
            require_non_empty_trimmed_str(
                obj.get("name")
                    .unwrap_or_else(|| panic!("{spec_ctx}: missing `name`")),
                &format!("{spec_ctx}.name"),
            );
            require_non_empty_trimmed_str(
                obj.get("intent")
                    .unwrap_or_else(|| panic!("{spec_ctx}: missing `intent`")),
                &format!("{spec_ctx}.intent"),
            );

            let spec_phase = obj
                .get("phase")
                .and_then(Value::as_u64)
                .unwrap_or_else(|| panic!("{spec_ctx}: missing integer `phase`"));
            assert!(
                (1..=4).contains(&spec_phase) && spec_phase == top_phase,
                "{spec_ctx}: `phase` ({spec_phase}) must match top-level `phase` ({top_phase}) in 1..=4"
            );

            let status = require_non_empty_trimmed_str(
                obj.get("status")
                    .unwrap_or_else(|| panic!("{spec_ctx}: missing `status`")),
                &format!("{spec_ctx}.status"),
            );
            let approved_by = obj
                .get("approved_by")
                .unwrap_or_else(|| panic!("{spec_ctx}: missing `approved_by`"));
            let date = obj
                .get("date")
                .unwrap_or_else(|| panic!("{spec_ctx}: missing `date`"));

            match status {
                "draft" | "unspec'd" => {
                    assert!(
                        approved_by.is_null(),
                        "{spec_ctx}: status `{status}` requires `approved_by: null`"
                    );
                    assert!(
                        date.is_null(),
                        "{spec_ctx}: status `{status}` requires `date: null`"
                    );
                }
                "approved" | "cut" | "deferred" => {
                    require_non_empty_trimmed_str(approved_by, &format!("{spec_ctx}.approved_by"));
                    let date_str = require_non_empty_trimmed_str(date, &format!("{spec_ctx}.date"));
                    assert!(
                        is_valid_iso_date(date_str),
                        "{spec_ctx}: invalid `date` `{date_str}` (expected YYYY-MM-DD)"
                    );
                }
                other => panic!("{spec_ctx}: invalid status `{other}`"),
            }

            require_string_array(obj, "invariants", true, &spec_ctx);
            require_string_array(obj, "non_goals", true, &spec_ctx);
            require_string_array(obj, "code_owners", true, &spec_ctx);
            require_string_array(obj, "existing_tests", false, &spec_ctx);
            require_string_array(obj, "oracle_gaps", false, &spec_ctx);
            require_string_array(obj, "decision_ids", false, &spec_ctx);

            let oracle = obj
                .get("oracle")
                .and_then(Value::as_object)
                .unwrap_or_else(|| panic!("{spec_ctx}: `oracle` must be an object"));
            let auto =
                require_string_array(oracle, "automated", false, &format!("{spec_ctx}.oracle"));
            let manual = require_string_array(
                oracle,
                "windows_manual",
                false,
                &format!("{spec_ctx}.oracle"),
            );
            assert!(
                !auto.is_empty() || !manual.is_empty(),
                "{spec_ctx}.oracle: expected at least one entry in `automated` or `windows_manual`"
            );
        }
    }

    let expected: BTreeSet<String> = EXPECTED_IDS.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        seen_ids, expected,
        "spec IDs across phase files do not match expected 35 IDs"
    );
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Pound,
    Bang,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Semi,
    ColonColon,
    Dot,
    Ident(String),
    Other,
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn try_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    if bytes.get(i) == Some(&b'b') || bytes.get(i) == Some(&b'c') {
        i += 1;
    }
    if bytes.get(i) != Some(&b'r') {
        return None;
    }
    i += 1;
    let mut hashes = 0usize;
    while bytes.get(i) == Some(&b'#') {
        hashes += 1;
        i += 1;
    }
    if bytes.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(i + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(i + 1 + hashes);
            }
        }
        i += 1;
    }
    Some(bytes.len())
}

fn skip_quoted_string(bytes: &[u8], quote_pos: usize) -> usize {
    let mut i = quote_pos + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i = (i + 2).min(bytes.len()),
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

fn try_char_literal(src: &str, quote_pos: usize) -> Option<usize> {
    let rest = &src[quote_pos + 1..];
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    if first == '\\' {
        let (esc_idx, esc_ch) = chars.next()?;
        let bytes = src.as_bytes();
        let mut i = quote_pos + 1 + esc_idx + esc_ch.len_utf8();
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                return Some(i + 1);
            }
            if bytes[i] == b'\n' || bytes[i] == b'\r' {
                return None;
            }
            i += 1;
        }
        None
    } else if first != '\'' && first != '\n' && first != '\r' {
        let (next_idx, second) = chars.next()?;
        if second == '\'' {
            Some(quote_pos + 1 + next_idx + 1)
        } else {
            None
        }
    } else {
        None
    }
}

fn lex_rust_tokens(src: &str) -> Vec<Tok> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if let Some(end) = try_raw_string(bytes, i) {
            tokens.push(Tok::Other);
            i = end;
            continue;
        }
        if (b == b'b' || b == b'c') && bytes.get(i + 1) == Some(&b'"') {
            tokens.push(Tok::Other);
            i = skip_quoted_string(bytes, i + 1);
            continue;
        }
        if b == b'"' {
            tokens.push(Tok::Other);
            i = skip_quoted_string(bytes, i);
            continue;
        }
        if b == b'b' && bytes.get(i + 1) == Some(&b'\'') {
            if let Some(end) = try_char_literal(src, i + 1) {
                tokens.push(Tok::Other);
                i = end;
                continue;
            }
        }
        if b == b'\'' {
            if let Some(end) = try_char_literal(src, i) {
                tokens.push(Tok::Other);
                i = end;
                continue;
            }
            // Lifetime like `'a` or `'de`: skip `'` and ident together as Other.
            if bytes.get(i + 1).is_some_and(|c| is_ident_start(*c)) {
                i += 2;
                while i < bytes.len() && is_ident_continue(bytes[i]) {
                    i += 1;
                }
                tokens.push(Tok::Other);
                continue;
            }
            tokens.push(Tok::Other);
            i += 1;
            continue;
        }
        if b == b'r'
            && bytes.get(i + 1) == Some(&b'#')
            && bytes.get(i + 2).is_some_and(|c| is_ident_start(*c))
        {
            let start = i + 2;
            let mut end = start + 1;
            while end < bytes.len() && is_ident_continue(bytes[end]) {
                end += 1;
            }
            tokens.push(Tok::Ident(src[start..end].to_owned()));
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_ident_continue(bytes[i]) {
                i += 1;
            }
            tokens.push(Tok::Ident(src[start..i].to_owned()));
            continue;
        }
        match b {
            b'#' => {
                tokens.push(Tok::Pound);
                i += 1;
            }
            b'!' => {
                tokens.push(Tok::Bang);
                i += 1;
            }
            b'[' => {
                tokens.push(Tok::LBracket);
                i += 1;
            }
            b']' => {
                tokens.push(Tok::RBracket);
                i += 1;
            }
            b'{' => {
                tokens.push(Tok::LBrace);
                i += 1;
            }
            b'}' => {
                tokens.push(Tok::RBrace);
                i += 1;
            }
            b'(' => {
                tokens.push(Tok::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Tok::RParen);
                i += 1;
            }
            b';' => {
                tokens.push(Tok::Semi);
                i += 1;
            }
            b':' if bytes.get(i + 1) == Some(&b':') => {
                tokens.push(Tok::ColonColon);
                i += 2;
            }
            b'.' => {
                tokens.push(Tok::Dot);
                i += 1;
            }
            _ => {
                tokens.push(Tok::Other);
                i += 1;
            }
        }
    }

    tokens
}

fn is_test_attr(inner: &[Tok]) -> bool {
    matches!(inner, [Tok::Ident(id)] if id == "test")
        || matches!(
            inner,
            [
                Tok::Ident(a),
                Tok::ColonColon,
                Tok::Ident(b),
                Tok::ColonColon,
                Tok::Ident(c),
                Tok::ColonColon,
                Tok::Ident(d),
            ] if a == "core" && b == "prelude" && c == "v1" && d == "test"
        )
}

fn collect_test_symbols_from_file(
    crate_name: &str,
    base_mod: &[String],
    src: &str,
    out: &mut BTreeSet<String>,
) {
    let tokens = lex_rust_tokens(src);
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut mod_stack: Vec<(usize, String)> = Vec::new();
    let mut pending_test_at_depth: Option<usize> = None;

    while i < tokens.len() {
        match &tokens[i] {
            Tok::Pound if tokens.get(i + 1) == Some(&Tok::LBracket) => {
                let mut j = i + 2;
                let mut bracket_depth = 1usize;
                while j < tokens.len() && bracket_depth > 0 {
                    match tokens[j] {
                        Tok::LBracket => bracket_depth += 1,
                        Tok::RBracket => bracket_depth -= 1,
                        _ => {}
                    }
                    j += 1;
                }
                let inner_end = if bracket_depth == 0 { j - 1 } else { j };
                if is_test_attr(&tokens[i + 2..inner_end]) {
                    pending_test_at_depth = Some(brace_depth);
                }
                i = j;
                continue;
            }
            Tok::Pound if tokens.get(i + 1) == Some(&Tok::Bang) => {
                i += 2;
                continue;
            }
            Tok::LBrace => {
                brace_depth += 1;
                pending_test_at_depth = None;
                i += 1;
            }
            Tok::RBrace => {
                brace_depth = brace_depth.saturating_sub(1);
                while mod_stack.last().is_some_and(|(d, _)| *d > brace_depth) {
                    mod_stack.pop();
                }
                pending_test_at_depth = None;
                i += 1;
            }
            Tok::Ident(kw) if kw == "mod" => {
                pending_test_at_depth = None;
                if let Some(Tok::Ident(mod_name)) = tokens.get(i + 1) {
                    if tokens.get(i + 2) == Some(&Tok::LBrace) {
                        brace_depth += 1;
                        mod_stack.push((brace_depth, mod_name.clone()));
                        i += 3;
                        continue;
                    }
                }
                i += 1;
            }
            Tok::Ident(kw) if kw == "fn" => {
                if let Some(Tok::Ident(fn_name)) = tokens.get(i + 1) {
                    if pending_test_at_depth == Some(brace_depth) {
                        let mut parts = Vec::with_capacity(2 + base_mod.len() + mod_stack.len());
                        parts.push(crate_name.to_owned());
                        parts.extend(base_mod.iter().cloned());
                        for (_, m) in &mod_stack {
                            parts.push(m.clone());
                        }
                        parts.push(fn_name.clone());
                        out.insert(parts.join("::"));
                    }
                }
                pending_test_at_depth = None;
                i += 1;
            }
            Tok::Ident(kw)
                if matches!(kw.as_str(), "pub" | "async" | "unsafe" | "const" | "extern") =>
            {
                if kw == "pub" && tokens.get(i + 1) == Some(&Tok::LParen) {
                    let mut j = i + 2;
                    let mut paren_depth = 1usize;
                    while j < tokens.len() && paren_depth > 0 {
                        match tokens[j] {
                            Tok::LParen => paren_depth += 1,
                            Tok::RParen => paren_depth -= 1,
                            _ => {}
                        }
                        j += 1;
                    }
                    i = j;
                } else {
                    i += 1;
                }
            }
            Tok::Other if pending_test_at_depth.is_some() => {
                // Allow string ABI in `extern "C" fn ...`.
                i += 1;
            }
            _ => {
                pending_test_at_depth = None;
                i += 1;
            }
        }
    }
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.is_dir() {
        return;
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .map(|res| {
            res.unwrap_or_else(|e| panic!("dir entry error in {}: {e}", dir.display()))
                .path()
        })
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn module_segments_from_rel(rel_under_src: &Path, is_integration: bool) -> Vec<String> {
    let norm = rel_under_src.to_string_lossy().replace('\\', "/");
    let trimmed = norm.strip_suffix(".rs").unwrap_or(&norm);
    let mut segs: Vec<String> = trimmed
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if !is_integration {
        if segs.as_slice() == ["main"] || segs.as_slice() == ["lib"] {
            segs.clear();
        } else if segs.last().map(String::as_str) == Some("mod") {
            segs.pop();
        }
    }
    segs
}

fn collect_workspace_test_symbols(root: &Path) -> BTreeSet<String> {
    let mut symbols = BTreeSet::new();

    let mut scan_root = |crate_name: &str, dir: &Path, is_integration: bool| {
        let mut files = Vec::new();
        collect_rs_files(dir, &mut files);
        for file in files {
            if is_integration
                && file.file_name().and_then(|n| n.to_str()) == Some("spec_harness.rs")
                && file.parent() == Some(&root.join("tests"))
            {
                continue;
            }
            let rel = file.strip_prefix(dir).expect("prefix strip");
            let base_mod = module_segments_from_rel(rel, is_integration);
            let src = read_utf8(&file);
            collect_test_symbols_from_file(crate_name, &base_mod, &src, &mut symbols);
        }
    };

    scan_root("dawkly", &root.join("src"), false);
    scan_root("dawkly", &root.join("tests"), true);

    let crates_dir = root.join("crates");
    if crates_dir.is_dir() {
        let mut crate_dirs: Vec<PathBuf> = fs::read_dir(&crates_dir)
            .expect("read crates/")
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .filter(|p| p.is_dir())
            .collect();
        crate_dirs.sort();
        for crate_dir in crate_dirs {
            let crate_name = crate_dir
                .file_name()
                .and_then(|n| n.to_str())
                .expect("crate dir name");
            scan_root(crate_name, &crate_dir.join("src"), false);
            scan_root(crate_name, &crate_dir.join("tests"), true);
        }
    }

    symbols
}

fn is_repo_path_token(token: &str) -> bool {
    token == "build.rs"
        || token.starts_with("tests/")
        || token.starts_with("packaging/")
        || token.starts_with("assets/")
        || token.starts_with("src/")
        || token.starts_with("crates/")
}

fn clean_oracle_token(raw: &str) -> &str {
    let s = raw.trim_matches(['`', '"', '\'', '(', ')', '[', ']']);
    s.trim_end_matches([',', '.', ';', ':'])
}

fn validate_repo_path_token(root: &Path, token: &str, ctx: &str) {
    assert!(
        !token.contains('{') && !token.contains('}'),
        "{ctx}: repo path token `{token}` must not use brace globs"
    );
    assert!(
        !token.contains(':'),
        "{ctx}: repo path token `{token}` must not include a `:line` suffix"
    );
    assert!(
        !token.contains(".."),
        "{ctx}: repo path token `{token}` must not contain `..`"
    );
    assert!(
        root.join(token).exists(),
        "{ctx}: referenced repo path `{token}` does not exist on disk"
    );
}

#[test]
fn spec_references_and_test_symbols_exist() {
    let root = workspace_root();
    let test_symbols = collect_workspace_test_symbols(&root);
    assert!(
        !test_symbols.is_empty(),
        "lexical Rust scanner found zero #[test] symbols in workspace"
    );

    for (_, rel, doc) in load_phase_files(&root) {
        let specs = doc["specs"].as_array().expect("specs array");
        for entry in specs {
            let obj = entry.as_object().expect("spec object");
            let id = obj["id"].as_str().expect("id");
            let ctx = format!("{rel}:{id}");

            for owner in obj["code_owners"].as_array().expect("code_owners") {
                let path_str = owner.as_str().expect("code_owner string");
                assert!(
                    !path_str.starts_with('/')
                        && !path_str.contains('\\')
                        && !path_str.contains(".."),
                    "{ctx}.code_owners: `{path_str}` must be a clean repo-relative `/` path"
                );
                assert!(
                    !path_str.contains(':') && !path_str.contains('{') && !path_str.contains('}'),
                    "{ctx}.code_owners: `{path_str}` must not contain line numbers or globs"
                );
                assert!(
                    root.join(path_str).exists(),
                    "{ctx}.code_owners: `{path_str}` does not exist on disk"
                );
            }

            for bucket in ["automated", "windows_manual"] {
                for line in obj["oracle"][bucket].as_array().expect("oracle array") {
                    let text = line.as_str().expect("oracle string");
                    for raw_tok in text.split_whitespace() {
                        let tok = clean_oracle_token(raw_tok);
                        if is_repo_path_token(tok) {
                            validate_repo_path_token(&root, tok, &format!("{ctx}.oracle.{bucket}"));
                        }
                    }
                }
            }

            for item in obj["existing_tests"].as_array().expect("existing_tests") {
                let entry_str = item.as_str().expect("existing_test string");
                for raw_tok in entry_str.split_whitespace() {
                    let tok = clean_oracle_token(raw_tok);
                    if is_repo_path_token(tok) {
                        validate_repo_path_token(&root, tok, &format!("{ctx}.existing_tests"));
                    }
                }
                if is_repo_path_token(entry_str) || entry_str.contains('/') {
                    validate_repo_path_token(&root, entry_str, &format!("{ctx}.existing_tests"));
                    assert!(
                        root.join(entry_str).is_file(),
                        "{ctx}.existing_tests: `{entry_str}` must be an existing file"
                    );
                } else {
                    assert!(
                        test_symbols.contains(entry_str),
                        "{ctx}.existing_tests: Rust test symbol `{entry_str}` not found in workspace"
                    );
                }
            }
        }
    }
}

fn has_column_zero_spec_entry(content: &str, id: &str) -> bool {
    let table_prefix = format!("| `{id}` |");
    let heading_exact = format!("### `{id}`");
    let heading_prefix = format!("### `{id}` ");
    content.lines().any(|raw| {
        let line = raw.trim_end_matches('\r');
        line.starts_with(&table_prefix)
            || line == heading_exact
            || line.starts_with(&heading_prefix)
    })
}

#[test]
fn oracle_gaps_are_complete() {
    let root = workspace_root();
    let oracle_gaps_md = read_utf8(&root.join("specs/oracle-gaps.md"));
    for spec_id in EXPECTED_IDS {
        assert!(
            has_column_zero_spec_entry(&oracle_gaps_md, spec_id),
            "specs/oracle-gaps.md missing column-0 entry (`| `{spec_id}` |` or `### `{spec_id}``)"
        );
    }
}

fn github_slug(heading: &str) -> String {
    let mut slug = String::new();
    for ch in heading.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '-' || ch == '_' {
            slug.push(if ch == ' ' { '-' } else { ch });
        }
    }
    slug
}

fn markdown_heading_slugs(md_text: &str) -> BTreeSet<String> {
    let mut slugs = BTreeSet::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut in_fence = false;
    for raw in md_text.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let hashes = line.bytes().take_while(|&b| b == b'#').count();
        if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
            let title = line[hashes + 1..].trim().trim_end_matches('#').trim();
            let base = github_slug(title);
            if !base.is_empty() {
                let count = counts.entry(base.clone()).or_insert(0);
                let final_slug = if *count == 0 {
                    base
                } else {
                    format!("{base}-{count}")
                };
                *count += 1;
                slugs.insert(final_slug);
            }
        }
    }
    slugs
}

fn extract_markdown_links(md_text: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let bytes = md_text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let mut ticks = 0usize;
            while bytes.get(i + ticks) == Some(&b'`') {
                ticks += 1;
            }
            i += ticks;
            while i < bytes.len() {
                if bytes[i] == b'`' {
                    let mut close = 0usize;
                    while bytes.get(i + close) == Some(&b'`') {
                        close += 1;
                    }
                    i += close;
                    if close == ticks {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if bytes[i] == b'[' {
            if let Some(close_bracket) = md_text[i + 1..].find(']') {
                let after_bracket = i + 1 + close_bracket + 1;
                if bytes.get(after_bracket) == Some(&b'(') {
                    if let Some(close_paren) = md_text[after_bracket + 1..].find(')') {
                        let raw_target =
                            md_text[after_bracket + 1..after_bracket + 1 + close_paren].trim();
                        let target = raw_target
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .trim_matches('<')
                            .trim_matches('>');
                        if !target.is_empty() {
                            targets.push(target.to_owned());
                        }
                        i = after_bracket + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    targets
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DepKind {
    Normal,
    Dev,
    Build,
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_double {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else {
            match b {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'#' => return &line[..i],
                _ => {}
            }
        }
        i += 1;
    }
    line
}

fn update_toml_nesting(s: &str, depth: &mut usize) {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut in_double = false;
    let mut in_single = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_double {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else {
            match b {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'{' | b'[' => *depth += 1,
                b'}' | b']' => *depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        i += 1;
    }
}

fn parse_cargo_deps(toml: &str) -> (BTreeMap<DepKind, BTreeSet<String>>, Vec<String>) {
    let mut deps: BTreeMap<DepKind, BTreeSet<String>> = BTreeMap::new();
    let mut target_sections = Vec::new();
    let mut current: Option<DepKind> = None;
    let mut nesting = 0usize;

    for raw in toml.lines() {
        let clean = strip_toml_comment(raw.trim_end_matches('\r')).trim();
        if clean.is_empty() {
            continue;
        }
        if nesting == 0 && clean.starts_with('[') && clean.ends_with(']') {
            let header = clean[1..clean.len() - 1].trim();
            if header.starts_with("target.") {
                if header.ends_with(".dependencies") {
                    current = Some(DepKind::Normal);
                    target_sections.push(header.to_owned());
                } else if header.ends_with(".dev-dependencies") {
                    current = Some(DepKind::Dev);
                    target_sections.push(header.to_owned());
                } else if header.ends_with(".build-dependencies") {
                    current = Some(DepKind::Build);
                    target_sections.push(header.to_owned());
                } else if let Some((_, rest)) = header.split_once(".dependencies.") {
                    let name = rest
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"');
                    if !name.is_empty() {
                        deps.entry(DepKind::Normal)
                            .or_default()
                            .insert(name.to_owned());
                    }
                    target_sections.push(header.to_owned());
                    current = None;
                } else if let Some((_, rest)) = header.split_once(".dev-dependencies.") {
                    let name = rest
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"');
                    if !name.is_empty() {
                        deps.entry(DepKind::Dev)
                            .or_default()
                            .insert(name.to_owned());
                    }
                    target_sections.push(header.to_owned());
                    current = None;
                } else if let Some((_, rest)) = header.split_once(".build-dependencies.") {
                    let name = rest
                        .split('.')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"');
                    if !name.is_empty() {
                        deps.entry(DepKind::Build)
                            .or_default()
                            .insert(name.to_owned());
                    }
                    target_sections.push(header.to_owned());
                    current = None;
                } else {
                    current = None;
                }
            } else if header == "dependencies" {
                current = Some(DepKind::Normal);
            } else if header == "dev-dependencies" {
                current = Some(DepKind::Dev);
            } else if header == "build-dependencies" {
                current = Some(DepKind::Build);
            } else if let Some(sub) = header.strip_prefix("dependencies.") {
                let name = sub.split('.').next().unwrap_or("").trim().trim_matches('"');
                if !name.is_empty() {
                    deps.entry(DepKind::Normal)
                        .or_default()
                        .insert(name.to_owned());
                }
                current = None;
            } else if let Some(sub) = header.strip_prefix("dev-dependencies.") {
                let name = sub.split('.').next().unwrap_or("").trim().trim_matches('"');
                if !name.is_empty() {
                    deps.entry(DepKind::Dev)
                        .or_default()
                        .insert(name.to_owned());
                }
                current = None;
            } else if let Some(sub) = header.strip_prefix("build-dependencies.") {
                let name = sub.split('.').next().unwrap_or("").trim().trim_matches('"');
                if !name.is_empty() {
                    deps.entry(DepKind::Build)
                        .or_default()
                        .insert(name.to_owned());
                }
                current = None;
            } else {
                current = None;
            }
            continue;
        }

        if nesting == 0 {
            if let Some(kind) = current {
                if let Some((lhs, _)) = clean.split_once('=') {
                    let name = lhs.trim().trim_matches('"').trim_matches('\'');
                    if !name.is_empty() {
                        deps.entry(kind).or_default().insert(name.to_owned());
                    }
                }
            }
        }
        update_toml_nesting(clean, &mut nesting);
    }

    (deps, target_sections)
}

fn check_rust_imports_for_disallowed(crate_dir: &Path, disallowed_rs: &[&str]) {
    let mut files = Vec::new();
    collect_rs_files(&crate_dir.join("src"), &mut files);
    collect_rs_files(&crate_dir.join("tests"), &mut files);

    for file in files {
        let src = read_utf8(&file);
        let tokens = lex_rust_tokens(&src);
        for (i, tok) in tokens.iter().enumerate() {
            let Tok::Ident(id) = tok else {
                continue;
            };
            if !disallowed_rs.contains(&id.as_str()) {
                continue;
            }
            let prev = i.checked_sub(1).and_then(|k| tokens.get(k));
            let prev2 = i.checked_sub(2).and_then(|k| tokens.get(k));
            let next = tokens.get(i + 1);

            let is_extern_crate = matches!(
                (prev2, prev),
                (Some(Tok::Ident(e)), Some(Tok::Ident(c))) if e == "extern" && c == "crate"
            );
            let is_use_root = matches!(prev, Some(Tok::Ident(u)) if u == "use")
                || matches!((prev2, prev), (Some(Tok::Ident(u)), Some(Tok::ColonColon)) if u == "use");
            let is_root_path = matches!(next, Some(Tok::ColonColon))
                && !matches!(prev, Some(Tok::ColonColon) | Some(Tok::Dot));

            assert!(
                !(is_extern_crate || is_use_root || is_root_path),
                "{}: disallowed crate import/reference `{id}`",
                file.display()
            );
        }
    }
}

#[test]
fn architecture_links_and_crate_boundaries_hold() {
    let root = workspace_root();

    // 1. Markdown link & heading fragment integrity in ARCHITECTURE.md and DESIGN.md
    for doc_rel in ["ARCHITECTURE.md", "DESIGN.md"] {
        let doc_path = root.join(doc_rel);
        let doc_dir = doc_path.parent().expect("doc parent");
        let content = read_utf8(&doc_path);
        for target in extract_markdown_links(&content) {
            if target.starts_with("http://") || target.starts_with("https://") {
                continue;
            }
            let (path_part, fragment_opt) = match target.split_once('#') {
                Some((p, f)) => (p, Some(f)),
                None => (target.as_str(), None),
            };
            let resolved = if path_part.is_empty() {
                doc_path.clone()
            } else {
                doc_dir.join(path_part)
            };
            assert!(
                resolved.exists(),
                "{doc_rel}: broken relative markdown link `{target}` (resolved to {})",
                resolved.display()
            );
            if let Some(frag) = fragment_opt {
                if resolved.extension().and_then(|e| e.to_str()) == Some("md") {
                    let target_md = read_utf8(&resolved);
                    let slugs = markdown_heading_slugs(&target_md);
                    assert!(
                        slugs.contains(frag),
                        "{doc_rel}: markdown link `{target}` points to missing heading fragment `#{frag}` in {}",
                        resolved.display()
                    );
                }
            }
        }
    }

    // 2. Crate dependency & Rust import boundaries
    let boundaries: [(&str, &[&str], &[&str]); 3] = [
        (
            "crates/dawkly-core",
            &[
                "iced",
                "iced_core",
                "iced-core",
                "iced_graphics",
                "iced-graphics",
                "iced_runtime",
                "iced-runtime",
                "iced_tiny_skia",
                "iced-tiny-skia",
                "tray-icon",
                "tray_icon",
                "dawkly-frame",
                "dawkly_frame",
                "dawkly-audio",
                "dawkly_audio",
                "windows",
                "windows-sys",
                "windows_sys",
                "windows-core",
                "windows_core",
                "windows-registry",
                "windows_registry",
            ],
            &[
                "iced",
                "iced_core",
                "iced_graphics",
                "iced_runtime",
                "iced_tiny_skia",
                "tray_icon",
                "dawkly_frame",
                "dawkly_audio",
                "windows",
                "windows_sys",
                "windows_core",
                "windows_registry",
            ],
        ),
        (
            "crates/dawkly-audio",
            &[
                "iced",
                "iced_core",
                "iced-core",
                "iced_graphics",
                "iced-graphics",
                "iced_runtime",
                "iced-runtime",
                "rusqlite",
                "dawkly-core",
                "dawkly_core",
                "dawkly-frame",
                "dawkly_frame",
            ],
            &[
                "iced",
                "iced_core",
                "iced_graphics",
                "iced_runtime",
                "rusqlite",
                "dawkly_core",
                "dawkly_frame",
            ],
        ),
        (
            "crates/dawkly-frame",
            &[
                "iced",
                "iced_core",
                "iced-core",
                "iced_graphics",
                "iced-graphics",
                "iced_runtime",
                "iced-runtime",
                "rusqlite",
                "dawkly-core",
                "dawkly_core",
                "dawkly-audio",
                "dawkly_audio",
            ],
            &[
                "iced",
                "iced_core",
                "iced_graphics",
                "iced_runtime",
                "rusqlite",
                "dawkly_core",
                "dawkly_audio",
            ],
        ),
    ];

    for (crate_rel, disallowed_toml, disallowed_rs) in boundaries {
        let crate_dir = root.join(crate_rel);
        let cargo_toml = read_utf8(&crate_dir.join("Cargo.toml"));
        let (deps, _) = parse_cargo_deps(&cargo_toml);
        for (kind, names) in &deps {
            for bad in disallowed_toml {
                assert!(
                    !names.contains(*bad),
                    "{crate_rel}/Cargo.toml ({kind:?}): disallowed dependency `{bad}`"
                );
            }
        }
        check_rust_imports_for_disallowed(&crate_dir, disallowed_rs);
    }

    // 3. Root Cargo.toml dependency allowlist
    let root_toml = read_utf8(&root.join("Cargo.toml"));
    let (root_deps, root_targets) = parse_cargo_deps(&root_toml);
    assert!(
        root_targets.is_empty(),
        "root Cargo.toml must not declare unexpected target dependency sections: {root_targets:?}"
    );

    let allowed_normal: BTreeSet<&str> = [
        "dawkly-frame",
        "dawkly-core",
        "iced",
        "image",
        "iced_core",
        "iced_graphics",
        "chrono",
        "tray-icon",
        "url",
        "dawkly-audio",
        "serde_json",
        "unicode-segmentation",
        "unicode-normalization",
        "windows",
        "tokio",
        "windows-registry",
        "windows-sys",
    ]
    .into_iter()
    .collect();
    let allowed_build: BTreeSet<&str> = ["embed-resource"].into_iter().collect();
    let allowed_dev: BTreeSet<&str> = ["serde_json", "iced_runtime", "iced_tiny_skia", "tiny-skia"]
        .into_iter()
        .collect();

    for (kind, allowed) in [
        (DepKind::Normal, allowed_normal),
        (DepKind::Build, allowed_build),
        (DepKind::Dev, allowed_dev),
    ] {
        let empty = BTreeSet::new();
        let actual = root_deps.get(&kind).unwrap_or(&empty);
        let extra: Vec<&str> = actual
            .iter()
            .map(String::as_str)
            .filter(|name| !allowed.contains(name))
            .collect();
        assert!(
            extra.is_empty(),
            "root Cargo.toml ({kind:?}) contains unapproved dependencies outside baseline allowlist: {extra:?}"
        );
    }
}
