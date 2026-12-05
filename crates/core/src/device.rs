//! Checks on the source's own computer, explained in plain words before anything is sent.
//!
//! None of these checks can prove a computer is safe; they catch the most common ways
//! sources are identified: a work computer managed by the employer, and a file that
//! already sits in a folder synchronised to a cloud service.

use std::path::Path;
use std::process::Command;

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Warning {
    /// The computer is enrolled in device management or joined to an organisation.
    Managed { evidence: String },
    /// The file is inside a folder that uploads itself to a cloud service.
    CloudFolder { file: String, service: String },
}

/// Cloud services whose sync folders are recognisable from the path.
const CLOUD: &[(&str, &str)] = &[
    ("/library/mobile documents/", "iCloud Drive"),
    ("/library/cloudstorage/onedrive", "OneDrive"),
    ("/library/cloudstorage/googledrive", "Google Drive"),
    ("/library/cloudstorage/dropbox", "Dropbox"),
    ("/library/cloudstorage/", "un servicio en la nube"),
    ("onedrive", "OneDrive"),
    ("dropbox", "Dropbox"),
    ("google drive", "Google Drive"),
    ("googledrive", "Google Drive"),
    ("my drive", "Google Drive"),
    ("mi unidad", "Google Drive"),
    ("icloud drive", "iCloud Drive"),
    ("icloudrive", "iCloud Drive"),
    ("nextcloud", "Nextcloud"),
    ("box sync", "Box"),
    ("pcloud", "pCloud"),
    ("mega", "MEGA"),
];

/// The cloud service a path belongs to, if its folder is a known sync folder.
pub fn cloud_service(path: &Path) -> Option<&'static str> {
    let p = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let segments: Vec<&str> = p.split('/').collect();
    for (needle, name) in CLOUD {
        let hit = if needle.contains('/') {
            p.contains(needle)
        } else {
            // A whole folder name, so "megafono.pdf" or "dropboxes" do not count.
            segments.iter().rev().skip(1).any(|s| s == needle || s.starts_with(&format!("{needle} -")))
        };
        if hit {
            return Some(name);
        }
    }
    None
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    Some(format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// Whether this computer is managed by an organisation. `None` means "not detected",
/// which is not the same as "not managed".
pub fn managed() -> Option<String> {
    if cfg!(target_os = "macos") {
        let s = run("profiles", &["status", "-type", "enrollment"])?;
        let yes = s.lines().any(|l| {
            let l = l.to_lowercase();
            (l.contains("enrolled via dep") || l.contains("mdm enrollment")) && l.contains("yes")
        });
        return yes.then(|| "macOS: inscrito en gestión de dispositivos (MDM)".into());
    }
    if cfg!(target_os = "windows") {
        let s = run("dsregcmd", &["/status"])?;
        for key in ["AzureAdJoined", "DomainJoined", "EnterpriseJoined"] {
            if s.lines().any(|l| l.trim().starts_with(key) && l.contains("YES")) {
                return Some(format!("Windows: {key} = YES"));
            }
        }
        return None;
    }
    if Path::new("/etc/krb5.keytab").exists() || Path::new("/etc/sssd/sssd.conf").exists() {
        return Some("Linux: unido a un dominio (Kerberos/SSSD)".into());
    }
    None
}

pub fn check(files: &[&Path]) -> Vec<Warning> {
    let mut w = vec![];
    if let Some(evidence) = managed() {
        w.push(Warning::Managed { evidence });
    }
    for f in files {
        if let Some(service) = cloud_service(f) {
            let file = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            w.push(Warning::CloudFolder { file, service: service.into() });
        }
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_folders() {
        let cases = [
            ("/Users/ana/Library/Mobile Documents/com~apple~CloudDocs/contrato.pdf", Some("iCloud Drive")),
            ("/Users/ana/Library/CloudStorage/OneDrive-Personal/x.docx", Some("OneDrive")),
            ("C:\\Users\\ana\\OneDrive - Empresa SA\\informe.xlsx", Some("OneDrive")),
            ("/home/ana/Dropbox/fotos/a.jpg", Some("Dropbox")),
            ("G:\\My Drive\\notas.txt", Some("Google Drive")),
            ("/Users/ana/Documents/contrato.pdf", None),
            ("/Users/ana/Documents/megafono.pdf", None),
            ("/Users/ana/dropbox.pdf", None),
        ];
        for (p, want) in cases {
            assert_eq!(cloud_service(Path::new(p)), want, "{p}");
        }
    }

    #[test]
    fn check_runs_without_panicking() {
        let w = check(&[Path::new("/home/ana/Dropbox/a.jpg")]);
        assert!(w.iter().any(|x| matches!(x, Warning::CloudFolder { service, .. } if service == "Dropbox")));
    }
}
