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

    let border = menu.border;
    let theme = menu.theme;
    let entries: Vec<_> = menu.entries.into_iter().filter(|e| e.available()).collect();
    if entries.is_empty() {
        return Ok(());
    }

    let options = build_options(&entries, &theme, ratl_supports_markup());
    let hotkeys = build_hotkeys(&entries);
    let mut dialog = build_dialog(options, hotkeys, border, &theme);

    loop {
        let (status, out) = run_ratl_with_fallback(&dialog)?;
        let parsed = serde_json::from_str::<serde_json::Value>(out.trim()).ok();
        if !status.success() {
            if parsed.is_none() && !out.trim().is_empty() {
                eprintln!("{out}");
            }
            return Ok(());
        }
        let Some(v) = parsed else {
            return Ok(());
        };
        let Some(idx) = resolve_choice(&entries, &v) else {
            return Ok(());
        };
        let Some(entry) = entries.get(idx) else {
            return Ok(());
        };
        launch_entry(entry)?;
        set_selected(&mut dialog, idx);
    }
}

fn resolve_choice(entries: &[config::MenuEntry], outcome: &serde_json::Value) -> Option<usize> {
    if let Some(hotkey) = outcome.get("hotkey").and_then(|x| x.as_str()) {
        return entries
            .iter()
            .position(|entry| entry.key.to_string() == hotkey);
    }
    if outcome.get("action").and_then(|x| x.as_str()) != Some("submit") {
        return None;
    }
    let idx = outcome
        .get("values")
        .and_then(|x| x.get("pick"))
        .and_then(|x| x.as_str())
        .and_then(|x| x.parse::<usize>().ok())?;
    (idx < entries.len()).then_some(idx)
}

fn set_selected(dialog: &mut serde_json::Value, selected: usize) {
    let Some(children) = dialog.get_mut("children").and_then(|v| v.as_array_mut()) else {
        return;
    };
    for child in children {
        if child.get("id").and_then(|v| v.as_str()) != Some("list") {
            continue;
        }
        let Some(items) = child.get_mut("children").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for item in items {
            if item.get("id").and_then(|v| v.as_str()) == Some("pick") {
                if let Some(object) = item.as_object_mut() {
                    object.insert("selected".into(), serde_json::json!(selected));
                }
            }
        }
    }
}

fn launch_entry(entry: &config::MenuEntry) -> io::Result<()> {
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

/// Every configured entry key is a shortcut that exits ratl and reports the
/// hotkey, just like the original picker's key-launch behavior. `q` quits.
fn build_hotkeys(entries: &[config::MenuEntry]) -> Vec<serde_json::Value> {
    let mut hotkeys: Vec<serde_json::Value> = entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "key": e.key.to_string(),
                "action": "return",
                "while_typing": true
            })
        })
        .collect();
    hotkeys.extend([
        serde_json::json!({
            "key": "q",
            "action": "cancel",
            "while_typing": true
        }),
        serde_json::json!({
            "key": "j",
            "action": "choice-next",
            "id": "pick",
            "while_typing": true
        }),
        serde_json::json!({
            "key": "k",
            "action": "choice-previous",
            "id": "pick",
            "while_typing": true
        }),
        // Keep the search input focused even if Tab/Shift+Tab is pressed.
        serde_json::json!({
            "key": "tab",
            "action": "focus",
            "id": "query"
        }),
        serde_json::json!({
            "key": "shift+tab",
            "action": "focus",
            "id": "query"
        }),
    ]);
    hotkeys
}

fn build_options(
    entries: &[config::MenuEntry],
    theme: &config::Theme,
    use_markup: bool,
) -> Vec<serde_json::Value> {
    let max_label_width = entries
        .iter()
        .map(|entry| entry.label.chars().count())
        .max()
        .unwrap_or(0);
    entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let pad = max_label_width.saturating_sub(entry.label.chars().count());
            let padded_label = format!("{}{}", entry.label, " ".repeat(pad));
            let label = if use_markup {
                format!(
                    " <color fg=\"{}\" bold>{}</color>  <color fg=\"{}\">{}</color>   <color fg=\"{}\">{}</color>",
                    theme.hotkey, entry.key, theme.label, padded_label, theme.hint, entry.hint
                )
            } else {
                format!(" {}  {}   {}", entry.key, padded_label, entry.hint)
            };
            serde_json::json!({
                "label": label,
                "value": i.to_string()
            })
        })
        .collect()
}

fn parse_ratl_version(output: &str) -> Option<(u32, u32, u32)> {
    let version = output
        .split_whitespace()
        .find(|part| part.chars().next().is_some_and(|ch| ch.is_ascii_digit()))?;
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts
        .next()
        .unwrap_or("0")
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    Some((major, minor, patch))
}

/// Inline `<color>` markup was added in ratl 1.6.0. Probe once so older ratl
/// releases receive clean aligned plain text instead of raw tags.
fn ratl_supports_markup() -> bool {
    let Ok(output) = Command::new("ratl").arg("--version").output() else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_ratl_version(&text).is_some_and(|version| version >= (1, 6, 0))
}

fn build_dialog(
    options: Vec<serde_json::Value>,
    hotkeys: Vec<serde_json::Value>,
    border: config::BorderStyle,
    theme: &config::Theme,
) -> serde_json::Value {
    serde_json::json!({
        "title": " pick ",
        "border": border.ratl_name(),
        "width": 48,
        "min_width": 36,
        "max_width": 70,
        "padding": 1,
        "gap": 1,
        "buttons_align": "center",
        "initial_focus": "query",
        "enter_submits": true,
        "theme": {
            // Keep the dialog card/layout background identical to the search
            // box and entry list so their padding and gap blend together.
            "background": theme.input_background,
            "foreground": theme.foreground,
            "label": theme.label,
            "muted": theme.muted,
            "border": theme.border,
            "title": theme.title,
            "accent": theme.accent,
            "focus_foreground": theme.focus_foreground,
            "focus_background": theme.focus_background,
            "input_foreground": theme.input_foreground,
            "input_background": theme.input_background,
            "danger": theme.danger,
            "error": theme.error
        },
        "symbols": {
            "radio_selected": "▶",
            "radio_unselected": " ",
            "select_selected": "▶",
            "select_unselected": " ",
            "scroll_up": "▲",
            "scroll_down": "▼"
        },
        "hotkeys": hotkeys,
        "children": [
            {"type":"box","title":" search ","border":"plain","padding":0,"gap":0,
             "style":{"fg":theme.border,"bg":theme.input_background},
             "children":[
                {"type":"text","id":"query","filter":"pick","filter_mode":"contains",
                 "placeholder":"type to filter",
                 "style":{"fg":theme.input_foreground,"bg":theme.input_background}}
             ]},
            {"type":"box","id":"list","border":"none","padding":0,"gap":0,
             "style":{"fg":theme.label,"bg":theme.input_background},
             "children":[
                {"type":"radio","id":"pick","selected":0,"activation":"immediate",
                 "start_unselected":false,
                 "options":options,
                 "style":{"fg":theme.label,"bg":theme.input_background}}
             ]},
            {"type":"footer","position":"bottom","alignment":"center",
             "style":{"fg":theme.muted},
             "children":[
                {"type":"label","text":"↑↓/j/k move   enter run   q/esc quit",
                 "style":{"fg":theme.muted}}
             ]}
        ],
        "buttons": []
    })
}

/// Older ratl releases do not understand `text.filter` (1.3.0), `search`
/// (1.2.0), or `while_typing`/choice hotkey actions (1.4.0); strip or degrade
/// unsupported fields until the dialog is accepted.
fn run_ratl_with_fallback(
    dialog: &serde_json::Value,
) -> io::Result<(std::process::ExitStatus, String)> {
    let mut current = dialog.clone();
    let mut filter_fallback = false;
    let mut search_fallback = false;
    loop {
        let (status, out) = run_ratl(&current)?;
        let outcome_json = serde_json::from_str::<serde_json::Value>(out.trim()).is_ok();
        if status.success() || outcome_json {
            return Ok((status, out));
        }
        if out.contains("while_typing") && strip_hotkey_while_typing(&mut current) {
            continue;
        }
        if out.contains("unknown hotkey") && remove_unknown_hotkey(&mut current, &out) {
            continue;
        }
        if (out.contains("hotkeys") || out.contains("hotkey")) && remove_hotkeys(&mut current) {
            continue;
        }
        if (out.contains("filter") || out.contains("filter_mode")) && !filter_fallback {
            filter_fallback = true;
            if remove_filter_and_enable_list_search(&mut current) {
                continue;
            }
        }
        if out.contains("search") && !search_fallback {
            search_fallback = true;
            if remove_list_search(&mut current) {
                continue;
            }
        }
        if out.contains("footer") && inline_footer(&mut current) {
            continue;
        }
        if border_error(&current, &out) && fallback_border_style(&mut current) {
            continue;
        }
        return Ok((status, out));
    }
}

fn border_error(dialog: &serde_json::Value, out: &str) -> bool {
    let Some(border) = dialog.get("border").and_then(|value| value.as_str()) else {
        return false;
    };
    out.contains("border") || out.contains(border)
}

/// ratl < 1.5 only knows plain/rounded/double/thick/left/none. Fall back to a
/// rounded border, then drop the field altogether for releases without border
/// configuration.
fn fallback_border_style(dialog: &mut serde_json::Value) -> bool {
    let Some(object) = dialog.as_object_mut() else {
        return false;
    };
    let Some(border) = object
        .get("border")
        .and_then(|value| value.as_str())
        .map(str::to_owned)
    else {
        return false;
    };
    if matches!(
        border.as_str(),
        "plain" | "rounded" | "double" | "thick" | "left" | "none"
    ) {
        object.remove("border").is_some()
    } else {
        object.insert("border".into(), serde_json::json!("rounded"));
        true
    }
}

/// Older ratl releases render a top-level footer inside the card or reject it.
/// Put the footer label back into the card flow with the historical spacer.
fn inline_footer(dialog: &mut serde_json::Value) -> bool {
    let gap = dialog
        .get("gap")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    let Some(children) = dialog
        .get_mut("children")
        .and_then(|value| value.as_array_mut())
    else {
        return false;
    };
    let mut changed = false;
    let mut updated = Vec::with_capacity(children.len());
    for child in children.iter() {
        if child.get("type").and_then(|value| value.as_str()) == Some("footer") {
            changed = true;
            let footer_children = child
                .get("children")
                .and_then(|value| value.as_array())
                .cloned()
                .unwrap_or_default();
            if !footer_children.is_empty() {
                if gap == 0 {
                    updated.push(serde_json::json!({"type":"spacer","height":1}));
                }
                updated.extend(footer_children);
            }
        } else {
            updated.push(child.clone());
        }
    }
    if changed {
        *children = updated;
    }
    changed
}

fn strip_hotkey_while_typing(dialog: &mut serde_json::Value) -> bool {
    let Some(hotkeys) = dialog.get_mut("hotkeys").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    let mut changed = false;
    for hotkey in hotkeys {
        if let Some(object) = hotkey.as_object_mut() {
            changed |= object.remove("while_typing").is_some();
        }
    }
    changed
}

/// ratl 1.5.0 rejects a plain `f` hotkey as a malformed function key and
/// names only that key in the error. Drop just the rejected binding so the
/// remaining shortcuts keep working.
fn remove_unknown_hotkey(dialog: &mut serde_json::Value, out: &str) -> bool {
    const MARKER: &str = "unknown hotkey \"";
    let Some(start) = out.find(MARKER).map(|index| index + MARKER.len()) else {
        return false;
    };
    let Some(end) = out[start..].find('"') else {
        return false;
    };
    let key = &out[start..start + end];
    let Some(hotkeys) = dialog.get_mut("hotkeys").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    let before = hotkeys.len();
    hotkeys.retain(|hotkey| hotkey.get("key").and_then(|v| v.as_str()) != Some(key));
    hotkeys.len() != before
}

fn remove_hotkeys(dialog: &mut serde_json::Value) -> bool {
    dialog
        .as_object_mut()
        .is_some_and(|object| object.remove("hotkeys").is_some())
}

fn remove_filter_and_enable_list_search(dialog: &mut serde_json::Value) -> bool {
    let Some(children) = dialog.get_mut("children").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    let mut changed = false;
    for child in children {
        if child.get("id").and_then(|v| v.as_str()) == Some("list") {
            if let Some(object) = child.as_object_mut() {
                if !object.contains_key("search") {
                    object.insert("search".into(), serde_json::json!("contains"));
                    changed = true;
                }
            }
        }
        let Some(inputs) = child.get_mut("children").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for input in inputs {
            if input.get("id").and_then(|v| v.as_str()) == Some("query") {
                if let Some(object) = input.as_object_mut() {
                    changed |= object.remove("filter").is_some();
                    changed |= object.remove("filter_mode").is_some();
                }
            }
        }
    }
    changed
}

fn remove_list_search(dialog: &mut serde_json::Value) -> bool {
    let Some(children) = dialog.get_mut("children").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    for child in children {
        if child.get("id").and_then(|v| v.as_str()) == Some("list") {
            if let Some(object) = child.as_object_mut() {
                return object.remove("search").is_some();
            }
        }
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;

    fn test_entry(key: char) -> config::MenuEntry {
        config::MenuEntry {
            label: "rstl-tune".into(),
            key,
            command: "true".into(),
            hint: "settings".into(),
            clip_stdout: false,
            needs: None,
        }
    }

    #[test]
    fn options_align_columns_and_apply_markup_only_when_supported() {
        let entries = vec![
            config::MenuEntry {
                label: "test".into(),
                key: 't',
                command: "ratl".into(),
                hint: "ratl".into(),
                clip_stdout: false,
                needs: None,
            },
            config::MenuEntry {
                label: "testsub".into(),
                key: 's',
                command: "rstl-tune".into(),
                hint: "rstl-tune".into(),
                clip_stdout: false,
                needs: None,
            },
            config::MenuEntry {
                label: "test1234".into(),
                key: 'n',
                command: "nmtui".into(),
                hint: "nmtui".into(),
                clip_stdout: false,
                needs: None,
            },
        ];
        let theme = config::Theme::default();
        let plain = build_options(&entries, &theme, false);
        assert_eq!(plain[0]["label"], " t  test       ratl");
        assert_eq!(plain[1]["label"], " s  testsub    rstl-tune");
        assert_eq!(plain[2]["label"], " n  test1234   nmtui");

        let rich = build_options(&entries, &theme, true);
        assert_eq!(
            rich[0]["label"],
            " <color fg=\"#6aa84f\" bold>t</color>  <color fg=\"#bbc9b0\">test    </color>   <color fg=\"#7fa86b\">ratl</color>"
        );
        assert_eq!(
            rich[2]["label"],
            " <color fg=\"#6aa84f\" bold>n</color>  <color fg=\"#bbc9b0\">test1234</color>   <color fg=\"#7fa86b\">nmtui</color>"
        );
    }

    #[test]
    fn resolve_choice_distinguishes_launches_from_quit() {
        let entries = vec![test_entry('r'), test_entry('g')];
        assert_eq!(
            resolve_choice(
                &entries,
                &serde_json::json!({"hotkey": "g", "action": "submit"})
            ),
            Some(1)
        );
        assert_eq!(
            resolve_choice(
                &entries,
                &serde_json::json!({"hotkey": "x", "action": "submit"})
            ),
            None
        );
        assert_eq!(
            resolve_choice(
                &entries,
                &serde_json::json!({"action": "submit", "values": {"pick": "0"}})
            ),
            Some(0)
        );
        assert_eq!(
            resolve_choice(&entries, &serde_json::json!({"action": "cancel"})),
            None
        );
        assert_eq!(
            resolve_choice(
                &entries,
                &serde_json::json!({"hotkey": "q", "action": "cancel"})
            ),
            None
        );
        let mut dialog = build_dialog(
            vec![
                serde_json::json!({"label": " r  rstl-tune   settings", "value": "0"}),
                serde_json::json!({"label": " g  partition   rparted", "value": "1"}),
            ],
            build_hotkeys(&entries),
            config::BorderStyle::Curved,
            &config::Theme::default(),
        );
        set_selected(&mut dialog, 1);
        assert_eq!(dialog["children"][1]["children"][0]["selected"], 1);
    }

    #[test]
    fn parses_ratl_version_for_markup_gate() {
        assert_eq!(parse_ratl_version("ratl 1.5.1\n"), Some((1, 5, 1)));
        assert_eq!(parse_ratl_version("ratl 1.6.0\n"), Some((1, 6, 0)));
        assert_eq!(parse_ratl_version("ratl 2.0.0-rc1\n"), Some((2, 0, 0)));
        assert_eq!(parse_ratl_version("unknown"), None);
        assert!(parse_ratl_version("ratl 1.5.1").unwrap() < (1, 6, 0));
        assert!(parse_ratl_version("ratl 1.6.0").unwrap() >= (1, 6, 0));
    }

    #[test]
    fn dialog_configures_entry_hotkeys_theme_and_hint_margin() {
        let theme = config::Theme {
            background: "#10120f".into(),
            border: "#88c0d0".into(),
            label: "#eceff4".into(),
            input_foreground: "#ffffff".into(),
            input_background: "#2e3440".into(),
            muted: "#81a1c1".into(),
            ..config::Theme::default()
        };
        let hotkeys = build_hotkeys(&[test_entry('r')]);
        let dialog = build_dialog(
            vec![serde_json::json!({"label": " r  rstl-tune   settings", "value": "0"})],
            hotkeys,
            config::BorderStyle::Triple,
            &theme,
        );
        assert_eq!(dialog["hotkeys"][0]["key"], "r");
        assert_eq!(dialog["hotkeys"][0]["action"], "return");
        assert_eq!(dialog["hotkeys"][0]["while_typing"], true);
        assert_eq!(dialog["hotkeys"][1]["key"], "q");
        assert_eq!(dialog["hotkeys"][1]["action"], "cancel");
        assert_eq!(dialog["hotkeys"][1]["while_typing"], true);
        assert_eq!(dialog["hotkeys"][2]["key"], "j");
        assert_eq!(dialog["hotkeys"][2]["action"], "choice-next");
        assert_eq!(dialog["hotkeys"][2]["id"], "pick");
        assert_eq!(dialog["hotkeys"][3]["key"], "k");
        assert_eq!(dialog["hotkeys"][3]["action"], "choice-previous");
        assert_eq!(dialog["hotkeys"][4]["key"], "tab");
        assert_eq!(dialog["hotkeys"][4]["action"], "focus");
        assert_eq!(dialog["hotkeys"][5]["key"], "shift+tab");
        assert_eq!(dialog["initial_focus"], "query");
        assert_eq!(dialog["border"], "triple");
        assert_eq!(dialog["gap"], 1);
        assert_eq!(dialog["theme"]["border"], "#88c0d0");
        assert_eq!(dialog["theme"]["label"], "#eceff4");
        // the card/layout shares the list and input box background
        assert_eq!(dialog["theme"]["background"], "#2e3440");
        let children = dialog["children"].as_array().unwrap();
        assert_eq!(children[0]["border"], "plain");
        assert_eq!(children[0]["style"]["fg"], "#88c0d0");
        assert_eq!(children[0]["style"]["bg"], "#2e3440");
        assert_eq!(children[0]["children"][0]["style"]["fg"], "#ffffff");
        assert_eq!(children[0]["children"][0]["style"]["bg"], "#2e3440");
        assert_eq!(children[1]["style"]["fg"], "#eceff4");
        assert_eq!(children[1]["style"]["bg"], "#2e3440");
        assert_eq!(children[1]["children"][0]["style"]["fg"], "#eceff4");
        assert_eq!(children[1]["children"][0]["style"]["bg"], "#2e3440");
        assert_eq!(children[1]["children"][0]["start_unselected"], false);
        let footer = children
            .iter()
            .find(|child| child["type"] == "footer")
            .unwrap();
        assert_eq!(footer["position"], "bottom");
        assert_eq!(footer["alignment"], "center");
        assert_eq!(footer["style"]["fg"], "#81a1c1");
        assert_eq!(
            footer["children"][0]["text"],
            "↑↓/j/k move   enter run   q/esc quit"
        );
        assert!(!children.iter().any(|child| child["type"] == "spacer"));
    }

    #[test]
    fn fallback_removes_only_the_rejected_hotkey() {
        let hotkeys = build_hotkeys(&[test_entry('r'), test_entry('f')]);
        let mut dialog = build_dialog(
            vec![serde_json::json!({"label": " f  files   true", "value": "0"})],
            hotkeys,
            config::BorderStyle::Curved,
            &config::Theme::default(),
        );
        assert!(remove_unknown_hotkey(
            &mut dialog,
            "ratl: unknown hotkey \"f\""
        ));
        let remaining: Vec<_> = dialog["hotkeys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hotkey| hotkey["key"].as_str().unwrap())
            .collect();
        assert_eq!(
            remaining,
            ["r", "q", "j", "k", "tab", "shift+tab"].as_slice()
        );
        assert!(!remove_unknown_hotkey(
            &mut dialog,
            "ratl: unknown hotkey modifier \"hyper\""
        ));
        assert!(!remove_unknown_hotkey(
            &mut dialog,
            "ratl: unknown hotkey \"x\""
        ));
    }

    #[test]
    fn fallback_strips_new_fields_for_older_ratl() {
        let mut dialog = build_dialog(
            vec![serde_json::json!({"label": " r  rstl-tune   settings", "value": "0"})],
            vec![serde_json::json!({"key": "r", "action": "return", "while_typing": true})],
            config::BorderStyle::Quadruple,
            &config::Theme::default(),
        );
        assert!(strip_hotkey_while_typing(&mut dialog));
        assert!(dialog["hotkeys"][0].get("while_typing").is_none());
        assert!(remove_hotkeys(&mut dialog));
        assert!(dialog.get("hotkeys").is_none());
        assert!(remove_filter_and_enable_list_search(&mut dialog));
        assert_eq!(dialog["children"][1]["search"], "contains");
        assert!(dialog["children"][0]["children"][0].get("filter").is_none());
        assert!(remove_list_search(&mut dialog));
        assert_eq!(dialog["children"][1].get("search"), None);
        assert!(border_error(
            &dialog,
            "unknown variant `quadruple`, expected one of `plain`"
        ));
        assert!(fallback_border_style(&mut dialog));
        assert_eq!(dialog["border"], "rounded");
        assert!(fallback_border_style(&mut dialog));
        assert_eq!(dialog.get("border"), None);
        assert!(!fallback_border_style(&mut dialog));
        assert!(inline_footer(&mut dialog));
        assert!(!dialog["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|child| child["type"] == "footer"));
        assert!(dialog["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|child| child["type"] == "label"
                && child["text"] == "↑↓/j/k move   enter run   q/esc quit"));
        assert!(!dialog["children"]
            .as_array()
            .unwrap()
            .iter()
            .any(|child| child["type"] == "spacer"));
        assert!(!inline_footer(&mut dialog));
    }
}
