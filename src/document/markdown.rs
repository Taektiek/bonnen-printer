use crate::document::profile::PrinterProfile;
use crate::protocol::codepage::encode_text;
use crate::protocol::commands::{FontKind, Sp300Command};

/// A styled span within a single wrapped line of Markdown text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StyledSpan {
    text: String,
    bold: bool,
    underline: bool,
    highlight: bool,
}

/// Strip Markdown links `[label](url)` -> `label` and images `![alt](url)` -> `[alt]`.
fn simplify_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let is_img = chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[';
        if chars[i] == '[' || is_img {
            let start_bracket = if is_img { i + 1 } else { i };
            if let Some(close_br) = chars[start_bracket + 1..]
                .iter()
                .position(|&c| c == ']')
                .map(|p| start_bracket + 1 + p)
            {
                if close_br + 1 < chars.len() && chars[close_br + 1] == '(' {
                    if let Some(close_paren) = chars[close_br + 2..]
                        .iter()
                        .position(|&c| c == ')')
                        .map(|p| close_br + 2 + p)
                    {
                        let label: String = chars[start_bracket + 1..close_br].iter().collect();
                        if is_img {
                            if !label.is_empty() {
                                out.push_str(&format!("[Afbeelding: {label}]"));
                            }
                        } else {
                            out.push_str(&label);
                        }
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Parse inline Markdown (`**bold**`, `__bold__`, `*italic*`, `_italic_`, `` `code` ``) into styled spans.
fn parse_inline_spans(line: &str) -> Vec<StyledSpan> {
    let cleaned = simplify_links(line);
    let chars: Vec<char> = cleaned.chars().collect();
    let mut spans = Vec::new();
    let mut buf = String::new();
    let mut bold = false;
    let mut underline = false;
    let mut highlight = false;
    let mut i = 0;

    let flush = |buf: &mut String,
                 spans: &mut Vec<StyledSpan>,
                 bold: bool,
                 underline: bool,
                 highlight: bool| {
        if !buf.is_empty() {
            spans.push(StyledSpan {
                text: std::mem::take(buf),
                bold,
                underline: underline && !highlight,
                highlight,
            });
        }
    };

    while i < chars.len() {
        if chars[i] == '`' {
            flush(&mut buf, &mut spans, bold, underline, highlight);
            highlight = !highlight;
            i += 1;
            continue;
        }
        if !highlight
            && i + 1 < chars.len()
            && ((chars[i] == '*' && chars[i + 1] == '*')
                || (chars[i] == '_' && chars[i + 1] == '_'))
        {
            flush(&mut buf, &mut spans, bold, underline, highlight);
            bold = !bold;
            i += 2;
            continue;
        }
        if !highlight && (chars[i] == '*' || chars[i] == '_') {
            // Avoid toggling underline on snake_case identifiers
            let prev_alnum = i > 0 && chars[i - 1].is_alphanumeric();
            let next_alnum = i + 1 < chars.len() && chars[i + 1].is_alphanumeric();
            if !(chars[i] == '_' && prev_alnum && next_alnum) {
                flush(&mut buf, &mut spans, bold, underline, highlight);
                underline = !underline;
                i += 1;
                continue;
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut buf, &mut spans, bold, underline, highlight);
    spans
}

/// Word-wrap styled spans into physical printer lines of at most `max_cols` columns.
fn wrap_spans(spans: &[StyledSpan], max_cols: usize, prefix_first: &str, prefix_cont: &str) -> Vec<Vec<StyledSpan>> {
    let mut lines: Vec<Vec<StyledSpan>> = Vec::new();
    let mut cur_line: Vec<StyledSpan> = Vec::new();
    let mut cur_len = 0usize;

    let push_prefix = |line: &mut Vec<StyledSpan>, len: &mut usize, prefix: &str| {
        if !prefix.is_empty() {
            line.push(StyledSpan {
                text: prefix.to_string(),
                bold: false,
                underline: false,
                highlight: false,
            });
            *len += prefix.chars().count();
        }
    };

    push_prefix(&mut cur_line, &mut cur_len, prefix_first);

    for span in spans {
        for token in split_preserving_spaces(&span.text) {
            let t_len = token.chars().count();
            if token.trim().is_empty() {
                if cur_len > prefix_first.chars().count().min(cur_len) && cur_len + t_len <= max_cols {
                    append_span(&mut cur_line, &token, span);
                    cur_len += t_len;
                }
                continue;
            }

            if cur_len + t_len <= max_cols {
                append_span(&mut cur_line, &token, span);
                cur_len += t_len;
            } else {
                if !cur_line.is_empty() {
                    lines.push(std::mem::take(&mut cur_line));
                    cur_len = 0;
                    push_prefix(&mut cur_line, &mut cur_len, prefix_cont);
                }
                let avail = max_cols.saturating_sub(cur_len).max(1);
                if t_len <= avail {
                    append_span(&mut cur_line, &token, span);
                    cur_len += t_len;
                } else {
                    // Hard-wrap very long word
                    let mut chunk = String::new();
                    let mut c_len = 0;
                    for ch in token.chars() {
                        if cur_len + c_len >= max_cols {
                            append_span(&mut cur_line, &chunk, span);
                            lines.push(std::mem::take(&mut cur_line));
                            chunk.clear();
                            c_len = 0;
                            cur_len = 0;
                            push_prefix(&mut cur_line, &mut cur_len, prefix_cont);
                        }
                        chunk.push(ch);
                        c_len += 1;
                    }
                    if !chunk.is_empty() {
                        append_span(&mut cur_line, &chunk, span);
                        cur_len += c_len;
                    }
                }
            }
        }
    }

    if !cur_line.is_empty() {
        lines.push(cur_line);
    }
    lines
}

fn append_span(line: &mut Vec<StyledSpan>, text: &str, template: &StyledSpan) {
    if let Some(last) = line.last_mut() {
        if last.bold == template.bold
            && last.underline == template.underline
            && last.highlight == template.highlight
        {
            last.text.push_str(text);
            return;
        }
    }
    line.push(StyledSpan {
        text: text.to_string(),
        bold: template.bold,
        underline: template.underline,
        highlight: template.highlight,
    });
}

fn split_preserving_spaces(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_space = false;
    for ch in s.chars() {
        let sp = ch.is_whitespace();
        if cur.is_empty() {
            in_space = sp;
            cur.push(if sp { ' ' } else { ch });
        } else if sp == in_space {
            if !sp {
                cur.push(ch);
            }
        } else {
            out.push(std::mem::take(&mut cur));
            in_space = sp;
            cur.push(if sp { ' ' } else { ch });
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn emit_styled_line(
    commands: &mut Vec<Sp300Command>,
    spans: &[StyledSpan],
    profile: &PrinterProfile,
    warnings: &mut Vec<String>,
    block_idx: usize,
) {
    let mut bold = false;
    let mut underline = false;
    let mut highlight = false;

    for sp in spans {
        if sp.bold != bold {
            commands.push(Sp300Command::SetEmphasized(sp.bold));
            bold = sp.bold;
        }
        if sp.highlight != highlight {
            if sp.highlight && underline {
                commands.push(Sp300Command::SetUnderline(false));
                underline = false;
            }
            commands.push(Sp300Command::SetHighlighted(sp.highlight));
            highlight = sp.highlight;
        }
        if !highlight && sp.underline != underline {
            commands.push(Sp300Command::SetUnderline(sp.underline));
            underline = sp.underline;
        }
        let encoded = encode_text(profile.codepage, profile.international_charset, &sp.text);
        for (ch, fb) in encoded.fallbacks {
            if warnings.len() < 20 {
                warnings.push(format!(
                    "Blok {}: teken '{}' vertaald naar '{}'",
                    block_idx + 1,
                    ch,
                    fb
                ));
            }
        }
        if !encoded.bytes.is_empty() {
            commands.push(Sp300Command::RawBytes(encoded.bytes));
        }
    }

    if highlight {
        commands.push(Sp300Command::SetHighlighted(false));
    }
    if underline {
        commands.push(Sp300Command::SetUnderline(false));
    }
    if bold {
        commands.push(Sp300Command::SetEmphasized(false));
    }
    commands.push(Sp300Command::LineFeed);
}

/// Compile Markdown or plain-text content into Star SP300 commands.
pub fn compile_markdown(
    source: &str,
    font: FontKind,
    profile: &PrinterProfile,
    active_font: &mut FontKind,
    commands: &mut Vec<Sp300Command>,
    warnings: &mut Vec<String>,
    block_idx: usize,
    has_printed_anything: &mut bool,
) {
    let base_cols = profile.max_columns_for_font(font);
    let mut in_code_fence = false;

    if *active_font != font {
        commands.push(Sp300Command::SelectFont(font));
        *active_font = font;
    }

    for raw_line in source.lines() {
        let trimmed = raw_line.trim();

        // Fenced code blocks ```
        if trimmed.starts_with("```") {
            in_code_fence = !in_code_fence;
            if in_code_fence {
                if *active_font != FontKind::Font5x9TwoPulse {
                    commands.push(Sp300Command::SelectFont(FontKind::Font5x9TwoPulse));
                    *active_font = FontKind::Font5x9TwoPulse;
                }
            } else if *active_font != font {
                commands.push(Sp300Command::SelectFont(font));
                *active_font = font;
            }
            continue;
        }

        if in_code_fence {
            let code_cols = profile.max_columns_for_font(FontKind::Font5x9TwoPulse);
            let span = StyledSpan {
                text: raw_line.to_string(),
                bold: false,
                underline: false,
                highlight: false,
            };
            for wrapped in wrap_spans(&[span], code_cols, "  ", "  ") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            continue;
        }

        if trimmed.is_empty() {
            commands.push(Sp300Command::LineFeed);
            *has_printed_anything = true;
            continue;
        }

        // Horizontal rule (---, ***, ___)
        if trimmed.len() >= 3
            && (trimmed.chars().all(|c| c == '-' || c == ' ')
                || trimmed.chars().all(|c| c == '*' || c == ' ')
                || trimmed.chars().all(|c| c == '_' || c == ' '))
        {
            let rule = "-".repeat(base_cols);
            let enc = encode_text(profile.codepage, profile.international_charset, &rule);
            commands.push(Sp300Command::RawBytes(enc.bytes));
            commands.push(Sp300Command::LineFeed);
            *has_printed_anything = true;
            continue;
        }

        // Headings (#, ##, ###)
        if let Some(h1) = trimmed.strip_prefix("# ") {
            let dw_cols = (base_cols / 2).max(1);
            let clean = simplify_links(h1.trim());
            let span = StyledSpan {
                text: clean,
                bold: true,
                underline: false,
                highlight: false,
            };
            commands.push(Sp300Command::SetDoubleWidth(true));
            for wrapped in wrap_spans(&[span], dw_cols, "", "") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            commands.push(Sp300Command::SetDoubleWidth(false));
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            let clean = simplify_links(h2.trim());
            let span = StyledSpan {
                text: clean,
                bold: true,
                underline: true,
                highlight: false,
            };
            for wrapped in wrap_spans(&[span], base_cols, "", "") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            continue;
        }
        if let Some(h3) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("#### "))
        {
            let clean = simplify_links(h3.trim());
            let span = StyledSpan {
                text: clean,
                bold: true,
                underline: false,
                highlight: false,
            };
            for wrapped in wrap_spans(&[span], base_cols, "", "") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            continue;
        }

        // Blockquote (> ...)
        if let Some(quote) = trimmed.strip_prefix("> ") {
            let spans = parse_inline_spans(quote);
            for wrapped in wrap_spans(&spans, base_cols, "| ", "| ") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            continue;
        }

        // Bullet list (- item / * item)
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let spans = parse_inline_spans(item);
            for wrapped in wrap_spans(&spans, base_cols, "* ", "  ") {
                emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
                *has_printed_anything = true;
            }
            continue;
        }

        // Normal paragraph line
        let spans = parse_inline_spans(trimmed);
        for wrapped in wrap_spans(&spans, base_cols, "", "") {
            emit_styled_line(commands, &wrapped, profile, warnings, block_idx);
            *has_printed_anything = true;
        }
    }
}
