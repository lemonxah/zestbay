use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::manifest::Installed;
use super::market::{self, Entry, Index};

const STALE_AFTER: Duration = Duration::from_secs(600);

enum Msg {
    Index(Result<Index, String>),
    Installed { id: String, result: Result<String, String>, index: Option<Index> },
}

pub struct Finished {
    pub id: String,
    pub ok: bool,
}

pub struct Catalog {
    source: String,
    index: Option<Index>,
    fetched_at: Option<Instant>,
    loading: bool,
    error: String,
    busy: Option<String>,
    last: Option<(String, bool, String)>,
    rx: Option<Receiver<Msg>>,
}

fn matches(entry: &Entry, words: &[String]) -> bool {
    let text = format!(
        "{} {} {} {} {}",
        entry.id,
        entry.name,
        entry.description,
        entry.author,
        entry.tags.join(" ")
    )
    .to_lowercase();
    words.iter().all(|w| text.contains(w.as_str()))
}

impl Catalog {
    pub fn new(source: String) -> Self {
        Self { source, index: None, fetched_at: None, loading: false, error: String::new(), busy: None, last: None, rx: None }
    }

    pub fn is_working(&self) -> bool {
        self.loading || self.busy.is_some()
    }

    fn channel(&mut self) -> mpsc::Sender<Msg> {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        tx
    }

    pub fn refresh(&mut self, force: bool) {
        if self.is_working() {
            return;
        }
        let fresh = self.fetched_at.is_some_and(|t| t.elapsed() < STALE_AFTER);
        if !force && fresh && self.index.is_some() {
            return;
        }
        self.loading = true;
        self.error.clear();
        let tx = self.channel();
        let url = self.source.clone();
        let spawned = std::thread::Builder::new()
            .name("ext-catalog".into())
            .spawn(move || {
                let _ = tx.send(Msg::Index(market::fetch_index(&url)));
            });
        if let Err(e) = spawned {
            self.loading = false;
            self.error = format!("could not start the download: {e}");
        }
    }

    pub fn install(&mut self, id: &str, extensions_dir: &Path) -> Result<(), String> {
        if let Some(busy) = &self.busy {
            return Err(format!("Already installing {busy}; try again when it's done."));
        }
        if self.loading {
            return Err("Still loading the extension list; try again in a moment.".into());
        }
        if !super::manifest::valid_id(id) {
            return Err(format!("\"{id}\" is not a valid extension id"));
        }
        self.busy = Some(id.to_string());
        let tx = self.channel();
        let index = self.index.clone();
        let dir: PathBuf = extensions_dir.to_path_buf();
        let wanted = id.to_string();
        let url = self.source.clone();
        let spawned = std::thread::Builder::new().name("ext-install".into()).spawn(move || {
            let fetched = match index {
                Some(i) => Ok(i),
                None => market::fetch_index(&url),
            };
            let (result, index) = match fetched {
                Err(e) => (Err(e), None),
                Ok(index) => {
                    let result = match index.find(&wanted) {
                        Some(entry) => market::install(&index, entry, &dir),
                        None => Err(format!("{wanted} is not in the extension list")),
                    };
                    (result, Some(index))
                }
            };
            let _ = tx.send(Msg::Installed { id: wanted, result, index });
        });
        if let Err(e) = spawned {
            self.busy = None;
            return Err(format!("could not start the download: {e}"));
        }
        Ok(())
    }

    pub fn poll(&mut self) -> (bool, Option<Finished>) {
        let msg = match self.rx.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(msg)) => msg,
            Some(Err(TryRecvError::Disconnected)) => {
                self.rx = None;
                let changed = self.is_working();
                self.loading = false;
                if let Some(id) = self.busy.take() {
                    self.last = Some((id.clone(), false, "the download stopped unexpectedly".into()));
                    return (true, Some(Finished { id, ok: false }));
                }
                return (changed, None);
            }
            _ => return (false, None),
        };
        self.rx = None;
        match msg {
            Msg::Index(result) => {
                self.loading = false;
                match result {
                    Ok(index) => {
                        self.index = Some(index);
                        self.fetched_at = Some(Instant::now());
                    }
                    Err(e) => self.error = e,
                }
                (true, None)
            }
            Msg::Installed { id, result, index } => {
                self.busy = None;
                if let Some(index) = index {
                    self.index = Some(index);
                    self.fetched_at.get_or_insert_with(Instant::now);
                }
                let ok = result.is_ok();
                let message = match result {
                    Ok(version) if version.is_empty() => "installed".to_string(),
                    Ok(version) => format!("installed version {version}"),
                    Err(e) => e,
                };
                self.last = Some((id.clone(), ok, message));
                (true, Some(Finished { id, ok }))
            }
        }
    }

    fn newer_entry(&self, installed: &Installed) -> Option<&Entry> {
        let entry = self.index.as_ref()?.find(&installed.id)?;
        let have = installed.manifest.as_ref().ok().map(|m| m.version.as_str()).unwrap_or("");
        market::version_newer(&entry.version, have).then_some(entry)
    }

    pub fn update_for(&self, installed: &Installed) -> Option<String> {
        self.newer_entry(installed).filter(|e| e.unmet().is_none()).map(|e| e.version.clone())
    }

    pub fn held_update(&self, installed: &Installed) -> Option<String> {
        let entry = self.newer_entry(installed)?;
        entry.unmet().map(|why| format!("Version {} {why}", entry.version))
    }

    pub fn json(&self, query: Option<&str>, installed: &[Installed], enabled: &std::collections::BTreeSet<String>) -> Value {
        let state = if self.loading {
            "loading"
        } else if self.index.is_some() {
            "ready"
        } else if !self.error.is_empty() {
            "failed"
        } else {
            "empty"
        };
        let words: Vec<String> =
            query.unwrap_or("").split_whitespace().map(|w| w.to_lowercase()).collect();
        let entries: Vec<Value> = self
            .index
            .iter()
            .flat_map(|i| i.extensions.iter())
            .filter(|e| matches(e, &words))
            .map(|e| {
                let local = installed.iter().find(|i| i.id == e.id);
                let have = local.and_then(|i| i.manifest.as_ref().ok()).map(|m| m.version.clone());
                let unmet = e.unmet();
                let update = unmet.is_none() && have.as_deref().is_some_and(|v| market::version_newer(&e.version, v));
                json!({
                    "id": e.id,
                    "name": e.name,
                    "description": e.description,
                    "version": e.version,
                    "author": e.author,
                    "license": e.license,
                    "homepage": e.homepage,
                    "tags": e.tags,
                    "control": e.permissions.iter().any(|p| p == "control"),
                    "requires": e.requires,
                    "missing": market::missing_programs(&e.requires),
                    "compatible": unmet.is_none(),
                    "zestbay": e.zestbay,
                    "unmet": unmet.unwrap_or_default(),
                    "installed": local.is_some(),
                    "installedVersion": have,
                    "update": update,
                    "enabled": enabled.contains(&e.id),
                    "size": e.files.iter().map(|f| f.size).sum::<u64>(),
                })
            })
            .collect();
        json!({
            "state": state,
            "error": self.error,
            "source": self.source,
            "busy": self.busy,
            "last": self.last.as_ref().map(|(id, ok, message)| json!({ "id": id, "ok": ok, "message": message })),
            "entries": entries,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn publish(root: &Path) -> String {
        let manifest = br#"{"name":"Demo","version":"1.2.0","command":["./run"],"requires":["sh"]}"#;
        let dir = root.join("repo").join("demo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("extension.json"), manifest).unwrap();
        let index = json!({
            "format": 1,
            "base": format!("file://{}/repo", root.display()),
            "extensions": [{
                "id": "demo",
                "name": "Demo",
                "description": "Shows things",
                "version": "1.2.0",
                "tags": ["tray"],
                "requires": ["sh"],
                "files": [{"path": "extension.json", "sha256": market::sha256_hex(manifest), "size": manifest.len()}]
            }]
        });
        let path = root.join("index.json");
        std::fs::write(&path, index.to_string()).unwrap();
        format!("file://{}", path.display())
    }

    fn wait(c: &mut Catalog) -> Option<Finished> {
        for _ in 0..500 {
            let (changed, done) = c.poll();
            if done.is_some() {
                return done;
            }
            if changed && !c.is_working() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the catalog never finished");
    }

    #[test]
    fn loads_the_list_installs_and_reports() {
        let root = std::env::temp_dir().join(format!("zestbay-catalog-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let url = publish(&root);
        let mut c = Catalog::new(url);
        assert_eq!(c.json(None, &[], &Default::default())["state"], "empty");
        c.refresh(false);
        assert_eq!(c.json(None, &[], &Default::default())["state"], "loading");
        assert!(wait(&mut c).is_none());
        let listed = c.json(Some("TRAY"), &[], &Default::default());
        assert_eq!(listed["state"], "ready");
        assert_eq!(listed["entries"][0]["id"], "demo");
        assert_eq!(listed["entries"][0]["missing"], json!([]));
        assert_eq!(c.json(Some("nothing-like-it"), &[], &Default::default())["entries"], json!([]));

        let dir = root.join("extensions");
        c.install("demo", &dir).unwrap();
        assert!(c.install("demo", &dir).is_err());
        let done = wait(&mut c).unwrap();
        assert!(done.ok);
        let installed = super::super::manifest::scan(&dir);
        assert_eq!(installed.len(), 1);
        assert!(c.update_for(&installed[0]).is_none());
        let listed = c.json(None, &installed, &Default::default());
        assert_eq!(listed["entries"][0]["installedVersion"], "1.2.0");
        assert_eq!(listed["last"]["message"], "installed version 1.2.0");

        let newer = |wanted: &str| {
            let mut index = c.index.clone().unwrap();
            index.extensions[0].version = "1.3.0".into();
            index.extensions[0].zestbay = wanted.into();
            let mut other = Catalog::new(String::new());
            other.index = Some(index);
            other
        };
        let fits = newer("1.0");
        assert_eq!(fits.update_for(&installed[0]).as_deref(), Some("1.3.0"));
        assert!(fits.held_update(&installed[0]).is_none());
        let held = newer("999.0");
        assert!(held.update_for(&installed[0]).is_none());
        assert!(held.held_update(&installed[0]).unwrap().starts_with("Version 1.3.0 needs ZestBay 999.0 or newer"));
        let listed = held.json(None, &installed, &Default::default());
        assert_eq!((&listed["entries"][0]["compatible"], &listed["entries"][0]["update"]), (&json!(false), &json!(false)));
        let index = held.index.as_ref().unwrap();
        assert!(market::install(index, &index.extensions[0], &dir).unwrap_err().contains("needs ZestBay 999.0"));
        assert_eq!(super::super::manifest::scan(&dir)[0].manifest.as_ref().unwrap().version, "1.2.0");

        c.install("ghost", &dir).unwrap();
        let done = wait(&mut c).unwrap();
        assert!(!done.ok);
        assert!(c.json(None, &installed, &Default::default())["last"]["message"].as_str().unwrap().contains("not in"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
