//! `sinrastro` command line.
//!
//!   sinrastro inspect FILE...           what each file reveals
//!   sinrastro clean FILE... [-o DIR]    writes NAME.clean.EXT (or into DIR)
//!   add --json for machine-readable output.
use sinrastro_core::{clean_verified, inspect, Report};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str = "Sin Rastro — remove what your files say about you.

Usage:
  sinrastro inspect [--json] FILE...
  sinrastro clean [--json] [-o DIR] [--in-place] FILE...

clean never overwrites the original unless --in-place is given; by default it writes
NAME.clean.EXT next to it. Exit code 0 = everything clean, 1 = something failed.";

fn print_report(path: &Path, r: &Report) {
    println!("{} ({})", path.display(), r.format);
    if r.findings.is_empty() {
        println!("  nothing identifying found");
    }
    for f in &r.findings {
        println!("  [{:?}] {}: {}", f.kind, f.field, f.value.replace('\n', " "));
    }
    if let Some(g) = r.gps {
        println!("  location: {:.5}, {:.5}", g.lat, g.lon);
    }
}

fn out_path(input: &Path, dir: Option<&Path>, in_place: bool) -> PathBuf {
    if in_place {
        return input.to_path_buf();
    }
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let name = match input.extension() {
        Some(e) => format!("{stem}.clean.{}", e.to_string_lossy()),
        None => format!("{stem}.clean"),
    };
    match dir {
        Some(d) => d.join(name),
        None => input.with_file_name(name),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().cloned() else {
        println!("{HELP}");
        return ExitCode::from(2);
    };
    let mut json = false;
    let mut in_place = false;
    let mut dir: Option<PathBuf> = None;
    let mut files = Vec::new();
    let mut it = args.into_iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--in-place" => in_place = true,
            "-o" | "--out" => dir = it.next().map(PathBuf::from),
            "-h" | "--help" => {
                println!("{HELP}");
                return ExitCode::SUCCESS;
            }
            _ => files.push(PathBuf::from(a)),
        }
    }
    if files.is_empty() || !matches!(cmd.as_str(), "inspect" | "clean") {
        println!("{HELP}");
        return ExitCode::from(2);
    }
    if let Some(d) = &dir {
        if let Err(e) = std::fs::create_dir_all(d) {
            eprintln!("{}: {e}", d.display());
            return ExitCode::FAILURE;
        }
    }
    let mut ok = true;
    let mut out_json = Vec::new();
    for f in &files {
        let data = match std::fs::read(f) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                ok = false;
                continue;
            }
        };
        if cmd == "inspect" {
            match inspect(&data) {
                Ok(r) => {
                    if json {
                        out_json.push(serde_json::json!({"file": f, "report": r}));
                    } else {
                        print_report(f, &r);
                    }
                }
                Err(e) => {
                    eprintln!("{}: {e}", f.display());
                    ok = false;
                }
            }
            continue;
        }
        match clean_verified(&data) {
            Ok((before, cleaned, after)) => {
                let dest = out_path(f, dir.as_deref(), in_place);
                if let Err(e) = std::fs::write(&dest, &cleaned) {
                    eprintln!("{}: {e}", dest.display());
                    ok = false;
                    continue;
                }
                ok &= after.is_clean();
                if json {
                    out_json.push(serde_json::json!({"file": f, "output": dest, "before": before, "after": after}));
                } else {
                    println!(
                        "{} → {}: removed {} item(s){}",
                        f.display(),
                        dest.display(),
                        before.findings.len(),
                        if after.is_clean() { "" } else { " — WARNING: some items remain" }
                    );
                    for r in &after.findings {
                        println!("  remains [{:?}] {}: {}", r.kind, r.field, r.value);
                    }
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                ok = false;
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&out_json).unwrap());
    }
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
