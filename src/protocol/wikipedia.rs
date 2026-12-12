use std::process::Command;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedWikipediaArticle {
    pub lang: String,
    pub title: String,
    pub markdown_body: String,
    pub url: String,
}

/// Parse either a plain Wikipedia title ("Nederland") or a full Wikipedia URL
/// ("https://en.wikipedia.org/wiki/Dot_matrix_printing") into `(lang, title)`.
pub fn parse_wikipedia_input(input: &str, default_lang: &str) -> (String, String) {
    let trimmed = input.trim();
    if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    {
        if let Some((host, path)) = rest.split_once('/') {
            let lang = host
                .split('.')
                .next()
                .filter(|s| !s.is_empty() && *s != "www" && *s != "m")
                .unwrap_or(default_lang);
            if let Some(after_wiki) = path.strip_prefix("wiki/") {
                let raw_title = after_wiki.split(['#', '?']).next().unwrap_or(after_wiki);
                let decoded = percent_decode(raw_title).replace('_', " ");
                return (lang.to_string(), decoded);
            }
        }
    }
    (default_lang.to_string(), trimmed.to_string())
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Convert MediaWiki plain-text extract (`== Heading ==`) into clean Markdown trimmed to `max_paragraphs`.
pub fn format_extract_to_markdown(extract: &str, max_paragraphs: usize) -> String {
    let mut lines = Vec::new();
    let mut para_count = 0usize;

    for raw in extract.lines() {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        // Convert == Section == / === Subsection === headings
        if t.starts_with("===") && t.ends_with("===") && t.len() > 6 {
            let h = t.trim_matches('=').trim();
            if !h.is_empty() {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(format!("### {h}"));
            }
            continue;
        }
        if t.starts_with("==") && t.ends_with("==") && t.len() > 4 {
            let h = t.trim_matches('=').trim();
            // Stop at References / See also sections
            let low = h.to_lowercase();
            if matches!(
                low.as_str(),
                "zie ook"
                    | "externe links"
                    | "bronnen, noten en/of referenties"
                    | "referenties"
                    | "voetnoten"
                    | "see also"
                    | "references"
                    | "external links"
                    | "further reading"
            ) {
                break;
            }
            if !h.is_empty() {
                if !lines.is_empty() {
                    lines.push(String::new());
                }
                lines.push(format!("## {h}"));
            }
            continue;
        }

        if para_count >= max_paragraphs {
            break;
        }
        if !lines.is_empty() && !lines.last().map(|l| l.starts_with('#')).unwrap_or(false) {
            lines.push(String::new());
        }
        lines.push(t.to_string());
        para_count += 1;
    }

    lines.join("\n")
}

/// Parse MediaWiki `action=query&prop=extracts` JSON response.
pub fn parse_mediawiki_extract_json(
    json_str: &str,
    lang: &str,
    max_paragraphs: usize,
) -> Result<FetchedWikipediaArticle, String> {
    let v: Value = serde_json::from_str(json_str)
        .map_err(|e| format!("Ongeldige Wikipedia-JSON: {e}"))?;

    let pages = v
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(|p| p.as_object())
        .ok_or_else(|| "Geen paginagegevens ontvangen van Wikipedia.".to_string())?;

    let page = pages
        .values()
        .next()
        .ok_or_else(|| "Leeg resultaat van Wikipedia.".to_string())?;

    if page.get("missing").is_some() {
        return Err("Wikipedia-artikel niet gevonden. Controleer de titel of taal.".into());
    }

    let title = page
        .get("title")
        .and_then(|t| t.as_str())
        .unwrap_or("Wikipedia")
        .to_string();

    let extract = page
        .get("extract")
        .and_then(|e| e.as_str())
        .unwrap_or("")
        .trim();

    if extract.is_empty() {
        return Err(format!(
            "Artikel '{}' bevat geen leesbare tekst (mogelijk een doorverwijspagina).",
            title
        ));
    }

    let markdown_body = format_extract_to_markdown(extract, max_paragraphs.max(1));
    let url = format!(
        "https://{}.wikipedia.org/wiki/{}",
        lang,
        title.replace(' ', "_")
    );

    Ok(FetchedWikipediaArticle {
        lang: lang.to_string(),
        title,
        markdown_body,
        url,
    })
}

fn curl_get(url: &str) -> Result<String, String> {
    let out = Command::new("curl")
        .args([
            "-sS",
            "-L",
            "--max-time",
            "12",
            "-H",
            "User-Agent: bonnen-printer/0.1 (Star SP300 receipt printer)",
            url,
        ])
        .output()
        .map_err(|e| format!("Kan 'curl' niet starten: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("Netwerkfout bij ophalen van Wikipedia: {stderr}"));
    }

    String::from_utf8(out.stdout).map_err(|e| format!("UTF-8 fout in Wikipedia-antwoord: {e}"))
}

/// Fetch a Wikipedia article (summary or full text capped by `max_paragraphs`).
pub fn fetch_wikipedia_article(
    input: &str,
    default_lang: &str,
    summary_only: bool,
    max_paragraphs: usize,
) -> Result<FetchedWikipediaArticle, String> {
    let (lang, title) = parse_wikipedia_input(input, default_lang);
    if title.is_empty() {
        return Err("Vul eerst een artikelnaam of Wikipedia-URL in.".into());
    }

    let intro_param = if summary_only { "&exintro=1" } else { "" };
    let api_url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&prop=extracts&explaintext=1&exsectionformat=wiki&redirects=1&format=json{intro_param}&titles={}",
        percent_encode(&title)
    );

    let json = curl_get(&api_url)?;
    parse_mediawiki_extract_json(&json, &lang, max_paragraphs)
}

/// Fetch a random article title from Wikipedia in the given language.
pub fn fetch_random_wikipedia_title(lang: &str) -> Result<String, String> {
    let api_url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&list=random&rnnamespace=0&rnlimit=1&format=json"
    );
    let json = curl_get(&api_url)?;
    let v: Value =
        serde_json::from_str(&json).map_err(|e| format!("Ongeldige JSON van Wikipedia: {e}"))?;
    v.get("query")
        .and_then(|q| q.get("random"))
        .and_then(|r| r.as_array())
        .and_then(|a| a.first())
        .and_then(|item| item.get("title"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| "Kon geen willekeurig artikel ophalen.".into())
}
