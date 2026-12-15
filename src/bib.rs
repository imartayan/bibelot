use regex::regex;
use std::collections::HashMap;

#[derive(Debug)]
pub struct Bib {
    pub entry_type: String,
    pub id: String,
    pub tags: HashMap<String, String>,
    /// Preserve original key order for pretty-printing
    pub key_order: Vec<String>,
}

impl Bib {
    /// Parse a raw BibTeX string and apply all post-processing fixes.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut bib = parse_bibtex(raw)?;
        bib.postprocess();
        Ok(bib)
    }

    fn postprocess(&mut self) {
        // ASCII citation key, from the DOI suffix when doi.org has no author (e.g. "2026")
        self.id = ascii_key(&self.id);
        if !self.id.chars().any(|c| c.is_ascii_alphabetic())
            && let Some(doi) = self.doi()
        {
            self.id = ascii_key(doi.split_once('/').map_or(doi, |(_, suffix)| suffix));
        }

        // Strip HTML tags, collapse whitespace, and normalize Unicode dashes across all fields
        for (key, value) in self.tags.iter_mut() {
            *value = clean_field(value);
            if !key.eq_ignore_ascii_case("url") && !key.eq_ignore_ascii_case("doi") {
                *value = escape_ampersand(value);
            }
        }

        // Fix pages field, "1-1" is a placeholder for early-access articles
        if let Some(pages) = self.tags.get("pages") {
            if pages == "n/a-n/a" || pages == "1-1" || pages == "1--1" {
                self.remove_tag("pages");
            } else if !pages.contains("--") {
                // Normalize ASCII hyphen to LaTeX double-hyphen convention.
                let fixed = pages.replace('-', "--");
                self.tags.insert("pages".into(), fixed);
            }
        }

        // URL-decode the url field, drop it if it only duplicates the DOI
        if let Some(url) = self.tags.get("url").cloned() {
            if self.doi().is_some() && regex!(r"^https?://(dx\.)?doi\.org/").is_match(&url) {
                self.remove_tag("url");
            } else {
                self.tags.insert("url".into(), percent_decode(&url));
            }
        }

        // Fix Greek math commands in title (insert missing $ delimiters),
        // then protect acronyms and camel-case words from sentence-casing
        if let Some(title) = self.tags.get("title").cloned() {
            let fixed = protect_capitalized_words(&insert_dollars(&title));
            self.tags.insert("title".into(), fixed);
        }

        // Normalize month to three-letter lowercase abbreviation (e.g. "January" to "jan")
        if let Some(month) = self.tags.get_mut("month") {
            let trimmed = month
                .chars()
                .take(3)
                .map(|c| c.to_ascii_lowercase())
                .collect();
            *month = trimmed;
        }

        // Fix bioRxiv publisher: doi.org returns "openRxiv" but the correct citation
        // per bioRxiv's own guidelines uses Cold Spring Harbor Laboratory + journal field.
        if self.tags.get("publisher").map(|s| s.as_str()) == Some("openRxiv") {
            self.tags
                .insert("publisher".into(), "Cold Spring Harbor Laboratory".into());
            if !self.tags.contains_key("journal") {
                let pos = self
                    .key_order
                    .iter()
                    .position(|k| k == "publisher")
                    .unwrap_or(self.key_order.len());
                self.key_order.insert(pos, "journal".into());
                self.tags.insert("journal".into(), "bioRxiv".into());
            }
        }
    }

    pub fn doi(&self) -> Option<&str> {
        self.tags
            .get("DOI")
            .or(self.tags.get("doi"))
            .map(String::as_str)
    }

    fn remove_tag(&mut self, key: &str) {
        self.tags.remove(key);
        self.key_order.retain(|k| k != key);
    }

    /// Format as a pretty-printed BibTeX string.
    pub fn to_pretty_string(&self) -> String {
        let mut result = format!("@{}{{{}", self.entry_type, self.id);

        for key in &self.key_order {
            if let Some(value) = self.tags.get(key) {
                let encoded = encode_special_chars(value);
                // month is printed without braces (bare value)
                if key == "month" {
                    result.push_str(&format!(",\n  {key} = {encoded}"));
                } else {
                    result.push_str(&format!(",\n  {key} = {{{encoded}}}"));
                }
            }
        }

        result.push_str("\n}");
        result
    }
}

// ---------------------------------------------------------------------------
// BibTeX parser
// ---------------------------------------------------------------------------

/// A minimal hand-written BibTeX parser covering the grammar from bibparser.
/// Handles: @type{id, key={val}, key=bare, key={nested {braces}}, ...}
fn parse_bibtex(input: &str) -> Result<Bib, String> {
    let input = input.trim();

    // Find '@'
    let at = input.find('@').ok_or("Missing '@'")?;
    let rest = &input[at + 1..];

    // Entry type: everything up to '{'
    let brace = rest.find('{').ok_or("Missing '{' after entry type")?;
    let entry_type = rest[..brace].trim().to_string();
    let rest = &rest[brace + 1..];

    // Citation key: everything up to the first ','
    let comma = rest.find(',').ok_or("Missing ',' after citation key")?;
    let id = rest[..comma].trim().to_string();
    let rest = &rest[comma + 1..];

    // Parse key=value pairs
    let mut tags: HashMap<String, String> = HashMap::new();
    let mut key_order: Vec<String> = Vec::new();

    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        // Skip whitespace and commas
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == ',') {
            i += 1;
        }
        if i >= chars.len() || chars[i] == '}' {
            break;
        }

        // Read key
        let key_start = i;
        while i < chars.len() && chars[i] != '=' && chars[i] != '}' {
            i += 1;
        }
        if i >= chars.len() || chars[i] == '}' {
            break;
        }
        let key: String = chars[key_start..i]
            .iter()
            .collect::<String>()
            .trim()
            .to_string();
        i += 1; // skip '='

        // Skip whitespace
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }

        // Read value: either {braced} or bare (up to next comma or closing })
        let value = if i < chars.len() && chars[i] == '{' {
            i += 1; // skip opening '{'
            read_braced(&chars, &mut i)?
        } else {
            read_bare(&chars, &mut i)
        };

        if !key.is_empty() {
            key_order.push(key.clone());
            tags.insert(key, value);
        }
    }

    Ok(Bib {
        entry_type,
        id,
        tags,
        key_order,
    })
}

/// Read the content of a brace-delimited value, tracking nested braces.
/// `i` should point to the character after the opening brace.
/// Returns the content with inner braces preserved.
fn read_braced(chars: &[char], i: &mut usize) -> Result<String, String> {
    let mut depth = 1usize;
    let mut value = String::new();

    while *i < chars.len() {
        match chars[*i] {
            '{' => {
                depth += 1;
                value.push('{');
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    *i += 1; // skip closing '}'
                    return Ok(value);
                }
                value.push('}');
            }
            c => value.push(c),
        }
        *i += 1;
    }
    Err("Unterminated brace-delimited value".into())
}

/// Read a bare (unbraced) value up to the next ',' or closing '}'.
fn read_bare(chars: &[char], i: &mut usize) -> String {
    let mut value = String::new();
    while *i < chars.len() && chars[*i] != ',' && chars[*i] != '}' {
        value.push(chars[*i]);
        *i += 1;
    }
    value.trim().to_string()
}

// ---------------------------------------------------------------------------
// Post-processing helpers
// ---------------------------------------------------------------------------

/// Strip HTML tags, collapse whitespace, and normalize Unicode dashes.
fn clean_field(s: &str) -> String {
    let no_tags = regex!(r"<[^>]*>").replace_all(s, "");
    let collapsed = regex!(r"\s+").replace_all(&no_tags, " ");
    // Remove spaces before a hyphen followed by a letter: "k -mer" to "k-mer".
    // This repairs words split across inline HTML tags (e.g. <i>k</i>-mer).
    let dehyphen = regex!(r" -([A-Za-z])").replace_all(&collapsed, "-$1");
    // Replace en-dash (U+2013) and em-dash (U+2014) with LaTeX --.
    // Replace right single quotation mark (U+2019) with ASCII apostrophe.
    dehyphen
        .replace(['\u{2013}', '\u{2014}'], "--")
        .replace('\u{2019}', "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

/// Fold common accented Latin letters to ASCII and drop other non-alphanumeric characters.
fn ascii_key(s: &str) -> String {
    const ACCENTED: &str = "àáâãäåçèéêëìíîïñòóôõöøùúûüýÿ";
    const PLAIN: &str = "aaaaaaceeeeiiiinoooooouuuuyy";
    s.chars()
        .filter_map(|c| {
            if c.is_ascii_alphanumeric() {
                return Some(c);
            }
            let lower = c.to_lowercase().next()?;
            let plain = PLAIN
                .chars()
                .nth(ACCENTED.chars().position(|a| a == lower)?)?;
            Some(if c.is_uppercase() {
                plain.to_ascii_uppercase()
            } else {
                plain
            })
        })
        .collect()
}

/// Escape `&` for LaTeX, leaving already escaped `\&` untouched.
fn escape_ampersand(s: &str) -> String {
    regex!(r"\\?&").replace_all(s, r"\&").into_owned()
}

/// Brace words with an uppercase letter past the first character (e.g. "MinHash", "LSH")
/// so that sentence-case styles keep their capitalization.
fn protect_capitalized_words(title: &str) -> String {
    title
        .split(' ')
        .map(|word| {
            // Keep surrounding punctuation outside the braces: "(LSH):" to "({LSH}):"
            let is_punct = |c: char| !c.is_alphanumeric();
            let trimmed = word.trim_start_matches(is_punct);
            let core = trimmed.trim_end_matches(is_punct);
            let (lead, trail) = (&word[..word.len() - trimmed.len()], &trimmed[core.len()..]);
            let has_inner_upper = core
                .split('-')
                .any(|part| part.chars().skip(1).any(|c| c.is_uppercase()));
            let is_latex = word.contains(['{', '}', '\\', '$']);
            if has_inner_upper && !is_latex {
                format!("{lead}{{{core}}}{trail}")
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Mirror of Bib.js insertDollars: wraps \varXxx with $ delimiters.
fn insert_dollars(s: &str) -> String {
    regex!(r"(\{)(\\var[A-Z]?[a-z]*)(\})")
        .replace_all(s, |caps: &regex::Captures| format!("{{${}$}}", &caps[2]))
        .into_owned()
}

/// Mirror of Bib.js encodeSpecialChars.
fn encode_special_chars(s: &str) -> String {
    let table: &[(&str, &str)] = &[
        ("à", r"\`a"),
        ("ô", r"\^o"),
        ("ê", r"\^e"),
        ("â", r"\^a"),
        ("®", r"{\textregistered}"),
        ("ç", r"\c{c}"),
        ("ö", r#"\"{o}"#),
        ("ä", r#"\"{a}"#),
        ("ü", r#"\"{u}"#),
        ("Ö", r#"\"{O}"#),
        ("Ä", r#"\"{A}"#),
        ("Ü", r#"\"{U}"#),
    ];
    let mut result = s.to_string();
    for (from, to) in table {
        result = result.replace(from, to);
    }
    result
}

/// Simple percent-decoding (mirrors decodeURIComponent).
fn percent_decode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            let byte = (hi << 4) | lo;
            // Only decode single-byte ASCII-range characters to avoid mangling UTF-8
            if byte < 0x80 {
                result.push(byte as char);
                i += 3;
                continue;
            }
        }
        result.push(bytes[i] as char);
        i += 1;
    }
    result
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_entry() {
        let raw = r#"@article{author_2020,
  title = {Hello World},
  year = {2020}
}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.entry_type, "article");
        assert_eq!(bib.id, "author2020"); // underscore stripped
        assert_eq!(bib.tags["title"], "Hello World");
        assert_eq!(bib.tags["year"], "2020");
    }

    #[test]
    fn makes_ascii_citation_keys() {
        let raw = r#"@article{Müller_Çelik_2024, title = {A}}"#;
        assert_eq!(Bib::parse(raw).unwrap().id, "MullerCelik2024");

        let raw = r#"@article{2026, DOI = {10.1109/mpot.2026.3755891}}"#;
        assert_eq!(Bib::parse(raw).unwrap().id, "mpot20263755891");
    }

    #[test]
    fn fixes_pages_single_dash() {
        let raw = r#"@article{a, pages = {10-20}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.tags["pages"], "10--20");
    }

    #[test]
    fn removes_na_pages() {
        let raw = r#"@article{a, pages = {n/a-n/a}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert!(!bib.tags.contains_key("pages"));
    }

    #[test]
    fn insert_dollars_in_title() {
        let input = "{\\varEpsilon}";
        assert_eq!(insert_dollars(input), "{$\\varEpsilon$}");
    }

    #[test]
    fn encodes_umlaut() {
        assert_eq!(encode_special_chars("über"), r#"\"{u}ber"#);
    }

    #[test]
    fn fixes_en_dash_everywhere() {
        // pages field
        let raw = r#"@article{a, pages = {443–453}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.tags["pages"], "443--453");

        // title field with em-dash (U+2014)
        let raw2 = "@article{a, title = {Foo\u{2014}Bar}}";
        let bib2 = Bib::parse(raw2).unwrap();
        assert_eq!(bib2.tags["title"], "Foo--Bar");
    }

    #[test]
    fn normalizes_whitespace_and_strips_html() {
        // Unicode whitespace (U+00A0, U+2009) collapsed
        let raw = "@article{a, title = {Hello\u{00A0}World}, journal = {Nature\u{2009}Reviews}}";
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.tags["title"], "Hello World");
        assert_eq!(bib.tags["journal"], "Nature Reviews");

        // Newlines and HTML tags stripped
        let raw2 = "@article{a, title = {A scalable\n  <i>k</i>\n  -mer index}}";
        let bib2 = Bib::parse(raw2).unwrap();
        assert_eq!(bib2.tags["title"], "A scalable k-mer index");
    }

    #[test]
    fn normalizes_month() {
        let raw = r#"@article{a, month = {January}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.tags["month"], "jan");

        let raw2 = r#"@article{a, month = {mar}}"#;
        let bib2 = Bib::parse(raw2).unwrap();
        assert_eq!(bib2.tags["month"], "mar");

        // Numeric months (1-12) must survive unchanged
        let raw3 = r#"@article{a, month = {1}}"#;
        assert_eq!(Bib::parse(raw3).unwrap().tags["month"], "1");
        let raw4 = r#"@article{a, month = {12}}"#;
        assert_eq!(Bib::parse(raw4).unwrap().tags["month"], "12");
    }

    #[test]
    fn drops_early_access_pages() {
        let raw = r#"@article{a, pages = {1-1}, year = {2026}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert!(!bib.tags.contains_key("pages"));
        assert!(!bib.key_order.contains(&"pages".to_string()));
    }

    #[test]
    fn drops_url_duplicating_doi() {
        let raw = r#"@article{a, url = {http://dx.doi.org/10.1/x}, DOI = {10.1/x}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert!(!bib.tags.contains_key("url"));
        assert!(!bib.to_pretty_string().contains("url"));

        let raw2 = r#"@article{a, url = {https://arxiv.org/abs/1234.5678}, DOI = {10.48550/arXiv.1234.5678}}"#;
        let bib2 = Bib::parse(raw2).unwrap();
        assert_eq!(bib2.tags["url"], "https://arxiv.org/abs/1234.5678");
    }

    #[test]
    fn decodes_html_entities_and_escapes_ampersand() {
        let raw = r#"@article{a, journal = {Computers &amp; Security}, title = {R\&D &lt;3}, url = {https://x.org/?a=1&amp;b=2}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(bib.tags["journal"], r"Computers \& Security");
        assert_eq!(bib.tags["title"], r"R\&D <3");
        assert_eq!(bib.tags["url"], "https://x.org/?a=1&b=2");
    }

    #[test]
    fn protects_capitalized_words_in_title() {
        let raw = r#"@article{a, title = {Searching Web data using MinHash LSH: lncRNA--DNA and {\varEpsilon}}}"#;
        let bib = Bib::parse(raw).unwrap();
        assert_eq!(
            bib.tags["title"],
            "Searching Web data using {MinHash} {LSH}: {lncRNA--DNA} and {$\\varEpsilon$}"
        );
    }

    #[test]
    fn keeps_punctuation_outside_braces() {
        assert_eq!(
            protect_capitalized_words("sketching (LSH), \"MinHash\". k-mer"),
            "sketching ({LSH}), \"{MinHash}\". k-mer"
        );
    }

    #[test]
    fn pretty_print_format() {
        let raw = r#"@article{test_id, title = {A title}, year = {2021}}"#;
        let bib = Bib::parse(raw).unwrap();
        let s = bib.to_pretty_string();
        assert!(s.starts_with("@article{testid"));
        assert!(s.contains("title = {A title}"));
    }
}
