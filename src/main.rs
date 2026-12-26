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
                "label": format!(" {}  {}   {}", e.key, e.label, e.hint),
                "value": i.to_string()
            })
        })
        .collect();
    let dialog = build_dialog(options);

    let (status, out) = run_ratl_with_fallback(&dialog)?;
    if !status.success() {
        if !out.trim().is_empty() {
            eprintln!("{out}");
        }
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
    let Some(idx) = idx else {
        return Ok(());
    };
    let Some(entry) = entries.get(idx) else {
        return Ok(());
    };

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

fn build_dialog(options: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "title": " pick ",
        "width": 48,
        "min_width": 36,
        "max_width": 70,
        "padding": 1,
        "gap": 0,
        "buttons_align": "center",
        "enter_submits": true,
        "theme": {
            "background": "#10120f",
            "foreground": "#96a58a",
            "label": "#96a58a",
            "muted": "#8c9484",
            "border": "#6aa84f",
            "title": "#6aa84f",
            "accent": "#6aa84f",
            "focus_foreground": "#10120f",
            "focus_background": "#6aa84f",
            "input_foreground": "#d7dfd0",
            "input_background": "#181a16",
            "danger": "#d97777",
            "error": "#d97777"
        },
        "symbols": {
            "radio_selected": "▶",
            "radio_unselected": " ",
            "select_selected": "▶",
            "select_unselected": " ",
            "scroll_up": "▲",
            "scroll_down": "▼"
        },
        "children": [
            {"type":"box","title":" search ","border":"rounded","padding":0,"gap":0,
             "style":{"fg":"#6aa84f","bg":"#181a16"},
             "children":[
                {"type":"text","id":"query","filter":"pick","filter_mode":"contains",
                 "placeholder":"type to filter","style":{"fg":"#d7dfd0","bg":"#181a16"}}
             ]},
            {"type":"box","id":"list","border":"none","padding":0,"gap":0,
             "style":{"fg":"#96a58a","bg":"#181a16"},
             "children":[
                {"type":"radio","id":"pick","selected":0,"activation":"immediate",
                 "options":options,"style":{"fg":"#96a58a","bg":"#181a16"}}
             ]},
            {"type":"label","text":"↑↓ move   enter run   esc quit","style":{"fg":"#8c9484"}}
        ],
        "buttons": []
    })
}

/// Older ratl releases do not understand `text.filter` (1.3.0) or `search`
/// (1.2.0); degrade to the closest supported filtering mode before giving up.
fn run_ratl_with_fallback(
    dialog: &serde_json::Value,
) -> io::Result<(std::process::ExitStatus, String)> {
    let (status, out) = run_ratl(dialog)?;
    if status.success() || !out.contains("unknown field") {
        return Ok((status, out));
    }
    for searchable in [true, false] {
        let mut fallback = dialog.clone();
        let Some(children) = fallback
            .get_mut("children")
            .and_then(|value| value.as_array_mut())
        else {
            break;
        };
        for child in children.iter_mut() {
            let id = child.get("id").and_then(|value| value.as_str());
            if id == Some("list") && searchable {
                child["search"] = serde_json::json!("contains");
            }
            let Some(inputs) = child
                .get_mut("children")
                .and_then(|value| value.as_array_mut())
            else {
                continue;
            };
            for input in inputs {
                if input.get("id").and_then(|value| value.as_str()) == Some("query") {
                    if let Some(object) = input.as_object_mut() {
                        object.remove("filter");
                        object.remove("filter_mode");
                    }
                }
            }
        }
        let (status, out) = run_ratl(&fallback)?;
        if status.success() || !out.contains("unknown field") {
            return Ok((status, out));
        }
    }
    Ok((status, out))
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
    if captured.is_empty() {
        Ok(None)
    } else {
        Ok(Some(captured.to_string()))
    }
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
    if out.trim().is_empty() {
        out = err;
    } else if !err.trim().is_empty() {
        out.push_str(&err);
    }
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
