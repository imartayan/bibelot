use regex::regex;

pub enum IdType {
    Doi(String),
    RxivDoi(String),
    Pmid(String),
    PmcId(String),
    ArxivId(String),
}

pub fn detect(raw: &str) -> Option<IdType> {
    let s = raw.trim().replace(' ', "");

    // bioRxiv/medRxiv URL or DOI, old (10.1101/123456) or dated (10.1101/2025.01.27.634998)
    let biorxiv_re = regex!(
        r"(?i)^(doi:|(https?://)?(dx\.)?doi\.org/|https?://www\.(bio|med)rxiv\.org/content/)?(?<doi>10\.(1101|64898)/(\d{4}\.\d{2}\.\d{2}\.)?\d{6,})(v\d+)?$"
    );
    if let Some(caps) = biorxiv_re.captures(&s) {
        return Some(IdType::RxivDoi(caps["doi"].to_string()));
    }

    if regex!(r"(?i)^(doi:|(https?://)?(dx\.)?doi\.org/)?10\..+/.+$").is_match(&s) {
        let doi = if s.to_lowercase().starts_with("doi:") {
            s[4..].to_string()
        } else if let Some(pos) = s.to_lowercase().find("doi.org/") {
            s[pos + 8..].to_string()
        } else {
            s
        };
        return Some(IdType::Doi(doi));
    }

    if s.starts_with("PMC") && s[3..].chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Some(IdType::PmcId(s));
    }

    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(IdType::Pmid(s));
    }

    // arxiv.org/abs/ URL
    if let Some(pos) = s.to_lowercase().find("arxiv.org/abs/") {
        return Some(IdType::ArxivId(
            s[pos + "arxiv.org/abs/".len()..].to_string(),
        ));
    }

    if regex!(r"(?i)^(arxiv:)?\d+\.\d+(v\d+)?$").is_match(&s) {
        let id = if s.to_lowercase().starts_with("arxiv:") {
            s[6..].to_string()
        } else {
            s
        };
        return Some(IdType::ArxivId(id));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_bare_doi() {
        assert!(
            matches!(detect("10.1126/science.abj6987"), Some(IdType::Doi(s)) if s == "10.1126/science.abj6987")
        );
    }

    #[test]
    fn detects_doi_with_prefix() {
        assert!(
            matches!(detect("doi:10.1126/science.abj6987"), Some(IdType::Doi(s)) if s == "10.1126/science.abj6987")
        );
    }

    #[test]
    fn detects_doi_with_url() {
        assert!(
            matches!(detect("https://doi.org/10.1126/science.abj6987"), Some(IdType::Doi(s)) if s == "10.1126/science.abj6987")
        );
    }

    #[test]
    fn detects_pmid() {
        assert!(matches!(detect("12345678"), Some(IdType::Pmid(s)) if s == "12345678"));
    }

    #[test]
    fn detects_pmc() {
        assert!(matches!(detect("PMC1234567"), Some(IdType::PmcId(s)) if s == "PMC1234567"));
    }

    #[test]
    fn detects_arxiv() {
        assert!(matches!(detect("2409.05210"), Some(IdType::ArxivId(s)) if s == "2409.05210"));
    }

    #[test]
    fn detects_arxiv_with_prefix() {
        assert!(
            matches!(detect("arxiv:2409.05210"), Some(IdType::ArxivId(s)) if s == "2409.05210")
        );
    }

    #[test]
    fn detects_arxiv_with_version() {
        assert!(matches!(detect("2409.05210v2"), Some(IdType::ArxivId(s)) if s == "2409.05210v2"));
    }

    #[test]
    fn detects_biorxiv_url_with_version() {
        assert!(matches!(
            detect("https://www.biorxiv.org/content/10.1101/2025.01.27.634998v2"),
            Some(IdType::RxivDoi(s)) if s == "10.1101/2025.01.27.634998"
        ));
    }

    #[test]
    fn detects_biorxiv_url_without_version() {
        assert!(matches!(
            detect("https://www.biorxiv.org/content/10.1101/2025.01.27.634998"),
            Some(IdType::RxivDoi(s)) if s == "10.1101/2025.01.27.634998"
        ));
    }

    #[test]
    fn detects_arxiv_url() {
        assert!(matches!(
            detect("https://arxiv.org/abs/2409.05210"),
            Some(IdType::ArxivId(s)) if s == "2409.05210"
        ));
    }

    #[test]
    fn detects_arxiv_url_with_version() {
        assert!(matches!(
            detect("https://arxiv.org/abs/2409.05210v2"),
            Some(IdType::ArxivId(s)) if s == "2409.05210v2"
        ));
    }

    #[test]
    fn detects_medrxiv_url() {
        assert!(matches!(
            detect("https://www.medrxiv.org/content/10.1101/2020.03.04.20030395v1"),
            Some(IdType::RxivDoi(s)) if s == "10.1101/2020.03.04.20030395"
        ));
    }

    #[test]
    fn detects_bare_biorxiv_doi() {
        for id in [
            "10.1101/2022.09.23.509258",
            "doi:10.1101/2022.09.23.509258",
            "https://doi.org/10.1101/2022.09.23.509258",
        ] {
            assert!(
                matches!(detect(id), Some(IdType::RxivDoi(s)) if s == "10.1101/2022.09.23.509258")
            );
        }
        assert!(matches!(detect("10.1101/123456"), Some(IdType::RxivDoi(_))));
        // Other Cold Spring Harbor journals share the 10.1101 prefix
        assert!(matches!(
            detect("10.1101/gr.123456.111"),
            Some(IdType::Doi(_))
        ));
    }

    #[test]
    fn returns_none_for_garbage() {
        assert!(detect("not-an-id").is_none());
        assert!(detect("").is_none());
    }
}
