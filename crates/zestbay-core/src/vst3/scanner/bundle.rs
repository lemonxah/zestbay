use super::*;

const ARCH_DIRS: &[&str] = &["x86_64-linux", "aarch64-linux", "i386-linux", "armv7l-linux"];

fn arch_dir_for(arch: &str) -> String {
    match arch {
        "x86" => "i386-linux".to_string(),
        "arm" => "armv7l-linux".to_string(),
        other => format!("{other}-linux"),
    }
}

fn arch_dir_candidates() -> Vec<String> {
    let native = arch_dir_for(std::env::consts::ARCH);
    let mut dirs = vec![native.clone()];
    dirs.extend(ARCH_DIRS.iter().filter(|d| **d != native).map(|d| d.to_string()));
    dirs
}

pub fn find_bundle_binary(bundle_path: &Path) -> Option<PathBuf> {
    for arch in arch_dir_candidates() {
        let contents_dir = bundle_path.join("Contents").join(arch);
        if contents_dir.is_dir()
            && let Ok(entries) = std::fs::read_dir(&contents_dir)
        {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().is_some_and(|e| e == "so") {
                    return Some(p);
                }
            }
        }
    }

    if let Ok(entries) = std::fs::read_dir(bundle_path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().is_some_and(|e| e == "so") {
                return Some(p);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_bundle_binary_nonexistent_path() {
        let result = find_bundle_binary(std::path::Path::new("/nonexistent/plugin.vst3"));
        assert!(result.is_none());
    }

    #[test]
    fn find_bundle_binary_standard_layout() {
        let tmp = std::env::temp_dir().join("test_plugin.vst3");
        let arch_dir = tmp.join("Contents").join(arch_dir_for(std::env::consts::ARCH));
        std::fs::create_dir_all(&arch_dir).unwrap();
        let so_path = arch_dir.join("test_plugin.so");
        std::fs::write(&so_path, b"fake").unwrap();

        let result = find_bundle_binary(&tmp);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), so_path);

        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn arch_dir_names() {
        assert_eq!(arch_dir_for("x86_64"), "x86_64-linux");
        assert_eq!(arch_dir_for("aarch64"), "aarch64-linux");
        assert_eq!(arch_dir_for("x86"), "i386-linux");
        assert_eq!(arch_dir_for("arm"), "armv7l-linux");
        let c = arch_dir_candidates();
        assert_eq!(c[0], arch_dir_for(std::env::consts::ARCH));
        for d in ARCH_DIRS {
            assert_eq!(c.iter().filter(|x| x == d).count(), 1);
        }
    }

    #[test]
    fn find_bundle_binary_prefers_host_arch() {
        let tmp = std::env::temp_dir().join("test_multiarch.vst3");
        let _ = std::fs::remove_dir_all(&tmp);
        let native = arch_dir_for(std::env::consts::ARCH);
        let mut expected = None;
        for arch in ARCH_DIRS.iter().map(|s| s.to_string()).chain([native.clone()]) {
            let dir = tmp.join("Contents").join(&arch);
            std::fs::create_dir_all(&dir).unwrap();
            let so = dir.join("multi.so");
            std::fs::write(&so, b"fake").unwrap();
            if arch == native {
                expected = Some(so);
            }
        }
        assert_eq!(find_bundle_binary(&tmp), expected);
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn find_bundle_binary_fallback_root() {
        let tmp = std::env::temp_dir().join("test_fallback.vst3");
        std::fs::create_dir_all(&tmp).unwrap();
        let so_path = tmp.join("fallback.so");
        std::fs::write(&so_path, b"fake").unwrap();

        let result = find_bundle_binary(&tmp);
        assert!(result.is_some());
        assert_eq!(result.unwrap(), so_path);

        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn find_bundle_binary_no_so_file() {
        let tmp = std::env::temp_dir().join("test_no_so.vst3");
        let arch_dir = tmp.join("Contents").join(arch_dir_for(std::env::consts::ARCH));
        std::fs::create_dir_all(&arch_dir).unwrap();
        std::fs::write(arch_dir.join("readme.txt"), b"not a plugin").unwrap();

        let result = find_bundle_binary(&tmp);
        assert!(result.is_none());

        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
