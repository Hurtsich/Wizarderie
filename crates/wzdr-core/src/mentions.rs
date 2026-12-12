//! Who a comment names (plan §9). A pure function, applied by the store wherever a person or an agent
//! writes a comment.

/// The two names a mention knows, in the order `parse` gives them.
pub const NAMES: [&str; 2] = ["user", "lead"];

/// The names a comment mentions, each once, in the order of `NAMES`.
///
/// Lines of a fenced block (opened by three backticks or three tildes; an unclosed one runs to the
/// end), lines indented by four spaces or a tab, lines whose first character after spaces is `>`, and
/// what stands between two backticks are ignored. In what is left, `@name` counts when the `@` opens
/// the line or follows a character that is none of `A–Z a–z 0–9 _ . - @`, the name is exactly `user`
/// or `lead` in lower case, and what follows is the end or a character that is none of
/// `A–Z a–z 0–9 _ -`. The author is never named by their own comment: the caller removes them.
pub fn parse(body: &str) -> Vec<&'static str> {
    let mut found = [false; NAMES.len()];
    let mut fence: Option<char> = None;
    for line in body.lines() {
        let trimmed = line.trim_start_matches(' ');
        if let Some(mark) = fence {
            if trimmed.starts_with(&mark.to_string().repeat(3)) {
                fence = None;
            }
            continue;
        }
        if let Some(mark) =
            ['`', '~'].into_iter().find(|m| trimmed.starts_with(&m.to_string().repeat(3)))
        {
            fence = Some(mark);
            continue;
        }
        if line.starts_with("    ") || line.starts_with('\t') || trimmed.starts_with('>') {
            continue;
        }
        let text = without_code_spans(line);
        scan(&text, &mut found);
    }
    NAMES.iter().zip(found).filter_map(|(name, hit)| hit.then_some(*name)).collect()
}

/// The line with what stands between two backticks removed; an unpaired backtick is plain text.
fn without_code_spans(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        out.push_str(&rest[..open]);
        match rest[open + 1..].find('`') {
            Some(close) => {
                // A space keeps what surrounds a span apart: `a`@lead is a mention, `a`b@lead is not.
                out.push(' ');
                rest = &rest[open + 1 + close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn scan(text: &str, found: &mut [bool; NAMES.len()]) {
    let chars: Vec<char> = text.chars().collect();
    for (at, c) in chars.iter().enumerate() {
        if *c != '@' {
            continue;
        }
        let opens = at == 0
            || !matches!(chars[at - 1], 'A'..='Z' | 'a'..='z' | '0'..='9' | '_' | '.' | '-' | '@');
        if !opens {
            continue;
        }
        for (i, name) in NAMES.iter().enumerate() {
            let end = at + 1 + name.len();
            let spelled: String = chars.iter().skip(at + 1).take(name.len()).collect();
            let closes = chars
                .get(end)
                .is_none_or(|n| !matches!(n, 'A'..='Z' | 'a'..='z' | '0'..='9' | '_' | '-'));
            if spelled == *name && closes {
                found[i] = true;
            }
        }
    }
}
