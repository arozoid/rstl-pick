use std::{
    collections::HashSet,
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

/// Keys the picker itself uses, so a menu cannot bind them.
const RESERVED_KEYS: [char; 3] = ['q', 'j', 'k'];

/// A single row in the menu, ready for the picker to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub label: String,
    pub key: char,
    pub command: String,
    pub hint: String,
    /// When true, the entry's stdout is copied to the clipboard instead of
    /// launching interactively (the "icons" row).
    pub clip_stdout: bool,
    /// When set, the row hides unless at least one of these is on PATH.
    pub needs: Option<Vec<String>>,
}

impl MenuEntry {
    /// Whether the row should be shown, given what is installed.
    pub fn available(&self) -> bool {
        match &self.needs {
            None => true,
            Some(tools) => tools.iter().any(|tool| on_path(tool)),
        }
    }
}

/// Raw shape of the config file, as deserialized straight from TOML.
#[derive(Debug, Deserialize)]
struct ConfigFile {
    /// How many rows the picker shows at once before the list scrolls.
    #[serde(default = "default_display")]
    display: usize,
    /// Border glyph style for the picker card.
    #[serde(default = "default_border")]
    border: String,
    entries: Vec<EntryToml>,
}

#[derive(Debug, Deserialize)]
struct EntryToml {
    label: String,
    #[serde(default)]
    key: String,
    command: String,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    needs: Vec<String>,
}

/// A parsed menu: the entries plus the picker's presentation settings.
#[derive(Debug)]
pub struct Menu {
    pub entries: Vec<MenuEntry>,
    /// Kept for config compatibility (ratl renders the picker).
    #[allow(dead_code)]
    pub display: usize,
    pub border: BorderStyle,
}

/// Border glyph choices accepted by the picker config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    Square,
    Curved,
    Double,
    Thick,
    Dashed,
    CurvedDashed,
    Triple,
    Quadruple,
    HeavyDashed,
    HeavyTriple,
    HeavyQuadruple,
    Left,
    None,
}

impl BorderStyle {
    pub fn parse(value: &str) -> Result<Self, String> {
        let normalized = value.trim().to_ascii_lowercase().replace('-', "_");
        match normalized.as_str() {
            "square" | "plain" => Ok(Self::Square),
            "curved" | "rounded" => Ok(Self::Curved),
            "double" => Ok(Self::Double),
            "thick" => Ok(Self::Thick),
            "dashed" | "square_dashed" | "double_dashed" | "light_double_dashed" => Ok(Self::Dashed),
            "curved_dashed" | "rounded_dashed" | "dashed_curved" => Ok(Self::CurvedDashed),
            "triple" | "triple_dashed" | "light_triple_dashed" => Ok(Self::Triple),
            "quadruple" | "quadruple_dashed" | "light_quadruple_dashed" => Ok(Self::Quadruple),
            "heavy_dashed" | "heavy_double_dashed" => Ok(Self::HeavyDashed),
            "heavy_triple" | "heavy_triple_dashed" => Ok(Self::HeavyTriple),
            "heavy_quadruple" | "heavy_quadruple_dashed" => Ok(Self::HeavyQuadruple),
            "left" => Ok(Self::Left),
            "none" => Ok(Self::None),
            other => Err(format!(
                "unknown border style \"{other}\" (use square, curved, double, thick, dashed, curved_dashed, triple, quadruple, heavy_dashed, heavy_triple, heavy_quadruple, left, or none)"
            )),
        }
    }

    /// Name sent to ratl. Square/curved map to ratl's older plain/rounded
    /// names so the picker keeps working with ratl < 1.5.
    pub fn ratl_name(self) -> &'static str {
        match self {
            Self::Square => "plain",
            Self::Curved => "rounded",
            Self::Double => "double",
            Self::Thick => "thick",
            Self::Dashed => "dashed",
            Self::CurvedDashed => "curved_dashed",
            Self::Triple => "triple",
            Self::Quadruple => "quadruple",
            Self::HeavyDashed => "heavy_dashed",
            Self::HeavyTriple => "heavy_triple",
            Self::HeavyQuadruple => "heavy_quadruple",
            Self::Left => "left",
            Self::None => "none",
        }
    }
}

/// Default for `display` when the config does not set it. Keeps the
/// historical panel: search box + notice + 9 list rows.
fn default_display() -> usize {
    9
}

fn default_border() -> String {
    "curved".into()
}

/// Parse and validate the config text into menu entries.
pub fn parse(source: &str) -> Result<Menu, String> {
    let file: ConfigFile = toml::from_str(source).map_err(|e| format!("bad config: {e}"))?;

    if file.entries.is_empty() {
        return Err("config has no entries".into());
    }

    let display = file.display;
    if display == 0 {
        return Err("display must be at least 1".into());
    }
    let border = BorderStyle::parse(&file.border)?;

    let mut seen = HashSet::new();
    let mut entries = Vec::with_capacity(file.entries.len());
    for e in file.entries {
        let label = e.label.trim().to_string();
        if label.is_empty() {
            return Err("every entry needs a non-empty label".into());
        }

        let mut chars = e.key.chars();
        let key = match (chars.next(), chars.next()) {
            (Some(c), None) if !c.is_control() => c,
            _ => return Err(format!("entry \"{label}\": key must be a single character")),
        };
        if RESERVED_KEYS.contains(&key) {
            return Err(format!(
                "entry \"{label}\": key '{key}' is reserved for routing the picker itself"
            ));
        }
        if !seen.insert(key) {
            return Err(format!("two entries share the key '{key}'"));
        }

        let command = e.command.trim().to_string();
        if command.is_empty() {
            return Err(format!("entry \"{label}\": command must not be empty"));
        }

        let hint = e.hint.trim().to_string();
        let hint = if hint.is_empty() {
            command.clone()
        } else {
            hint
        };

        let clip_stdout = match e.mode.trim() {
            "" | "normal" => false,
            "clipboard" => true,
            other => {
                return Err(format!(
                    "entry \"{label}\": unknown mode \"{other}\" (use \"normal\" or \"clipboard\")"
                ))
            }
        };

        let needs = e.needs;
        if !needs.is_empty() {
            for tool in &needs {
                if tool.trim().is_empty() {
                    return Err(format!(
                        "entry \"{label}\": needs list contains an empty tool"
                    ));
                }
            }
        }
        let needs = if needs.is_empty() { None } else { Some(needs) };

        entries.push(MenuEntry {
            label,
            key,
            command,
            hint,
            clip_stdout,
            needs,
        });
    }
    Ok(Menu {
        entries,
        display,
        border,
    })
}

/// The default menu, written out when no config file exists yet.
pub fn default_toml() -> &'static str {
    r#"# rstl-pick menu configuration.
#   display  how many rows the picker shows at once before it scrolls (default 9)
#   border   picker border style: square, curved (default), double, thick,
#            dashed, curved_dashed, triple, quadruple, heavy_dashed,
#            heavy_triple, heavy_quadruple, left, or none
# Each [[entries]] block is one row in the picker:
#   label   shown in the list
#   key     one character; press it in the picker to launch this entry
#   command shell command run when the row is picked
#   hint    short text next to the label (optional, defaults to the command)
#   mode    "normal" runs the command, "clipboard" copies its stdout instead
#   needs   optional list of programs; the row hides unless one is installed

display = 9
border = "curved"

[[entries]]
label = "rstl"
command = "rstl"
key = "r"
hint = "dotfile ops"
needs = ["rstl"]

[[entries]]
label = "network"
command = "nmtui"
key = "n"
needs = ["nmtui"]

[[entries]]
label = "audio"
command = "wiremix"
key = "a"
needs = ["wiremix"]

[[entries]]
label = "clipboard"
command = "clipse"
key = "c"
needs = ["clipse"]

[[entries]]
label = "bluetooth"
command = "bluetui"
key = "b"
needs = ["bluetui"]

[[entries]]
label = "icons"
command = "latuicon"
key = "i"
mode = "clipboard"
needs = ["latuicon"]

[[entries]]
label = "files"
command = "for m in spf rovr lf; do command -v \"$m\" >/dev/null 2>&1 || continue; \"$m\"; break; done"
key = "f"
hint = "spf / rovr / lf"
needs = ["spf", "rovr", "lf"]

[[entries]]
label = "calculator"
command = "eva"
key = "e"
needs = ["eva"]

[[entries]]
label = "music"
command = "for m in kew climp; do command -v \"$m\" >/dev/null 2>&1 || continue; \"$m\"; break; done"
key = "m"
hint = "kew / climp"
needs = ["kew", "climp"]

[[entries]]
label = "calendar"
command = "chroncal"
key = "d"
needs = ["chroncal"]
"#
}

/// The config path given on the command line, if any.
pub fn config_arg() -> Result<Option<String>, String> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-C" | "--config" => {
                return args
                    .next()
                    .map(Some)
                    .ok_or("--config needs a path after it".into())
            }
            other if other.starts_with("--config=") => {
                return Ok(Some(other["--config=".len()..].to_string()))
            }
            other if other.starts_with("-C=") => return Ok(Some(other["-C=".len()..].to_string())),
            _ => {}
        }
    }
    Ok(None)
}

/// Resolve the config file: the -C path, or the default under the user's
/// config directory.
pub fn config_path(arg: Option<String>) -> PathBuf {
    if let Some(path) = arg {
        return PathBuf::from(path);
    }
    let base = env::var("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = env::var("HOME").expect("HOME is not set");
            PathBuf::from(home).join(".config")
        });
    base.join("rstl-pick").join("config.toml")
}

/// Missing config path: write the default menu there, then return its entries.
pub fn ensure_default(path: &Path) -> Result<Menu, String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::write(path, default_toml()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    parse(default_toml())
}

/// Whether `tool` is present anywhere on PATH.
fn on_path(tool: &str) -> bool {
    env::var_os("PATH").is_some_and(|path| on_path_in(tool, &path))
}

/// Search every directory in `path` for an executable `tool`.
///
/// This is deliberately a direct scan of PATH rather than `sh -c "command -v
/// ..."`: it checks all entries, needs no shell for each lookup, and ignores
/// anything that is not a file with an execute bit.
fn on_path_in(tool: &str, path: &OsStr) -> bool {
    let tool = tool.trim();
    if tool.is_empty() {
        return false;
    }
    // A path (absolute or relative) is used as-is, like `command -v ./tool`.
    if tool.contains('/') {
        return is_executable(Path::new(tool));
    }
    env::split_paths(path)
        .map(|dir| dir.join(tool))
        .any(|candidate| is_executable(&candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_config() {
        let menu = parse(default_toml()).unwrap();
        assert_eq!(menu.display, 9);
        assert_eq!(menu.border, BorderStyle::Curved);
        let entries = &menu.entries;
        assert_eq!(entries.len(), 10);
        // the rstl row comes first, so it is on screen without scrolling
        assert_eq!(entries[0].key, 'r');
        assert_eq!(entries[0].label, "rstl");
        assert_eq!(entries[0].command, "rstl");
        assert_eq!(entries[1].key, 'n');
        assert_eq!(entries[6].label, "files");
        assert!(!entries[6].available() || entries[6].needs.is_some());
    }

    #[test]
    fn parses_custom_display() {
        let src = default_toml().replacen("display = 9", "display = 4", 1);
        let menu = parse(&src).unwrap();
        assert_eq!(menu.display, 4);
    }

    #[test]
    fn parses_border_styles() {
        for (name, style, ratl_name) in [
            ("square", BorderStyle::Square, "plain"),
            ("plain", BorderStyle::Square, "plain"),
            ("curved", BorderStyle::Curved, "rounded"),
            ("rounded", BorderStyle::Curved, "rounded"),
            ("double", BorderStyle::Double, "double"),
            ("thick", BorderStyle::Thick, "thick"),
            ("dashed", BorderStyle::Dashed, "dashed"),
            ("curved_dashed", BorderStyle::CurvedDashed, "curved_dashed"),
            ("triple", BorderStyle::Triple, "triple"),
            ("quadruple", BorderStyle::Quadruple, "quadruple"),
            ("heavy_dashed", BorderStyle::HeavyDashed, "heavy_dashed"),
            ("heavy_triple", BorderStyle::HeavyTriple, "heavy_triple"),
            (
                "heavy_quadruple",
                BorderStyle::HeavyQuadruple,
                "heavy_quadruple",
            ),
            ("none", BorderStyle::None, "none"),
        ] {
            let src =
                default_toml().replacen("border = \"curved\"", &format!("border = \"{name}\""), 1);
            let menu = parse(&src).unwrap();
            assert_eq!(menu.border, style, "{name}");
            assert_eq!(menu.border.ratl_name(), ratl_name, "{name}");
        }
    }

    #[test]
    fn rejects_unknown_border() {
        let src = default_toml().replacen("border = \"curved\"", "border = \"wobble\"", 1);
        assert!(parse(&src).unwrap_err().contains("unknown border style"));
    }

    #[test]
    fn border_defaults_when_omitted() {
        let src = default_toml().replacen("border = \"curved\"\n", "", 1);
        let menu = parse(&src).unwrap();
        assert_eq!(menu.border, BorderStyle::Curved);
    }

    #[test]
    fn rejects_zero_display() {
        let src = default_toml().replacen("display = 9", "display = 0", 1);
        assert!(parse(&src).is_err());
    }

    #[test]
    fn rejects_duplicate_keys() {
        let src = default_toml().replacen("key = \"n\"", "key = \"x\"", 1);
        let src = src.replacen("key = \"a\"", "key = \"x\"", 1);
        assert!(parse(&src).is_err());
    }

    #[test]
    fn rejects_reserved_key() {
        let src = default_toml().replacen("key = \"n\"", "key = \"q\"", 1);
        assert!(parse(&src).is_err());
    }

    #[test]
    fn rejects_empty_entries() {
        assert!(parse("").is_err());
    }

    #[test]
    fn hints_default_to_command() {
        let src = r#"
[[entries]]
label = "test"
command = "echo hi"
key = "t"
"#;
        let menu = parse(src).unwrap();
        assert_eq!(menu.entries[0].hint, "echo hi");
    }

    #[cfg(unix)]
    #[test]
    fn finds_tools_in_every_path_entry() {
        use std::os::unix::fs::PermissionsExt;

        let dir = env::temp_dir().join(format!("rstl-pick-path-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let tool = dir.join("rstl-pick-test-tool");
        fs::write(&tool, "#!/bin/sh\nexit 0\n").unwrap();
        let mut perms = fs::metadata(&tool).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&tool, perms).unwrap();

        let path = env::join_paths([Path::new("/usr/bin"), dir.as_path()]).unwrap();
        assert!(on_path_in("rstl-pick-test-tool", &path));
        assert!(!on_path_in("rstl-pick-test-tool", OsStr::new("/usr/bin")));

        // A file without an execute bit is not a command.
        let plain = dir.join("rstl-pick-test-plain");
        fs::write(&plain, "").unwrap();
        assert!(!on_path_in("rstl-pick-test-plain", &path));

        fs::remove_dir_all(&dir).ok();
    }
}
