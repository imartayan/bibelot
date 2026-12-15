# bibelot

Fetch BibTeX entries from DOIs, PMIDs, PMC IDs, arXiv IDs and bioRxiv/medRxiv DOIs.
Adapted from [doi2bib](https://doi2bib.org).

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
  <IDS>...   One or more DOIs, PMIDs, PMC IDs, arXiv IDs/URLs or bioRxiv/medRxiv URLs

Options:
  -c, --clipboard       Copy the output to the clipboard
  -o, --output <FILE>   Append the output to a file
  -h, --help            Print help
```

Entries are separated by a blank line.
Failed lookups are reported on stderr, the other entries are still printed, and the exit code is 1.

## Differences with doi2bib

Preprints are replaced by their published version when there is one: bibelot checks the [bioRxiv API](https://api.biorxiv.org) for bioRxiv and medRxiv DOIs and the `<arxiv:doi>` field of the arXiv feed.
arXiv papers without a journal DOI get an entry built from the arXiv feed, with the `10.48550/arXiv.*` DOI.

The entries returned by doi.org are cleaned up:
- `pages` uses `--`, and placeholder pages (`n/a-n/a`, `1--1` for early access) are removed
- the `url` field is removed when it only points to the DOI
- words like `MinHash`, `LSH` or `lncRNA` are wrapped in braces to keep their case in sentence-case styles
- HTML tags and entities are removed, `&` is escaped, dashes become `--`
- months are written as `jan`, `feb`, etc.
- citation keys are ASCII, and entries without authors get a key from the DOI
- bioRxiv and medRxiv entries use `publisher = {Cold Spring Harbor Laboratory}` and `journal = {bioRxiv}` or `{medRxiv}`, as recommended by bioRxiv
