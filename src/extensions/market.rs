use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const INDEX_URL: &str = "https://raw.githubusercontent.com/lemonxah/zestbay-extensions/main/index.json";
pub const INDEX_ENV: &str = "ZESTBAY_EXTENSION_INDEX";
const INDEX_LIMIT: u64 = 4 << 20;
const FILE_LIMIT: u64 = 8 << 20;
const TOTAL_LIMIT: u64 = 32 << 20;
const MAX_FILES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exec: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default = "one")]
    pub protocol: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zestbay: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    pub files: Vec<FileEntry>,
}

impl Entry {
    pub fn unmet(&self) -> Option<String> {
        super::manifest::unmet(self.protocol, &self.zestbay)
    }
}

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Index {
    pub format: u32,
    pub base: String,
    #[serde(default)]
    pub extensions: Vec<Entry>,
}

impl Index {
    pub fn find(&self, id: &str) -> Option<&Entry> {
        self.extensions.iter().find(|e| e.id == id)
    }
}

pub fn index_url() -> String {
    std::env::var(INDEX_ENV).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| INDEX_URL.to_string())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(concat!("ZestBay/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn read_limited(mut r: impl Read, limit: u64, what: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    r.by_ref()
        .take(limit + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("could not read {what}: {e}"))?;
    if out.len() as u64 > limit {
        return Err(format!("{what} is larger than {} MB", limit >> 20));
    }
    Ok(out)
}

pub fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file://") {
        let f = std::fs::File::open(path).map_err(|e| format!("could not open {path}: {e}"))?;
        return read_limited(f, limit, path);
    }
    if !url.starts_with("https://") {
        return Err(format!("{url} is not an https:// address"));
    }
    match agent().get(url).call() {
        Ok(mut response) => read_limited(response.body_mut().as_reader(), limit, url),
        Err(ureq::Error::StatusCode(code)) => Err(format!("{url} answered with HTTP {code}")),
        Err(e) => Err(format!("could not download {url}: {e}")),
    }
}

pub fn parse_index(bytes: &[u8]) -> Result<Index, String> {
    let index: Index = serde_json::from_slice(bytes).map_err(|e| format!("the extension list is not valid: {e}"))?;
    if index.format != 1 {
        return Err(format!("the extension list has format {}; this ZestBay reads format 1", index.format));
    }
    Ok(index)
}

pub fn fetch_index(url: &str) -> Result<Index, String> {
    parse_index(&fetch(url, INDEX_LIMIT)?)
}

pub fn version_newer(candidate: &str, installed: &str) -> bool {
    let parts = |v: &str| -> Vec<(u64, String)> {
        v.trim_start_matches('v')
            .split(['.', '-', '+'])
            .map(|p| (p.parse::<u64>().unwrap_or(0), p.to_string()))
            .collect()
    };
    let (a, b) = (parts(candidate), parts(installed));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).cloned().unwrap_or((0, String::new()));
        let y = b.get(i).cloned().unwrap_or((0, String::new()));
        if x.0 != y.0 {
            return x.0 > y.0;
        }
        if x.1 != y.1 && x.1.parse::<u64>().is_err() && y.1.parse::<u64>().is_err() {
            return x.1 > y.1;
        }
    }
    false
}

pub fn safe_path(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    if path.is_empty() || path.len() > 200 || p.components().count() > 6 {
        return None;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(part) => {
                let s = part.to_str()?;
                if s.starts_with('.') || !s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
                    return None;
                }
                out.push(s);
            }
            _ => return None,
        }
    }
    Some(out)
}

pub fn check_entry(entry: &Entry) -> Result<(), String> {
    if !super::manifest::valid_id(&entry.id) {
        return Err(format!("\"{}\" is not a valid extension id", entry.id));
    }
    if entry.files.is_empty() || entry.files.len() > MAX_FILES {
        return Err(format!("{} lists {} files", entry.id, entry.files.len()));
    }
    if !entry.files.iter().any(|f| f.path == super::manifest::MANIFEST_FILE) {
        return Err(format!("{} has no {}", entry.id, super::manifest::MANIFEST_FILE));
    }
    let total: u64 = entry.files.iter().map(|f| f.size).sum();
    if total > TOTAL_LIMIT {
        return Err(format!("{} is larger than {} MB", entry.id, TOTAL_LIMIT >> 20));
    }
    for f in &entry.files {
        if safe_path(&f.path).is_none() {
            return Err(format!("{} has a file with an unsafe name: {}", entry.id, f.path));
        }
        if f.size > FILE_LIMIT || f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("{} lists {} without a valid size and checksum", entry.id, f.path));
        }
    }
    if let Some(why) = entry.unmet() {
        return Err(format!("{} {} {why}", entry.name, entry.version));
    }
    Ok(())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn join_url(base: &str, id: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    format!("{base}/{id}/{path}")
}

fn write_file(root: &Path, rel: &Path, bytes: &[u8], exec: bool) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let target = root.join(rel);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    std::fs::write(&target, bytes).map_err(|e| format!("could not write {}: {e}", target.display()))?;
    let mode = if exec { 0o755 } else { 0o644 };
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode))
        .map_err(|e| format!("could not set the permissions of {}: {e}", target.display()))
}

pub fn install(index: &Index, entry: &Entry, extensions_dir: &Path) -> Result<String, String> {
    check_entry(entry)?;
    std::fs::create_dir_all(extensions_dir).map_err(|e| format!("could not create {}: {e}", extensions_dir.display()))?;
    let staging = extensions_dir.join(format!(".download-{}", entry.id));
    let _ = std::fs::remove_dir_all(&staging);
    let result = (|| {
        for f in &entry.files {
            let rel = safe_path(&f.path).ok_or_else(|| format!("unsafe file name {}", f.path))?;
            let base = entry.base.as_deref().unwrap_or(&index.base);
            let bytes = fetch(&join_url(base, &entry.id, &f.path), FILE_LIMIT)?;
            if bytes.len() as u64 != f.size || sha256_hex(&bytes) != f.sha256.to_ascii_lowercase() {
                return Err(format!(
                    "{} did not match the list's checksum. The list may have just changed: refresh it and try again.",
                    f.path
                ));
            }
            write_file(&staging, &rel, &bytes, f.exec)?;
        }
        let manifest = super::manifest::read(&staging).map_err(|e| format!("{} can't run: {e}", entry.name))?;
        Ok(manifest.version)
    })();
    let version = match result {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    let target = extensions_dir.join(&entry.id);
    let old = extensions_dir.join(format!(".old-{}", entry.id));
    let _ = std::fs::remove_dir_all(&old);
    if target.exists() {
        std::fs::rename(&target, &old).map_err(|e| format!("could not replace {}: {e}", target.display()))?;
    }
    if let Err(e) = std::fs::rename(&staging, &target) {
        let _ = std::fs::rename(&old, &target);
        return Err(format!("could not install into {}: {e}", target.display()));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(version)
}

pub fn uninstall(extensions_dir: &Path, id: &str) -> Result<(), String> {
    if !super::manifest::valid_id(id) {
        return Err(format!("\"{id}\" is not a valid extension id"));
    }
    let target = extensions_dir.join(id);
    let meta = std::fs::symlink_metadata(&target).map_err(|_| format!("{id} is not installed"))?;
    if meta.file_type().is_symlink() {
        std::fs::remove_file(&target).map_err(|e| format!("could not remove {}: {e}", target.display()))
    } else {
        std::fs::remove_dir_all(&target).map_err(|e| format!("could not remove {}: {e}", target.display()))
    }
}

pub fn missing_programs(requires: &[String]) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::var_os("PATH").unwrap_or_default();
    requires
        .iter()
        .filter(|program| {
            !std::env::split_paths(&path).any(|dir| {
                std::fs::metadata(dir.join(program.as_str())).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zestbay-market-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn file(path: &str, bytes: &[u8]) -> FileEntry {
        FileEntry { path: path.into(), sha256: sha256_hex(bytes), size: bytes.len() as u64, exec: false }
    }

    fn published(root: &Path, id: &str, files: &[(&str, &[u8])]) -> Entry {
        for (path, bytes) in files {
            let target = root.join("repo").join(id).join(path);
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, bytes).unwrap();
        }
        Entry {
            id: id.into(),
            name: "Demo".into(),
            description: String::new(),
            version: "1.0.0".into(),
            author: String::new(),
            license: String::new(),
            homepage: String::new(),
            protocol: 1,
            zestbay: String::new(),
            permissions: Vec::new(),
            requires: Vec::new(),
            tags: Vec::new(),
            base: None,
            files: files.iter().map(|(p, b)| file(p, b)).collect(),
        }
    }

    const MANIFEST: &[u8] = br#"{"name":"Demo","version":"1.0.0","command":["./run"]}"#;

    #[test]
    fn versions_compare_by_number() {
        assert!(version_newer("1.10.0", "1.9.3"));
        assert!(version_newer("2", "1.9"));
        assert!(version_newer("1.0.1", "1.0"));
        assert!(!version_newer("1.0.0", "1.0.0"));
        assert!(!version_newer("1.0", "1.0.0"));
        assert!(!version_newer("0.9", "1.0"));
        assert!(version_newer("v1.2", "1.1"));
    }

    #[test]
    fn unsafe_paths_are_refused() {
        assert_eq!(safe_path("lib/util.py"), Some(PathBuf::from("lib/util.py")));
        assert!(safe_path("../x").is_none());
        assert!(safe_path("/etc/passwd").is_none());
        assert!(safe_path("a/./b").is_some_and(|p| p == Path::new("a/b")));
        assert!(safe_path(".hidden").is_none());
        assert!(safe_path("a b").is_none());
        assert!(safe_path("").is_none());
    }

    #[test]
    fn index_needs_format_one() {
        assert!(parse_index(br#"{"format":1,"base":"x","extensions":[]}"#).is_ok());
        assert!(parse_index(br#"{"format":2,"base":"x"}"#).is_err());
        assert!(parse_index(b"nope").is_err());
    }

    #[test]
    fn install_checks_files_and_replaces_an_old_copy() {
        let root = temp();
        let entry = published(&root, "demo", &[("extension.json", MANIFEST), ("lib/run.py", b"print(1)")]);
        let index = Index { format: 1, base: "https://example.invalid".into(), extensions: Vec::new() };
        let mut entry = entry;
        entry.base = Some(format!("file://{}/repo", root.display()));
        let dir = root.join("extensions");
        assert_eq!(install(&index, &entry, &dir).unwrap(), "1.0.0");
        assert_eq!(std::fs::read(dir.join("demo/lib/run.py")).unwrap(), b"print(1)");
        std::fs::write(dir.join("demo/stale.txt"), "x").unwrap();
        install(&index, &entry, &dir).unwrap();
        assert!(!dir.join("demo/stale.txt").exists());
        let names: Vec<String> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["demo"]);

        let mut tampered = entry.clone();
        tampered.files[1] = file("lib/run.py", b"print(2)");
        let err = install(&index, &tampered, &dir).unwrap_err();
        assert!(err.contains("checksum"));
        assert_eq!(std::fs::read(dir.join("demo/lib/run.py")).unwrap(), b"print(1)");
        assert!(!dir.join(".download-demo").exists());

        uninstall(&dir, "demo").unwrap();
        assert!(!dir.join("demo").exists());
        assert!(uninstall(&dir, "demo").is_err());
        assert!(uninstall(&dir, "../x").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn entries_are_checked_before_downloading() {
        let mut e = Entry {
            id: "x".into(),
            name: "X".into(),
            description: String::new(),
            version: String::new(),
            author: String::new(),
            license: String::new(),
            homepage: String::new(),
            protocol: 1,
            zestbay: String::new(),
            permissions: Vec::new(),
            requires: Vec::new(),
            tags: Vec::new(),
            base: None,
            files: vec![file("extension.json", MANIFEST)],
        };
        assert!(check_entry(&e).is_ok());
        e.files.push(file("../evil", b"x"));
        assert!(check_entry(&e).is_err());
        e.files.pop();
        e.protocol = 99;
        assert!(check_entry(&e).is_err());
        e.protocol = 1;
        e.files[0].path = "run.py".into();
        assert!(check_entry(&e).unwrap_err().contains("extension.json"));
    }

    #[test]
    fn missing_programs_are_found() {
        assert!(missing_programs(&["sh".into()]).is_empty());
        assert_eq!(missing_programs(&["zestbay-no-such-program".into()]), ["zestbay-no-such-program"]);
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn installs_from_the_published_list() {
        let index = fetch_index(INDEX_URL).unwrap();
        assert!(!index.extensions.is_empty());
        let root = temp();
        for entry in &index.extensions {
            install(&index, entry, &root).unwrap();
        }
        let installed = super::super::manifest::scan(&root);
        assert_eq!(installed.len(), index.extensions.len());
        assert!(installed.iter().all(|i| i.manifest.is_ok()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_https_and_files_are_fetched() {
        assert!(fetch("http://example.com/x", 10).unwrap_err().contains("https"));
        let root = temp();
        std::fs::write(root.join("big"), vec![0u8; 20]).unwrap();
        assert!(fetch(&format!("file://{}/big", root.display()), 10).unwrap_err().contains("larger"));
        assert_eq!(fetch(&format!("file://{}/big", root.display()), 20).unwrap().len(), 20);
        std::fs::remove_dir_all(root).unwrap();
    }
}
