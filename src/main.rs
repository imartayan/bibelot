use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// One or more DOIs, PMIDs, PMC IDs, arXiv IDs/URLs or bioRxiv/medRxiv URLs
    #[arg(required = true)]
    ids: Vec<String>,

    /// Copy the output to the clipboard
    #[arg(short, long)]
    clipboard: bool,

    /// Write the output to a file (appends if the file already exists)
    #[arg(short, long)]
    output: Option<PathBuf>,
}

fn main() {
    let cli = Cli::parse();
    let mut had_error = false;
    let mut outputs: Vec<String> = Vec::new();

    for id in &cli.ids {
        match bibelot::lookup(id) {
            Ok(output) => outputs.push(output),
            Err(e) => {
                eprintln!("Error ({}): {e}", id);
                had_error = true;
            }
        }
    }

    let combined = outputs.join("\n\n");

    if !combined.is_empty() {
        if let Some(ref path) = cli.output {
            write_to_file(path, &combined);
        } else {
            println!("{combined}");
        }
        if cli.clipboard {
            copy_to_clipboard(&combined);
        }
    }

    if had_error {
        std::process::exit(1);
    }
}

fn write_to_file(path: &std::path::Path, text: &str) {
    use std::io::Write;
    let mut file = match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Error: could not open {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    let is_empty = file.metadata().is_ok_and(|m| m.len() == 0);
    let separator = if is_empty { "" } else { "\n" };
    if let Err(e) = writeln!(file, "{separator}{text}") {
        eprintln!("Error: could not write to {}: {e}", path.display());
        std::process::exit(1);
    }
}

fn copy_to_clipboard(text: &str) {
    match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text)) {
        Ok(()) => {}
        Err(e) => {
            eprintln!("Error: could not copy to clipboard: {e}");
            std::process::exit(1);
        }
    }
}
