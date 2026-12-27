// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Build-time syntax highlighting for documentation code blocks.
//!
//! The docs site is static, so highlighting is emitted as escaped HTML spans
//! during Markdown rendering. Unknown languages fall back to plain escaped
//! text. Supported languages match the code fences used by the documentation:
//! shell, PowerShell, TOML, and JSON.

use alloc::string::String;
use alloc::vec::Vec;

use crate::docsgen::escape_html;

const SHELL_KEYWORDS: [&str; 25] = [
    "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "case", "esac", "while",
    "until", "function", "export", "local", "readonly", "return", "exit", "set", "unset", "source",
    "trap", "shift", "time",
];

const SHELL_COMMAND_PREFIXES: [&str; 11] = [
    "if", "then", "else", "elif", "while", "until", "for", "do", "sudo", "command", "env",
];

const POWERSHELL_KEYWORDS: [&str; 21] = [
    "if", "else", "elseif", "foreach", "for", "while", "do", "until", "switch", "function",
    "param", "return", "throw", "try", "catch", "finally", "begin", "process", "end", "filter",
    "in",
];

const POWERSHELL_COMMAND_PREFIXES: [&str; 10] = [
    "if", "else", "elseif", "foreach", "for", "while", "do", "until", "try", "switch",
];

/// Highlights one fenced code block, returning HTML with escaped token spans.
#[allow(
    clippy::redundant_pub_crate,
    reason = "highlight helper stays crate-internal to docsgen"
)]
pub(crate) fn highlight_code(language: &str, code: &str) -> String {
    let normalized = language.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "sh" | "bash" | "shell" | "zsh" => highlight_shell(code, false),
        "powershell" | "ps1" | "pwsh" => highlight_shell(code, true),
        "toml" => highlight_toml(code),
        "json" => highlight_json(code),
        _ => escape_html(code),
    }
}

fn push_token(out: &mut String, class: &str, text: &str) {
    if text.is_empty() {
        return;
    }
    out.push_str("<span class=\"tok-");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape_html(text));
    out.push_str("</span>");
}

fn push_plain(out: &mut String, text: &str) {
    out.push_str(&escape_html(text));
}

fn push_escaped_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        other => out.push(other),
    }
}

fn char_string(ch: char) -> String {
    let mut text = String::new();
    text.push(ch);
    text
}

fn previous_char(chars: &[char], index: usize) -> Option<char> {
    index
        .checked_sub(1)
        .and_then(|previous| chars.get(previous).copied())
}

fn scan_quoted(chars: &[char], start: usize, quote: char, escapes: bool) -> (String, usize) {
    let mut token = String::new();
    token.push(quote);
    let mut index = start.saturating_add(1);
    while let Some(&ch) = chars.get(index) {
        token.push(ch);
        index = index.saturating_add(1);
        if escapes && ch == '\\' {
            if let Some(&escaped) = chars.get(index) {
                token.push(escaped);
                index = index.saturating_add(1);
            }
            continue;
        }
        if ch == quote {
            break;
        }
    }
    (token, index)
}

fn highlight_shell(code: &str, powershell: bool) -> String {
    let lines: Vec<&str> = code.split('\n').collect();
    let mut out = String::new();
    let mut heredoc: Option<String> = None;
    for (index, line) in lines.iter().enumerate() {
        if let Some(delimiter) = heredoc.as_deref() {
            push_token(&mut out, "string", line);
            if line.trim() == delimiter {
                heredoc = None;
            }
        } else {
            highlight_shell_line(line, powershell, &mut out);
            if !powershell {
                heredoc = detect_heredoc(line);
            }
        }
        if index.saturating_add(1) < lines.len() {
            out.push('\n');
        }
    }
    out
}

fn detect_heredoc(line: &str) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0_usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut word_start = true;
    while let Some(&ch) = chars.get(index) {
        if in_single {
            if ch == '\'' {
                in_single = false;
            }
            index = index.saturating_add(1);
            continue;
        }
        if in_double {
            if ch == '"' && previous_char(&chars, index) != Some('\\') {
                in_double = false;
            }
            index = index.saturating_add(1);
            continue;
        }
        if ch == '\'' {
            in_single = true;
            word_start = false;
            index = index.saturating_add(1);
            continue;
        }
        if ch == '"' {
            in_double = true;
            word_start = false;
            index = index.saturating_add(1);
            continue;
        }
        if ch == '#' && word_start {
            return None;
        }
        if ch == '<'
            && chars.get(index.saturating_add(1)) == Some(&'<')
            && chars.get(index.saturating_add(2)) != Some(&'<')
        {
            let mut cursor = index.saturating_add(2);
            if chars.get(cursor) == Some(&'-') {
                cursor = cursor.saturating_add(1);
            }
            while let Some(&space) = chars.get(cursor) {
                if space.is_whitespace() {
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            let mut delimiter = String::new();
            if let Some(&quote) = chars.get(cursor) {
                if matches!(quote, '\'' | '"' | '\\') {
                    cursor = cursor.saturating_add(1);
                    while let Some(&part) = chars.get(cursor) {
                        if quote != '\\' && part == quote {
                            break;
                        }
                        if quote == '\\' && part.is_whitespace() {
                            break;
                        }
                        delimiter.push(part);
                        cursor = cursor.saturating_add(1);
                    }
                } else {
                    while let Some(&part) = chars.get(cursor) {
                        if part.is_whitespace() || matches!(part, '|' | '&' | ';' | '<' | '>' | ')')
                        {
                            break;
                        }
                        delimiter.push(part);
                        cursor = cursor.saturating_add(1);
                    }
                }
            }
            if !delimiter.is_empty() {
                return Some(delimiter);
            }
        }
        word_start = ch.is_whitespace() || matches!(ch, ';' | '|' | '&' | '(');
        index = index.saturating_add(1);
    }
    None
}

fn highlight_shell_line(line: &str, powershell: bool, out: &mut String) {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0_usize;
    let mut at_command_start = true;
    while let Some(&ch) = chars.get(index) {
        if ch.is_whitespace() {
            out.push(ch);
            index = index.saturating_add(1);
            continue;
        }
        if ch == '#' {
            let at_word_start = index == 0
                || previous_char(&chars, index).is_some_and(|previous| {
                    previous.is_whitespace() || matches!(previous, ';' | '|' | '&' | '(')
                });
            if at_word_start {
                let comment: String = chars
                    .get(index..)
                    .map_or_else(String::new, |tail| tail.iter().collect());
                push_token(out, "comment", &comment);
                return;
            }
        }
        if matches!(ch, '\'' | '"' | '`') {
            let escapes = ch != '\'';
            let (token, next) = scan_quoted(&chars, index, ch, escapes);
            push_token(out, "string", &token);
            index = next;
            at_command_start = false;
            continue;
        }
        if ch == '$' {
            if chars.get(index.saturating_add(1)) == Some(&'(') {
                push_token(out, "operator", "$");
                index = index.saturating_add(1);
                at_command_start = true;
                continue;
            }
            let mut token = String::new();
            token.push('$');
            let mut cursor = index.saturating_add(1);
            if chars.get(cursor) == Some(&'{') {
                token.push('{');
                cursor = cursor.saturating_add(1);
                while let Some(&part) = chars.get(cursor) {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                    if part == '}' {
                        break;
                    }
                }
            } else {
                while let Some(&part) = chars.get(cursor) {
                    let allowed = part.is_ascii_alphanumeric()
                        || matches!(part, '_' | '?' | '@' | '*' | '#' | '$')
                        || (powershell && part == ':');
                    if !allowed {
                        break;
                    }
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                }
            }
            if token.len() > 1 {
                push_token(out, "variable", &token);
            } else {
                push_token(out, "operator", "$");
            }
            index = cursor;
            at_command_start = false;
            continue;
        }
        if matches!(ch, '|' | '&' | ';' | '<' | '>' | '=') {
            let mut token = String::new();
            token.push(ch);
            let mut cursor = index.saturating_add(1);
            if ch != '=' {
                while let Some(&part) = chars.get(cursor) {
                    if matches!(part, '|' | '&' | ';' | '<' | '>') {
                        token.push(part);
                        cursor = cursor.saturating_add(1);
                    } else {
                        break;
                    }
                }
            }
            push_token(out, "operator", &token);
            at_command_start = matches!(ch, '|' | '&' | ';');
            index = cursor;
            continue;
        }
        if matches!(ch, '(' | ')' | '[' | ']' | '{' | '}') {
            push_token(out, "punctuation", &char_string(ch));
            if matches!(ch, '(' | '{') {
                at_command_start = true;
            } else if matches!(ch, ')' | '}') {
                at_command_start = false;
            }
            index = index.saturating_add(1);
            continue;
        }
        let mut word = String::new();
        let mut cursor = index;
        while let Some(&part) = chars.get(cursor) {
            if part.is_whitespace()
                || matches!(
                    part,
                    '|' | '&'
                        | ';'
                        | '<'
                        | '>'
                        | '='
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '{'
                        | '}'
                        | '\''
                        | '"'
                        | '`'
                        | '$'
                )
            {
                break;
            }
            if part == '#' && !word.is_empty() {
                word.push(part);
                cursor = cursor.saturating_add(1);
                continue;
            }
            if part == '#' {
                break;
            }
            word.push(part);
            cursor = cursor.saturating_add(1);
        }
        if word.is_empty() {
            push_escaped_char(out, ch);
            index = index.saturating_add(1);
            continue;
        }
        let followed_by_equals = chars.get(cursor) == Some(&'=');
        if followed_by_equals
            && !word.starts_with('-')
            && word
                .chars()
                .all(|part| part.is_ascii_alphanumeric() || part == '_')
        {
            push_token(out, "property", &word);
            at_command_start = false;
        } else if is_shell_keyword(&word, powershell) {
            push_token(out, "keyword", &word);
            at_command_start = keeps_command_start(&word, powershell);
        } else if word.starts_with('-') && word.chars().count() > 1 {
            push_token(out, "flag", &word);
            at_command_start = false;
        } else if at_command_start {
            push_token(out, "command", &word);
            at_command_start = false;
        } else if word.chars().all(|part| part.is_ascii_digit()) {
            push_token(out, "number", &word);
        } else {
            push_plain(out, &word);
        }
        index = cursor;
    }
}

fn is_shell_keyword(word: &str, powershell: bool) -> bool {
    if powershell {
        POWERSHELL_KEYWORDS
            .iter()
            .any(|keyword| word.eq_ignore_ascii_case(keyword))
    } else {
        SHELL_KEYWORDS.contains(&word)
    }
}

fn keeps_command_start(word: &str, powershell: bool) -> bool {
    if powershell {
        POWERSHELL_COMMAND_PREFIXES
            .iter()
            .any(|prefix| word.eq_ignore_ascii_case(prefix))
    } else {
        SHELL_COMMAND_PREFIXES.contains(&word)
    }
}

fn highlight_toml(code: &str) -> String {
    let lines: Vec<&str> = code.split('\n').collect();
    let mut out = String::new();
    for (index, line) in lines.iter().enumerate() {
        highlight_toml_line(line, &mut out);
        if index.saturating_add(1) < lines.len() {
            out.push('\n');
        }
    }
    out
}

fn highlight_toml_line(line: &str, out: &mut String) {
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0_usize;
    while let Some(&ch) = chars.get(index) {
        if ch.is_whitespace() {
            out.push(ch);
            index = index.saturating_add(1);
        } else {
            break;
        }
    }
    let Some(&first) = chars.get(index) else {
        return;
    };
    if first == '#' {
        let comment: String = chars
            .get(index..)
            .map_or_else(String::new, |tail| tail.iter().collect());
        push_token(out, "comment", &comment);
        return;
    }
    if first == '[' {
        let mut cursor = index;
        while let Some(&part) = chars.get(cursor) {
            if part == '#' {
                break;
            }
            if matches!(part, '[' | ']') {
                push_token(out, "punctuation", &char_string(part));
                cursor = cursor.saturating_add(1);
            } else if matches!(part, '\'' | '"') {
                let (token, next) = scan_quoted(&chars, cursor, part, part == '"');
                push_token(out, "string", &token);
                cursor = next;
            } else if part == '.' {
                push_token(out, "punctuation", ".");
                cursor = cursor.saturating_add(1);
            } else if part.is_whitespace() {
                out.push(part);
                cursor = cursor.saturating_add(1);
            } else {
                let mut token = String::new();
                while let Some(&key) = chars.get(cursor) {
                    if key.is_whitespace() || matches!(key, '.' | '[' | ']' | '#' | '\'' | '"') {
                        break;
                    }
                    token.push(key);
                    cursor = cursor.saturating_add(1);
                }
                push_token(out, "property", &token);
            }
        }
        if let Some(comment_start) = find_toml_comment(&chars, cursor) {
            let comment: String = chars
                .get(comment_start..)
                .map_or_else(String::new, |tail| tail.iter().collect());
            push_token(out, "comment", &comment);
        }
        return;
    }
    let mut equals: Option<usize> = None;
    let mut cursor = index;
    let mut quote: Option<char> = None;
    while let Some(&part) = chars.get(cursor) {
        if let Some(active_quote) = quote {
            if part == active_quote
                && (active_quote != '"' || previous_char(&chars, cursor) != Some('\\'))
            {
                quote = None;
            }
            cursor = cursor.saturating_add(1);
            continue;
        }
        if matches!(part, '\'' | '"') {
            quote = Some(part);
            cursor = cursor.saturating_add(1);
            continue;
        }
        if part == '#' {
            break;
        }
        if part == '=' {
            equals = Some(cursor);
            break;
        }
        cursor = cursor.saturating_add(1);
    }
    if let Some(equals_index) = equals {
        highlight_toml_key(chars.get(index..equals_index).unwrap_or(&[]), out);
        push_token(out, "operator", "=");
        highlight_toml_value(&chars, equals_index.saturating_add(1), out);
    } else {
        highlight_toml_value(&chars, index, out);
    }
}

fn find_toml_comment(chars: &[char], start: usize) -> Option<usize> {
    let mut cursor = start;
    while let Some(&part) = chars.get(cursor) {
        if part == '#' {
            return Some(cursor);
        }
        cursor = cursor.saturating_add(1);
    }
    None
}

fn highlight_toml_key(key: &[char], out: &mut String) {
    let mut index = 0_usize;
    while let Some(&ch) = key.get(index) {
        if ch.is_whitespace() {
            out.push(ch);
            index = index.saturating_add(1);
        } else if matches!(ch, '\'' | '"') {
            let (token, next) = scan_quoted(key, index, ch, ch == '"');
            push_token(out, "string", &token);
            index = next;
        } else if ch == '.' {
            push_token(out, "punctuation", ".");
            index = index.saturating_add(1);
        } else {
            let mut token = String::new();
            let mut cursor = index;
            while let Some(&part) = key.get(cursor) {
                if part.is_whitespace() || matches!(part, '.' | '\'' | '"') {
                    break;
                }
                token.push(part);
                cursor = cursor.saturating_add(1);
            }
            push_token(out, "property", &token);
            index = cursor;
        }
    }
}

fn highlight_toml_value(chars: &[char], start: usize, out: &mut String) {
    let mut index = start;
    while let Some(&ch) = chars.get(index) {
        if ch.is_whitespace() {
            out.push(ch);
            index = index.saturating_add(1);
            continue;
        }
        if ch == '#' {
            let comment: String = chars
                .get(index..)
                .map_or_else(String::new, |tail| tail.iter().collect());
            push_token(out, "comment", &comment);
            return;
        }
        if matches!(ch, '\'' | '"') {
            let triple = chars.get(index.saturating_add(1)) == Some(&ch)
                && chars.get(index.saturating_add(2)) == Some(&ch);
            if triple {
                let mut token = String::new();
                token.push(ch);
                token.push(ch);
                token.push(ch);
                let mut cursor = index.saturating_add(3);
                while let Some(&part) = chars.get(cursor) {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                    if part == ch
                        && chars.get(cursor) == Some(&ch)
                        && chars.get(cursor.saturating_add(1)) == Some(&ch)
                    {
                        token.push(ch);
                        token.push(ch);
                        cursor = cursor.saturating_add(2);
                        break;
                    }
                }
                push_token(out, "string", &token);
                index = cursor;
            } else {
                let (token, next) = scan_quoted(chars, index, ch, ch == '"');
                push_token(out, "string", &token);
                index = next;
            }
            continue;
        }
        if ch.is_ascii_digit()
            || (matches!(ch, '+' | '-')
                && chars
                    .get(index.saturating_add(1))
                    .is_some_and(char::is_ascii_digit))
        {
            let mut token = String::new();
            let mut cursor = index;
            while let Some(&part) = chars.get(cursor) {
                if part.is_ascii_alphanumeric() || matches!(part, '.' | '_' | ':' | '+' | '-') {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            push_token(out, "number", &token);
            index = cursor;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let mut token = String::new();
            let mut cursor = index;
            while let Some(&part) = chars.get(cursor) {
                if part.is_ascii_alphanumeric() || matches!(part, '_' | '-') {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            let mut lookahead = cursor;
            while let Some(&space) = chars.get(lookahead) {
                if space.is_whitespace() {
                    lookahead = lookahead.saturating_add(1);
                } else {
                    break;
                }
            }
            if chars.get(lookahead) == Some(&'=') {
                push_token(out, "property", &token);
            } else if matches!(token.as_str(), "true" | "false" | "inf" | "nan") {
                push_token(out, "keyword", &token);
            } else {
                push_plain(out, &token);
            }
            index = cursor;
            continue;
        }
        if matches!(ch, '[' | ']' | '{' | '}' | ',') {
            push_token(out, "punctuation", &char_string(ch));
            index = index.saturating_add(1);
            continue;
        }
        if ch == '=' {
            push_token(out, "operator", "=");
            index = index.saturating_add(1);
            continue;
        }
        push_escaped_char(out, ch);
        index = index.saturating_add(1);
    }
}

fn highlight_json(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    let mut out = String::new();
    let mut index = 0_usize;
    while let Some(&ch) = chars.get(index) {
        if ch.is_whitespace() {
            out.push(ch);
            index = index.saturating_add(1);
            continue;
        }
        if ch == '"' {
            let (token, next) = scan_quoted(&chars, index, '"', true);
            let mut lookahead = next;
            while let Some(&space) = chars.get(lookahead) {
                if space.is_whitespace() {
                    lookahead = lookahead.saturating_add(1);
                } else {
                    break;
                }
            }
            let class = if chars.get(lookahead) == Some(&':') {
                "property"
            } else {
                "string"
            };
            push_token(&mut out, class, &token);
            index = next;
            continue;
        }
        if ch == '-' || ch.is_ascii_digit() {
            let mut token = String::new();
            let mut cursor = index;
            while let Some(&part) = chars.get(cursor) {
                if part.is_ascii_digit() || matches!(part, '-' | '+' | '.' | 'e' | 'E') {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            push_token(&mut out, "number", &token);
            index = cursor;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            let mut token = String::new();
            let mut cursor = index;
            while let Some(&part) = chars.get(cursor) {
                if part.is_ascii_alphabetic() {
                    token.push(part);
                    cursor = cursor.saturating_add(1);
                } else {
                    break;
                }
            }
            if matches!(token.as_str(), "true" | "false" | "null") {
                push_token(&mut out, "keyword", &token);
            } else {
                push_plain(&mut out, &token);
            }
            index = cursor;
            continue;
        }
        if matches!(ch, '{' | '}' | '[' | ']' | ',' | ':') {
            push_token(&mut out, "punctuation", &char_string(ch));
            index = index.saturating_add(1);
            continue;
        }
        push_escaped_char(&mut out, ch);
        index = index.saturating_add(1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::highlight_code;

    #[test]
    fn shell_highlights_commands_variables_strings_and_comments() {
        let html = highlight_code(
            "sh",
            "# setup\nSTATE=\"$HOME/.local/share/quantlinks\"\nnetctl --state-dir \"$STATE\" status --json\n",
        );
        assert!(html.contains("<span class=\"tok-comment\"># setup</span>"));
        assert!(html.contains("<span class=\"tok-property\">STATE</span>"));
        assert!(html.contains(
            "<span class=\"tok-string\">&quot;$HOME/.local/share/quantlinks&quot;</span>"
        ));
        assert!(html.contains("<span class=\"tok-command\">netctl</span>"));
        assert!(html.contains("<span class=\"tok-flag\">--state-dir</span>"));
        assert!(html.contains("<span class=\"tok-flag\">--json</span>"));
    }

    #[test]
    fn shell_heredoc_body_is_string_highlighted() {
        let html = highlight_code("sh", "python3 - <<'PY'\nprint(\"<tag>\")\nPY\n");
        assert!(html.contains("<span class=\"tok-string\">print(&quot;&lt;tag&gt;&quot;)</span>"));
        assert!(html.contains("<span class=\"tok-string\">PY</span>"));
    }

    #[test]
    fn powershell_highlights_variables_and_cmdlets() {
        let html = highlight_code(
            "powershell",
            "$token = (Get-Content \"$STATE\\netd-session.json\" -Raw | ConvertFrom-Json).bearer_token\n",
        );
        assert!(html.contains("<span class=\"tok-variable\">$token</span>"));
        assert!(html.contains("<span class=\"tok-command\">Get-Content</span>"));
        assert!(html.contains("<span class=\"tok-flag\">-Raw</span>"));
        assert!(html.contains("<span class=\"tok-command\">ConvertFrom-Json</span>"));
    }

    #[test]
    fn toml_highlights_tables_keys_values_and_comments() {
        let html = highlight_code(
            "toml",
            "[radio]\nenabled = true # live radio\nbaud = 115200\nkind = \"rnode\"\n",
        );
        assert!(html.contains("<span class=\"tok-punctuation\">[</span><span class=\"tok-property\">radio</span><span class=\"tok-punctuation\">]</span>"));
        assert!(html.contains("<span class=\"tok-property\">enabled</span>"));
        assert!(html.contains("<span class=\"tok-keyword\">true</span>"));
        assert!(html.contains("<span class=\"tok-comment\"># live radio</span>"));
        assert!(html.contains("<span class=\"tok-number\">115200</span>"));
        assert!(html.contains("<span class=\"tok-string\">&quot;rnode&quot;</span>"));
    }

    #[test]
    fn json_highlights_keys_strings_numbers_and_literals() {
        let html = highlight_code(
            "json",
            "{\"version\": 1, \"enabled\": true, \"name\": \"a < b\"}",
        );
        assert!(html.contains("<span class=\"tok-property\">&quot;version&quot;</span>"));
        assert!(html.contains("<span class=\"tok-number\">1</span>"));
        assert!(html.contains("<span class=\"tok-keyword\">true</span>"));
        assert!(html.contains("<span class=\"tok-string\">&quot;a &lt; b&quot;</span>"));
    }

    #[test]
    fn unknown_language_is_plain_escaped_text() {
        let html = highlight_code("text", "a < b & c");
        assert_eq!(html, "a &lt; b &amp; c");
    }
}
