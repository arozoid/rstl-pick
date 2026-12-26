mod config;
mod path;

use std::io::{self, Read, Write};
use std::process::{Command, Stdio};


fn main() -> io::Result<()> {
    path::extend_process_path();
    let config_arg = match config::config_arg() {
        Ok(arg) => arg,
        Err(msg) => {
            eprintln!("rstl-pick: {msg}");
            std::process::exit(2);
        }
    };
    let path = config::config_path(config_arg);
    let menu = if path.exists() {
        let source = std::fs::read_to_string(&path).map_err(|e| {
            io::Error::new(e.kind(), format!("cannot read {}: {e}", path.display()))
        })?;
        match config::parse(&source) {
            Ok(menu) => menu,
            Err(msg) => {
                eprintln!("rstl-pick: {msg}");
                std::process::exit(2);
            }
        }
    } else {
        match config::ensure_default(&path) {
            Ok(menu) => {
                eprintln!("rstl-pick: wrote default config to {}", path.display());
                menu
            }
            Err(msg) => {
                eprintln!("rstl-pick: {msg}");
                std::process::exit(2);
            }
        }
    };

    let entries: Vec<_> = menu.entries.into_iter().filter(|e| e.available()).collect();
    if entries.is_empty() {
        return Ok(());
    }

    let options: Vec<serde_json::Value> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            serde_json::json!({
                "label": format!("{}  [{}]  {}", e.label, e.key, e.hint),
                "value": i.to_string()
            })
        })
        .collect();
    let mut dialog = serde_json::json!({
        "title": "pick",
        "width": "72%",
        "min_width": 48,
        "max_width": 110,
        "padding": 1,
        "gap": 0,
        "buttons_align": "right",
        "enter_submits": true,
        "initial_focus": "pick",
        "children": [
            {"type":"label","text":"type to filter, arrows to move, enter to run","style":{"dim":true}},
            {"type":"select","id":"pick","label":"apps","search":"contains","selected":0,"options":options}
        ],
        "buttons": [
            {"label":"Quit","action":"cancel"},
            {"label":"Run","id":"ok","action":"submit","kind":"primary"}
        ]
    });

    let (status, out) = run_ratl(&dialog)?;
    let (status, out) = if !status.success() && out.contains("unknown field `search`") {
        // Compatibility with ratl < 1.2.0
        if let Some(sel) = dialog.get_mut("children").and_then(|c| c.as_array_mut()).and_then(|a| a.get_mut(1)).and_then(|v| v.as_object_mut()) {
            sel.remove("search");
        }
        run_ratl(&dialog)?
    } else {
        (status, out)
    };
    if !status.success() {
        if !out.trim().is_empty() { eprintln!("{out}"); }
        return Ok(());
    }
    let v: serde_json::Value = match serde_json::from_str(out.trim()) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };
    if v.get("action").and_then(|x| x.as_str()) != Some("submit") {
        return Ok(());
    }
    let idx = v
        .get("values")
        .and_then(|x| x.get("pick"))
        .and_then(|x| x.as_str())
        .and_then(|x| x.parse::<usize>().ok());
    let Some(idx) = idx else { return Ok(()); };
    let Some(entry) = entries.get(idx) else { return Ok(()); };

    if entry.clip_stdout {
        if let Some(captured) = run_capture(&entry.command)? {
            match set_clipboard(&captured) {
                Ok(true) => eprintln!("selection copied to clipboard"),
                _ => eprintln!("no clipboard tool found (wl-copy/xclip/xsel)"),
            }
        }
    } else {
        let _ = Command::new("sh").arg("-c").arg(&entry.command).status();
    }
    Ok(())
}

fn run_capture(command: &str) -> io::Result<Option<String>> {
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_string(&mut out);
    }
    let _ = child.wait();
    let captured = out.trim();
    if captured.is_empty() { Ok(None) } else { Ok(Some(captured.to_string())) }
}

fn run_ratl(dialog: &serde_json::Value) -> io::Result<(std::process::ExitStatus, String)> {
    let mut child = Command::new("ratl")
        .arg("--json")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(dialog.to_string().as_bytes())?;
    }
    let mut out = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        stdout.read_to_string(&mut out)?;
    }
    let mut err = String::new();
    if let Some(mut stderr) = child.stderr.take() {
        stderr.read_to_string(&mut err)?;
    }
    let status = child.wait()?;
    if out.trim().is_empty() { out = err; } else if !err.trim().is_empty() { out.push_str(&err); }
    Ok((status, out))
}

fn set_clipboard(text: &str) -> io::Result<bool> {
    const TOOLS: [(&str, &[&str]); 3] = [
        ("wl-copy", &[]),
        ("xclip", &["-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--input"]),
    ];
    for (tool, args) in TOOLS {
        let mut child = match Command::new(tool)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        match child.wait() {
            Ok(status) if status.success() => return Ok(true),
            _ => continue,
        }
    }
    Ok(false)
}
