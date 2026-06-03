# bibelot

A command-line tool adapted from [doi2bib](https://doi2bib.org) to fetch BibTeX entries from DOIs, PMIDs, PMC IDs, arXiv IDs/URLs or bioRxiv URLs.

```sh
bibelot 10.1126/science.abj6987
bibelot 1903.12312 https://arxiv.org/abs/2409.05210
bibelot https://www.biorxiv.org/content/10.1101/2025.01.27.634998 10.64898/2026.03.19.712912
```

## Installation

```sh
cargo install -f --git https://github.com/imartayan/bibelot.git
```

## Usage

```
bibelot [OPTIONS] <IDS>...

Arguments:
  <IDS>...   One or more DOIs, PMIDs, PMC IDs, arXiv IDs/URLs or bioRxiv URLs

Options:
  -c, --clipboard       Copy the output to the clipboard
  -o, --output <FILE>   Append the output to a file
  -h, --help            Print help
```

Multiple entries are printed separated by a blank line.
If some IDs fail, the successful entries are still output and the process exits with code 1.

## Additional features over doi2bib

**Preprint-to-journal redirects.**
For bioRxiv URLs, bibelot queries the [bioRxiv API](https://api.biorxiv.org) to check whether the paper has been published in a journal.
If so, it fetches the authoritative journal BibTeX instead of the preprint record and prints a notice.
The same applies to arXiv: if the Atom feed contains an `<arxiv:doi>` element, the journal BibTeX is used.

**arXiv fallback entry.**
When an arXiv paper has no registered journal DOI, bibelot builds a `@article` entry directly from the Atom feed (title, authors, year, primary category) and includes the canonical arXiv DOI (`10.48550/arXiv.XXXX.XXXXX`).

**bioRxiv publisher fix.**
doi.org returns `publisher = {openRxiv}` for bioRxiv preprints.
bibelot corrects this to `publisher = {Cold Spring Harbor Laboratory}` and adds `journal = {bioRxiv}`, matching the citation format recommended by bioRxiv.

**Broader input formats.**
Accepts `https://arxiv.org/abs/XXXX.XXXXX` and `https://www.biorxiv.org/content/...` URLs directly, in addition to the bare identifiers supported by doi2bib.

**Batch lookups.**
Multiple identifiers can be passed in a single invocation.
Results are printed separated by a blank line, making it easy to pipe into a `.bib` file.
Failed lookups are reported to stderr without suppressing the successful ones.

**Clipboard and file output.**
`-c` copies to the system clipboard (macOS, Windows, Linux); `-o refs.bib` appends to a file.

Dependencies are kept minimal:
[`ureq`](https://github.com/algesten/ureq) for blocking HTTP (no async runtime), [`clap`](https://github.com/clap-rs/clap) for the CLI, [`arboard`](https://github.com/1Password/arboard) for cross-platform clipboard, and [`serde_json`](https://github.com/serde-rs/json) for two small JSON responses.
