use super::*;

const TEST_BUNDLES: [(&str, &[&str]); 3] = [
    ("late", &["manifest.ttl", "late.ttl"]),
    ("slow", &["manifest.ttl", "slow.ttl"]),
    ("probe", &["manifest.ttl", "probe.ttl"]),
];

fn test_plugins() -> PathBuf {
    static BUILD: std::sync::Once = std::sync::Once::new();
    let dir = Path::new(env!("CARGO_BIN_EXE_zbctl")).with_file_name("live-test-plugins");
    BUILD.call_once(|| {
        let flags = Command::new("pkg-config")
            .args(["--cflags", "lv2"])
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default();
        for (name, data) in TEST_BUNDLES {
            let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/live/plugins").join(name);
            let bundle = dir.join(format!("{name}.lv2"));
            fs::create_dir_all(&bundle).unwrap();
            for file in data {
                fs::copy(source.join(file), bundle.join(file)).unwrap();
            }
            let status = Command::new("cc")
                .args(["-shared", "-fPIC", "-O2", "-o"])
                .arg(bundle.join(format!("{name}.so")))
                .arg(source.join(format!("{name}.c")))
                .args(flags.split_whitespace())
                .arg("-lm")
                .status()
                .expect("a C compiler is needed to build the test plugins");
            assert!(status.success(), "the {name} test plugin did not compile");
        }
    });
    dir
}

pub(super) fn lv2_path() -> std::ffi::OsString {
    std::env::join_paths([repo().join("zestins/build"), test_plugins()]).unwrap()
}

pub(super) fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(super) fn app_binary() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_zbctl")).with_file_name("zestbay")
}
