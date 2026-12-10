use super::*;
use probe::*;
use serde_json::json;

const LOAD: Duration = Duration::from_secs(40);
const GONE: Duration = Duration::from_secs(15);

fn part_probes(sandbox: &Sandbox) {
    if let (Some(source), Some(check)) = (sandbox.node_id(SOURCE_NAME), sandbox.node_id(CHECK_NAME)) {
        let _ = sandbox.try_call(Request::Disconnect {
            from: source.to_string(),
            to: Some(check.to_string()),
        });
    }
}

fn try_plugin(sandbox: &Sandbox, row: &Value) -> Result<String, String> {
    part_probes(sandbox);
    let uri = row["uri"].as_str().unwrap_or_default();
    let format = row["format"].as_str().unwrap_or_default();
    let added = sandbox
        .try_call(Request::PluginAdd {
            query: uri.to_string(),
            format: Some(format.to_string()),
        })
        .map_err(|error| format!("could not be added: {error}"))?;
    let name = added["name"].as_str().unwrap_or_default().to_string();
    let outcome = exercise(sandbox, &name);
    let _ = sandbox.try_call(Request::PluginRemove { plugin: name.clone() });
    let started = Instant::now();
    while sandbox.plugin(&name).is_some() || sandbox.node_names().contains(&name) {
        if started.elapsed() > GONE {
            return Err(match outcome {
                Ok(_) => "could not be removed".to_string(),
                Err(error) => format!("{error}, and it could not be removed"),
            });
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    outcome
}

fn exercise(sandbox: &Sandbox, name: &str) -> Result<String, String> {
    let ready = ready_after(sandbox, name)?;
    let pid = sandbox.host_pid(name);
    let mut tone = "no audio through it";
    if put_between_probes(sandbox, name) {
        tone = tone_through(sandbox, name)?;
    }
    move_first_parameter(sandbox, name)?;
    bypass_and_back(sandbox, name)?;
    std::thread::sleep(Duration::from_millis(500));
    if !sandbox.up(name) {
        return Err(format!("stopped while in use ({})", sandbox.state(name)));
    }
    if sandbox.host_pid(name) != pid {
        return Err("crashed and was restarted while in use".to_string());
    }
    let overruns = sandbox.overruns(name);
    Ok(format!(
        "{tone}, ready within {ready:.1} s{}",
        if overruns > 0 { format!(", {overruns} slow cycles") } else { String::new() }
    ))
}

fn ready_after(sandbox: &Sandbox, name: &str) -> Result<f64, String> {
    let started = Instant::now();
    while !sandbox.up(name) {
        let state = sandbox.state(name);
        if state == "not loaded" {
            let log = sandbox.log();
            let reason = log
                .lines()
                .rev()
                .find(|line| line.contains("error:") || line.contains("ERROR"))
                .map(|line| line.rsplit_once("] ").map_or(line, |(_, text)| text))
                .unwrap_or("no reason logged");
            return Err(format!("could not be loaded: {}", &reason[..reason.len().min(160)]));
        }
        if state == "stopped" || state.is_empty() {
            return Err("did not start".to_string());
        }
        if started.elapsed() > LOAD {
            return Err(format!("still {state} after {}s", LOAD.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Ok(started.elapsed().as_secs_f64())
}

fn put_between_probes(sandbox: &Sandbox, name: &str) -> bool {
    let node = sandbox.node_id(name).unwrap_or_default().to_string();
    let node_of = |probe: &str| sandbox.node_id(probe).unwrap_or_default().to_string();
    let fed = sandbox
        .try_call(Request::Connect {
            output: node_of(SOURCE_NAME),
            input: node.clone(),
        })
        .is_ok();
    let heard = sandbox
        .try_call(Request::Connect {
            output: node.clone(),
            input: node_of(CHECK_NAME),
        })
        .is_ok();
    fed || heard
}

fn tone_through(sandbox: &Sandbox, name: &str) -> Result<&'static str, String> {
    let waiting = Instant::now();
    while sandbox.node_state(name) != "running" {
        if waiting.elapsed() > Duration::from_secs(10) {
            return Err("its node never ran".to_string());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    std::thread::sleep(Duration::from_millis(600));
    let before = sandbox.report(CHECK_NAME).unwrap_or_default();
    std::thread::sleep(Duration::from_millis(1000));
    let after = sandbox.report(CHECK_NAME).unwrap_or_default();
    let frames = (after.frames - before.frames) * CHANNELS;
    Ok(if frames == 0 {
        "no audio through it"
    } else if (after.good - before.good) * 2 > frames {
        "passes the tone"
    } else if (after.silent - before.silent) * 2 > frames {
        "silent"
    } else {
        "changes the tone"
    })
}

fn move_first_parameter(sandbox: &Sandbox, name: &str) -> Result<(), String> {
    let params = sandbox
        .try_call(Request::Params {
            plugin: name.to_string(),
        })
        .map_err(|error| format!("its parameters could not be read: {error}"))?;
    if let Some(first) = params["params"].as_array().and_then(|list| list.first()) {
        for value in [&first["max"], &first["min"], &first["max"], &first["default"]] {
            if !value.is_number() {
                continue;
            }
            sandbox
                .try_call(Request::Param {
                    plugin: name.to_string(),
                    param: first["index"].to_string(),
                    value: Some(value.to_string()),
                })
                .map_err(|error| format!("a parameter could not be set: {error}"))?;
        }
    }
    Ok(())
}

fn bypass_and_back(sandbox: &Sandbox, name: &str) -> Result<(), String> {
    for action in [PluginAction::Bypass, PluginAction::Unbypass] {
        sandbox
            .try_call(Request::PluginState {
                plugin: name.to_string(),
                action,
            })
            .map_err(|error| format!("bypass failed: {error}"))?;
    }
    Ok(())
}

fn chosen_rows(sandbox: &Sandbox, filter: &str, limit: usize) -> Vec<Value> {
    let catalog = sandbox.call(Request::Catalog { query: None, format: None });
    catalog["plugins"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|row| !row["uri"].as_str().unwrap_or_default().starts_with("urn:zestbay:test:"))
        .filter(|row| {
            filter.is_empty()
                || ["name", "uri", "format"]
                    .iter()
                    .any(|field| row[field].as_str().unwrap_or_default().to_lowercase().contains(filter))
        })
        .take(limit)
        .collect()
}

fn label(row: &Value) -> String {
    format!(
        "{:<6} {}",
        row["format"].as_str().unwrap_or_default(),
        row["name"].as_str().unwrap_or_default()
    )
}

fn tested(sandbox: &Sandbox, row: &Value, label: &str) -> Result<String, String> {
    let outcome = if row["compatible"] == false {
        Ok("not supported, skipped".to_string())
    } else {
        try_plugin(sandbox, row)
    };
    if sandbox.try_call(Request::Ping).is_err() {
        sandbox.fail(&format!("ZestBay stopped answering while testing {label}"));
    }
    if !(sandbox.up(SOURCE_NAME) && sandbox.up(CHECK_NAME)) {
        sandbox.fail(&format!("the probe plugins stopped while testing {label}"));
    }
    outcome
}

fn save(results: &[Value]) -> PathBuf {
    let dir = Path::new(env!("CARGO_BIN_EXE_zbctl")).with_file_name("live-sweep");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("latest.json"), serde_json::to_string_pretty(&json!(results)).unwrap()).unwrap();
    dir
}

#[test]
#[ignore = "loads every installed plugin in turn: use `just test-plugins`"]
fn sweep() {
    let filter = std::env::var("ZESTBAY_SWEEP_FILTER").unwrap_or_default().to_lowercase();
    let limit: usize = std::env::var("ZESTBAY_SWEEP_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(usize::MAX);
    let sandbox = Sandbox::open("sweep", "silent", true);
    sandbox.probe_chain(&[]);
    sandbox.locked(CHECK_NAME);
    let rows = chosen_rows(&sandbox, &filter, limit);
    eprintln!("sweep: {} plugins", rows.len());
    let mut results = Vec::new();
    let mut failed = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        let label = label(row);
        let outcome = tested(&sandbox, row, &label);
        eprintln!(
            "sweep {:>4}/{} {} {label}: {}",
            index + 1,
            rows.len(),
            if outcome.is_ok() { "ok  " } else { "FAIL" },
            outcome.clone().unwrap_or_else(|error| error)
        );
        if let Err(error) = &outcome {
            failed.push(format!("{label}: {error}"));
        }
        results.push(json!({
            "format": row["format"],
            "name": row["name"],
            "uri": row["uri"],
            "ok": outcome.is_ok(),
            "detail": outcome.unwrap_or_else(|error| error),
        }));
    }
    let dir = save(&results);
    eprintln!(
        "\nsweep: {} of {} plugins passed; results in {}",
        results.len() - failed.len(),
        results.len(),
        dir.join("latest.json").display()
    );
    for line in &failed {
        eprintln!("  FAILED {line}");
    }
    let leftovers: Vec<String> = sandbox
        .plugins()
        .iter()
        .filter_map(|p| p["name"].as_str().map(String::from))
        .filter(|name| name != SOURCE_NAME && name != CHECK_NAME)
        .collect();
    assert!(leftovers.is_empty(), "plugins were left loaded: {leftovers:?}");
}
