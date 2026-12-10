use super::*;

fn one_of_each_other_format(sandbox: &Sandbox) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (format, _, _, source) in FORMATS {
        if !Path::new(source).exists() {
            eprintln!("{format} is not tested: {source} is not installed");
            continue;
        }
        let catalog = |s: &Sandbox| {
            s.try_call(Request::Catalog {
                query: None,
                format: Some(format.to_string()),
            })
            .ok()
            .and_then(|reply| reply["plugins"].as_array().and_then(|rows| rows.first().cloned()))
        };
        sandbox.wait(&format!("the {format} plugin to be found"), STARTUP, |s| {
            catalog(s).is_some()
        });
        let uri = catalog(sandbox).unwrap()["uri"].as_str().unwrap().to_string();
        let added = sandbox.call(Request::PluginAdd {
            query: uri,
            format: Some(format.to_string()),
        });
        let name = added["name"].as_str().unwrap().to_string();
        sandbox.wait(&format!("{name} ({format}) to run"), STARTUP, |s| s.up(&name));
        names.push(name);
    }
    names
}

fn takes_changes(sandbox: &Sandbox, name: &str) {
    sandbox.wait(&format!("{name} to process audio"), SETTLE, |s| {
        s.node_state(name) == "running"
    });
    eprintln!("{name} is processing audio");
    let params = sandbox.call(Request::Params {
        plugin: name.to_string(),
    });
    let param = params["params"][0].clone();
    let symbol = param["index"].to_string();
    for step in 0..40 {
        let value = if step % 2 == 0 { &param["max"] } else { &param["min"] };
        sandbox.call(Request::Param {
            plugin: name.to_string(),
            param: symbol.clone(),
            value: Some(value.to_string()),
        });
    }
    for action in [PluginAction::Bypass, PluginAction::Unbypass] {
        sandbox.call(Request::PluginState {
            plugin: name.to_string(),
            action,
        });
    }
}

#[test]
#[ignore = "starts a private PipeWire and real plugin hosts: run with `just test-live`"]
fn every_plugin_format_runs_takes_changes_and_comes_back() {
    let mut sandbox = Sandbox::start("formats", "silent");
    let mut names = one_of_each_other_format(&sandbox);
    assert!(!names.is_empty(), "no plugin of another format is installed");
    sandbox.call(Request::PluginAdd {
        query: UTILITY.to_string(),
        format: None,
    });
    sandbox.wait("the LV2 plugin to run", STARTUP, |s| s.up(FIRST));
    names.push(FIRST.to_string());
    for pair in names.windows(2) {
        sandbox.call(Request::Connect {
            output: sandbox.node_id(&pair[0]).unwrap().to_string(),
            input: sandbox.node_id(&pair[1]).unwrap().to_string(),
        });
    }
    for name in &names {
        takes_changes(&sandbox, name);
    }
    sandbox.stays("every plugin keeps running", Duration::from_secs(5), |s| {
        names.iter().all(|name| s.up(name) && s.node_state(name) == "running")
    });
    sandbox.stop_app();
    sandbox.start_app();
    sandbox.wait("every plugin to come back after a restart", STARTUP, |s| {
        names.iter().all(|name| s.up(name))
    });
    sandbox.wait("every plugin to process audio again", SETTLE, |s| {
        names.iter().all(|name| s.node_state(name) == "running")
    });
    for name in &names {
        sandbox.call(Request::PluginRemove {
            plugin: name.clone(),
        });
    }
    sandbox.wait("every plugin to be removed", SETTLE, |s| {
        s.plugins().is_empty() && names.iter().all(|name| !s.node_names().contains(name))
    });
}
