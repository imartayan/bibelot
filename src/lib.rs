pub mod bib;
mod detect;

use detect::{IdType, detect};

// ---------------------------------------------------------------------------
// Error
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum Error {
    UnrecognizedId(String),
    Http(u16),
    Network(String),
    NotFound,
    Parse { message: String, raw: String },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::UnrecognizedId(id) => write!(
                f,
                "unrecognized identifier {id:?}. Must be a DOI, PMID, PMC ID, arXiv ID, or bioRxiv/medRxiv URL"
            ),
            Error::Http(code) => write!(f, "HTTP error {code}"),
            Error::Network(e) => write!(f, "Network error: {e}"),
            Error::NotFound => write!(f, "Not found"),
            Error::Parse { message, raw } => {
                write!(f, "failed to parse BibTeX: {message}\nRaw response:\n{raw}")
            }
        }
    }
}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::StatusCode(code) => Error::Http(code),
            other => Error::Network(other.to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Resolve a raw identifier string to a formatted BibTeX entry.
pub fn lookup(raw_id: &str) -> Result<String, Error> {
    let (raw_bib, preprint_server) = resolve(raw_id)?;
    let mut bib = bib::Bib::parse(&raw_bib).map_err(|message| Error::Parse {
        message,
        raw: raw_bib,
    })?;
    if let Some(server) = preprint_server {
        bib.tags.insert("journal".into(), server.into());
    }
    if !bib.tags.contains_key("year")
        && let Some(doi) = bib.doi()
        && let Some(year) = crossref_year(doi)
    {
        bib.key_order.push("year".into());
        bib.tags.insert("year".into(), year);
    }
    Ok(bib.to_pretty_string())
}

// ---------------------------------------------------------------------------
// Routing + HTTP fetching
// ---------------------------------------------------------------------------

/// Returns the raw BibTeX and, for unpublished preprints, the name of the preprint server.
fn resolve(raw_id: &str) -> Result<(String, Option<&'static str>), Error> {
    Ok(
        match detect(raw_id).ok_or_else(|| Error::UnrecognizedId(raw_id.to_string()))? {
            IdType::Doi(doi) => (fetch_bib(&doi)?, None),
            IdType::RxivDoi(doi) => match rxiv_details(&doi) {
                Some((_, Some(journal_doi))) => {
                    eprintln!("Note: redirected to published version ({journal_doi})");
                    (fetch_bib(&journal_doi)?, None)
                }
                Some((server, None)) => (fetch_bib(&doi)?, Some(server)),
                None => (fetch_bib(&doi)?, None),
            },
            IdType::Pmid(pmid) => (fetch_bib(&pmid_to_doi(&pmid)?)?, None),
            IdType::PmcId(pmc) => (fetch_bib(&pmid_to_doi(&pmc)?)?, None),
            IdType::ArxivId(arxiv_id) => (resolve_arxiv(&arxiv_id)?, None),
        },
    )
}

fn fetch_bib(doi: &str) -> Result<String, Error> {
    ureq::get(&format!("https://doi.org/{doi}"))
        .header("Accept", "application/x-bibtex; charset=utf-8")
        .call()?
        .body_mut()
        .read_to_string()
        .map_err(|e| Error::Network(e.to_string()))
}

fn pmid_to_doi(pmid: &str) -> Result<String, Error> {
    let text = ureq::get(&format!(
        "https://www.pubmedcentral.nih.gov/utils/idconv/v1.0/?format=json&ids={pmid}"
    ))
    .call()?
    .body_mut()
    .read_to_string()
    .map_err(|e| Error::Network(e.to_string()))?;

    let body: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| Error::Network(e.to_string()))?;

    body["records"][0]["doi"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or(Error::NotFound)
}

/// Find the preprint server hosting a 10.1101 DOI with the bioRxiv API, and its published DOI if any.
/// Returns `None` if no server knows the DOI or the lookup fails.
fn rxiv_details(doi: &str) -> Option<(&'static str, Option<String>)> {
    ["bioRxiv", "medRxiv"].into_iter().find_map(|server| {
        let server_path = server.to_lowercase();
        let url = format!("https://api.biorxiv.org/details/{server_path}/{doi}/na/json");
        let text = ureq::get(&url)
            .call()
            .ok()?
            .body_mut()
            .read_to_string()
            .ok()?;
        let body: serde_json::Value = serde_json::from_str(&text).ok()?;
        let published = body["collection"][0]["published"].as_str()?;
        Some((server, (published != "NA").then(|| published.to_string())))
    })
}

/// Publication year from Crossref, for entries where doi.org omits it.
fn crossref_year(doi: &str) -> Option<String> {
    let text = ureq::get(&format!("https://api.crossref.org/works/{doi}"))
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    year_from_crossref(&serde_json::from_str(&text).ok()?)
}

fn year_from_crossref(body: &serde_json::Value) -> Option<String> {
    ["issued", "published-online", "published-print", "published"]
        .iter()
        .find_map(|field| body["message"][field]["date-parts"][0][0].as_u64())
        .map(|year| year.to_string())
}

/// GET a URL, retrying up to 3 times with exponential backoff on HTTP 429.
fn get_retrying(url: &str) -> Result<String, Error> {
    let mut delay_secs = 1u64;
    for attempt in 0..3 {
        match ureq::get(url).call() {
            Ok(mut resp) => {
                return resp
                    .body_mut()
                    .read_to_string()
                    .map_err(|e| Error::Network(e.to_string()));
            }
            Err(ureq::Error::StatusCode(429)) if attempt < 2 => {
                eprintln!("Rate limited, retrying in {delay_secs}s...");
                std::thread::sleep(std::time::Duration::from_secs(delay_secs));
                delay_secs *= 3;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Http(429))
}

fn resolve_arxiv(arxiv_id: &str) -> Result<String, Error> {
    let url = format!("https://export.arxiv.org/api/query?id_list={arxiv_id}");
    let xml = get_retrying(&url)?;

    // If the paper has a registered journal DOI, use it for authoritative BibTeX.
    if let Some(doi) = xml_text(&xml, "arxiv:doi") {
        let doi = doi.trim();
        eprintln!("Note: redirected to published version ({doi})");
        return fetch_bib(doi);
    }

    // Fallback: build an @article entry from the arXiv feed metadata.
    bib_from_arxiv_feed(&xml, arxiv_id)
}

/// Extract the text content of the first occurrence of `<tag>...</tag>`.
fn xml_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(open.as_str())? + open.len();
    let end = xml[start..].find(close.as_str())?;
    Some(&xml[start..start + end])
}

fn bib_from_arxiv_feed(xml: &str, arxiv_id: &str) -> Result<String, Error> {
    let entry_start = xml.find("<entry>").ok_or(Error::NotFound)? + "<entry>".len();
    let entry_end = xml[entry_start..].find("</entry>").ok_or(Error::NotFound)?;
    let entry = &xml[entry_start..entry_start + entry_end];

    let title = xml_text(entry, "title")
        .ok_or(Error::NotFound)?
        .trim()
        .to_string();

    let mut authors: Vec<String> = Vec::new();
    let mut rest = entry;
    while let Some(pos) = rest.find("<name>") {
        rest = &rest[pos + "<name>".len()..];
        if let Some(end) = rest.find("</name>") {
            authors.push(rest[..end].trim().to_string());
            rest = &rest[end + "</name>".len()..];
        }
    }
    if authors.is_empty() {
        return Err(Error::NotFound);
    }

    let year = xml_text(entry, "published")
        .and_then(|s| s.get(..4))
        .unwrap_or("????");

    let primary_class = xml.find("arxiv:primary_category").and_then(|pos| {
        let s = &xml[pos..];
        let t = s.find("term=\"")? + "term=\"".len();
        let e = s[t..].find('"')?;
        Some(s[t..t + e].to_string())
    });

    let key = authors
        .first()
        .and_then(|name| name.split_whitespace().last())
        .unwrap_or("unknown")
        .to_string()
        + year;

    // Strip version suffix (e.g. "2603.25417v2" to "2603.25417") for the DOI.
    let bare_id = arxiv_id.split('v').next().unwrap_or(arxiv_id);
    let arxiv_doi = format!("10.48550/arXiv.{bare_id}");

    let mut bib = format!(
        "@article{{{key},\n  title = {{{title}}},\n  author = {{{}}},\n  year = {{{year}}},\n  journal = {{arXiv}},\n  eprint = {{{arxiv_id}}},\n  archivePrefix = {{arXiv}}",
        authors.join(" and ")
    );
    if let Some(pc) = primary_class {
        bib.push_str(&format!(",\n  primaryClass = {{{pc}}}"));
    }
    bib.push_str(&format!(",\n  DOI = {{{arxiv_doi}}}\n}}"));

    Ok(bib)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn year_from_first_available_crossref_date() {
        let body = serde_json::json!({"message": {
            "issued": {"date-parts": [[null]]},
            "published-print": {"date-parts": [[2021, 3]]},
            "created": {"date-parts": [[2020, 11, 2]]},
        }});
        assert_eq!(year_from_crossref(&body).as_deref(), Some("2021"));
        assert_eq!(year_from_crossref(&serde_json::json!({})), None);

        // The DOI registration date is not a publication year
        let registered_only = serde_json::json!({"message": {
            "issued": {"date-parts": [[null]]},
            "created": {"date-parts": [[2024, 6, 11]]},
        }});
        assert_eq!(year_from_crossref(&registered_only), None);
    }

    #[test]
    fn arxiv_entry_has_doi_without_url() {
        let xml = "<feed><entry><title>A title</title><published>2024-09-08T00:00:00Z</published>\
            <author><name>Jane Doe</name></author></entry></feed>";
        let bib = bib_from_arxiv_feed(xml, "2409.05210v2").unwrap();
        assert!(bib.contains("DOI = {10.48550/arXiv.2409.05210}"));
        assert!(!bib.contains("url"));
    }
}
