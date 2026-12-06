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
NAME.clean.EXT next to it (NAME.clean-2.EXT, ... if that file already exists).
Exit code 0 = everything clean, 1 = something failed.";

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

/// Where the cleaned copy goes. Never an existing file (unless `in_place`), so two inputs
/// with the same name cleaned into one directory do not overwrite each other.
fn out_path(input: &Path, dir: Option<&Path>, in_place: bool) -> PathBuf {
    if in_place {
        return input.to_path_buf();
    }
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let ext = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.clean{ext}") } else { format!("{stem}.clean-{n}{ext}") };
        let p = match dir {
            Some(d) => d.join(name),
            None => input.with_file_name(name),
        };
        if std::fs::symlink_metadata(&p).is_err() {
            return p;
        }
    }
    unreachable!()
}

/// Writes to a temporary file in the same directory and renames it over `dest`, so the
/// destination (the original, with --in-place) is never left truncated, e.g. on a full
/// disk. The copy keeps the permission bits of the original.
fn write_atomic(dest: &Path, data: &[u8], original: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let dir = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.sinrastro-tmp", std::process::id()));
    let result = (|| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(original) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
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
                if let Err(e) = write_atomic(&dest, &cleaned, f) {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sinrastro-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn outputs_never_overwrite_existing_files() {
        let d = tmpdir("names");
        let a = out_path(Path::new("a/photo.jpg"), Some(&d), false);
        assert_eq!(a, d.join("photo.clean.jpg"));
        std::fs::write(&a, b"first").unwrap();
        let b = out_path(Path::new("b/photo.jpg"), Some(&d), false);
        assert_eq!(b, d.join("photo.clean-2.jpg"));
        assert_eq!(out_path(Path::new("x/photo.jpg"), None, true), Path::new("x/photo.jpg"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_replaces_and_keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmpdir("atomic");
        let orig = d.join("secret.jpg");
        std::fs::write(&orig, b"original").unwrap();
        std::fs::set_permissions(&orig, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&orig, b"cleaned", &orig).unwrap();
        assert_eq!(std::fs::read(&orig).unwrap(), b"cleaned");
        assert_eq!(std::fs::metadata(&orig).unwrap().permissions().mode() & 0o777, 0o600);
        // A failed write (directory missing) leaves no temporary file and no partial output.
        assert!(write_atomic(&d.join("missing/x.jpg"), b"x", &orig).is_err());
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().collect();
        assert_eq!(left.len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
