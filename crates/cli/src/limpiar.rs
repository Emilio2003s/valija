//! `valija revisar` and `valija limpiar`: the cleaning engine on its own, for files that
//! are not going to a mailbox (a photo for social media, a document for a colleague).

use anyhow::{Context, bail};
use std::path::{Path, PathBuf};
use valija_clean::{Report, clean_verified, inspect};

pub fn print_report(path: &Path, r: &Report) {
    println!("{} ({})", path.display(), r.format);
    if r.findings.is_empty() {
        println!("  no se encontró nada que te identifique");
    }
    for f in &r.findings {
        println!("  [{:?}] {}: {}", f.kind, f.field, f.value.replace('\n', " "));
    }
    if let Some(g) = r.gps {
        println!("  ubicación: {:.5}, {:.5}", g.lat, g.lon);
    }
}

/// Where the cleaned copy goes. Never an existing file (unless `in_place`), so two inputs
/// with the same name cleaned into one directory do not overwrite each other.
pub fn out_path(input: &Path, dir: Option<&Path>, in_place: bool) -> PathBuf {
    if in_place {
        return input.to_path_buf();
    }
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    let ext = input.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 1.. {
        let name = if n == 1 { format!("{stem}.limpio{ext}") } else { format!("{stem}.limpio-{n}{ext}") };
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
pub fn write_atomic(dest: &Path, data: &[u8], original: &Path) -> std::io::Result<()> {
    use std::io::Write;
    let dir = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.valija-tmp", std::process::id()));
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


/// `valija revisar` and `valija limpiar`: what each file reveals, and a clean copy of it.
pub fn run(files: &[PathBuf], clean: bool, json: bool, dir: Option<&Path>, in_place: bool) -> anyhow::Result<()> {
    if let Some(d) = dir {
        std::fs::create_dir_all(d).with_context(|| d.display().to_string())?;
    }
    let mut failed = 0;
    let mut out_json = Vec::new();
    for f in files {
        let data = match std::fs::read(f) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                failed += 1;
                continue;
            }
        };
        if !clean {
            match inspect(&data) {
                Ok(r) if json => out_json.push(serde_json::json!({"file": f, "report": r})),
                Ok(r) => print_report(f, &r),
                Err(e) => {
                    eprintln!("{}: {e}", f.display());
                    failed += 1;
                }
            }
            continue;
        }
        match clean_verified(&data) {
            Ok((before, cleaned, after)) => {
                let dest = out_path(f, dir, in_place);
                if let Err(e) = write_atomic(&dest, &cleaned, f) {
                    eprintln!("{}: {e}", dest.display());
                    failed += 1;
                    continue;
                }
                if !after.is_clean() {
                    failed += 1;
                }
                if json {
                    out_json.push(serde_json::json!({"file": f, "output": dest, "before": before, "after": after}));
                } else {
                    println!(
                        "{} → {}: {} dato(s) quitado(s){}",
                        f.display(),
                        dest.display(),
                        before.findings.len(),
                        if after.is_clean() { "" } else { " — ATENCIÓN: quedan datos" }
                    );
                    for r in &after.findings {
                        println!("  queda [{:?}] {}: {}", r.kind, r.field, r.value);
                    }
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                failed += 1;
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&out_json)?);
    }
    if failed > 0 {
        bail!("{failed} archivo(s) no quedaron limpios");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("valija-limpiar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn outputs_never_overwrite_existing_files() {
        let d = tmpdir("names");
        let a = out_path(Path::new("a/photo.jpg"), Some(&d), false);
        assert_eq!(a, d.join("photo.limpio.jpg"));
        std::fs::write(&a, b"first").unwrap();
        let b = out_path(Path::new("b/photo.jpg"), Some(&d), false);
        assert_eq!(b, d.join("photo.limpio-2.jpg"));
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
