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
    #[serde(default)]
    theme: ThemeToml,
    entries: Vec<EntryToml>,
}

/// Optional `[theme]` table. Unset colours inherit from the preset (or the
/// built-in forest theme); `hotkey` and `hint` style the list markup.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ThemeToml {
    preset: Option<String>,
    foreground: Option<String>,
    background: Option<String>,
    label: Option<String>,
    muted: Option<String>,
    border: Option<String>,
    title: Option<String>,
    accent: Option<String>,
    focus_foreground: Option<String>,
    focus_background: Option<String>,
    input_foreground: Option<String>,
    input_background: Option<String>,
    danger: Option<String>,
    error: Option<String>,
    hotkey: Option<String>,
    hint: Option<String>,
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
    pub theme: Theme,
}

/// Fully resolved picker colours. The ratl theme fields are kept as strings so
/// they can be passed straight through in the dialog JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    pub foreground: String,
    pub background: String,
    pub label: String,
    pub muted: String,
    pub border: String,
    pub title: String,
    pub accent: String,
    pub focus_foreground: String,
    pub focus_background: String,
    pub input_foreground: String,
    pub input_background: String,
    pub danger: String,
    pub error: String,
    /// Colour used for entry hotkey letters in list rows.
    pub hotkey: String,
    /// Colour used for entry hints in list rows.
    pub hint: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            foreground: "#bbc9b0".into(),
            background: "#10120f".into(),
            label: "#bbc9b0".into(),
            muted: "#8c9484".into(),
            border: "#6aa84f".into(),
            title: "#6aa84f".into(),
            accent: "#6aa84f".into(),
            focus_foreground: "#10120f".into(),
            focus_background: "#6aa84f".into(),
            input_foreground: "#d7dfd0".into(),
            input_background: "#181a16".into(),
            danger: "#d97777".into(),
            error: "#d97777".into(),
            hotkey: "#6aa84f".into(),
            hint: "#7fa86b".into(),
        }
    }
}

impl Theme {
    fn from_toml(raw: ThemeToml) -> Result<Self, String> {
        let mut theme = match raw.preset.as_deref() {
            Some(name) => Self::preset(name)?,
            None => Self::default(),
        };
        let overrides = [
            ("foreground", raw.foreground, &mut theme.foreground),
            ("background", raw.background, &mut theme.background),
            ("label", raw.label, &mut theme.label),
            ("muted", raw.muted, &mut theme.muted),
            ("border", raw.border, &mut theme.border),
            ("title", raw.title, &mut theme.title),
            ("accent", raw.accent, &mut theme.accent),
            (
                "focus_foreground",
                raw.focus_foreground,
                &mut theme.focus_foreground,
            ),
            (
                "focus_background",
                raw.focus_background,
                &mut theme.focus_background,
            ),
            (
                "input_foreground",
                raw.input_foreground,
                &mut theme.input_foreground,
            ),
            (
                "input_background",
                raw.input_background,
                &mut theme.input_background,
            ),
            ("danger", raw.danger, &mut theme.danger),
            ("error", raw.error, &mut theme.error),
            ("hotkey", raw.hotkey, &mut theme.hotkey),
            ("hint", raw.hint, &mut theme.hint),
        ];
        for (name, value, slot) in overrides {
            if let Some(value) = value {
                *slot = validate_color(name, &value)?;
            }
        }
        Ok(theme)
    }

    fn preset(name: &str) -> Result<Self, String> {
        let normalized = name.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        let mut theme = match normalized.as_str() {
            "forest" => Self {
                foreground: "reset".into(),
                background: "reset".into(),
                label: "reset".into(),
                muted: "#659b75".into(),
                border: "#76a882".into(),
                title: "#e8f5ea".into(),
                accent: "#83b394".into(),
                focus_foreground: "#000000".into(),
                focus_background: "#76a882".into(),
                input_foreground: "#e0e6e0".into(),
                input_background: "#252825".into(),
                danger: "light_red".into(),
                error: "red".into(),
                hotkey: "#83b394".into(),
                hint: "#659b75".into(),
            },
            "dark" | "slate" => Self {
                foreground: "#e2e8f0".into(),
                background: "#0f172a".into(),
                label: "#e2e8f0".into(),
                muted: "#94a3b8".into(),
                border: "#60a5fa".into(),
                title: "#f1f5f9".into(),
                accent: "#60a5fa".into(),
                focus_foreground: "#0f172a".into(),
                focus_background: "#60a5fa".into(),
                input_foreground: "#e2e8f0".into(),
                input_background: "#1e293b".into(),
                danger: "#f87171".into(),
                error: "#f87171".into(),
                hotkey: "#60a5fa".into(),
                hint: "#94a3b8".into(),
            },
            "catppuccin" | "mocha" => Self {
                foreground: "#cdd6f4".into(),
                background: "#1e1e2e".into(),
                label: "#cdd6f4".into(),
                muted: "#6c7086".into(),
                border: "#89b4fa".into(),
                title: "#b4befe".into(),
                accent: "#a6e3a1".into(),
                focus_foreground: "#1e1e2e".into(),
                focus_background: "#89b4fa".into(),
                input_foreground: "#cdd6f4".into(),
                input_background: "#313244".into(),
                danger: "#f38ba8".into(),
                error: "#f38ba8".into(),
                hotkey: "#a6e3a1".into(),
                hint: "#6c7086".into(),
            },
            "nord" => Self {
                foreground: "#d8dee9".into(),
                background: "#2e3440".into(),
                label: "#eceff4".into(),
                muted: "#81a1c1".into(),
                border: "#88c0d0".into(),
                title: "#eceff4".into(),
                accent: "#a3be8c".into(),
                focus_foreground: "#2e3440".into(),
                focus_background: "#88c0d0".into(),
                input_foreground: "#eceff4".into(),
                input_background: "#3b4252".into(),
                danger: "#bf616a".into(),
                error: "#bf616a".into(),
                hotkey: "#a3be8c".into(),
                hint: "#81a1c1".into(),
            },
            "light" => Self {
                foreground: "#1e293b".into(),
                background: "#f8fafc".into(),
                label: "#1e293b".into(),
                muted: "#64748b".into(),
                border: "#3b82f6".into(),
                title: "#0f172a".into(),
                accent: "#2563eb".into(),
                focus_foreground: "#ffffff".into(),
                focus_background: "#2563eb".into(),
                input_foreground: "#0f172a".into(),
                input_background: "#e2e8f0".into(),
                danger: "#dc2626".into(),
                error: "#dc2626".into(),
                hotkey: "#2563eb".into(),
                hint: "#64748b".into(),
            },
            "mono" | "high_contrast" => Self {
                foreground: "white".into(),
                background: "black".into(),
                label: "white".into(),
                muted: "gray".into(),
                border: "white".into(),
                title: "white".into(),
                accent: "cyan".into(),
                focus_foreground: "black".into(),
                focus_background: "cyan".into(),
                input_foreground: "white".into(),
                input_background: "dark_gray".into(),
                danger: "light_red".into(),
                error: "light_red".into(),
                hotkey: "cyan".into(),
                hint: "gray".into(),
            },
            _ => {
                return Err(format!(
                    "unknown theme preset \"{name}\" (use forest, dark, catppuccin, nord, light, or mono)"
                ));
            }
        };
        theme.normalize_key_hint();
        Ok(theme)
    }

    fn normalize_key_hint(&mut self) {
        if self.hotkey.trim().is_empty() {
            self.hotkey = self.accent.clone();
        }
        if self.hint.trim().is_empty() {
            self.hint = self.muted.clone();
        }
    }
}

fn validate_color(field: &str, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(format!("theme colour {field} must not be empty"));
    }
    if value
        .chars()
        .any(|character| character.is_control() || matches!(character, '"' | '\'' | '<' | '>'))
    {
        return Err(format!("theme colour {field} contains invalid characters"));
    }
    Ok(value.to_string())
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
    let theme = Theme::from_toml(file.theme)?;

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
        theme,
    })
}

/// The default menu, written out when no config file exists yet.
pub fn default_toml() -> &'static str {
    r##"# rstl-pick menu configuration.
#   display  how many rows the picker shows at once before it scrolls (default 9)
#   border   picker border style: square, curved (default), double, thick,
#            dashed, curved_dashed, triple, quadruple, heavy_dashed,
#            heavy_triple, heavy_quadruple, left, or none
# [theme] customizes the picker colours. Set preset to forest, dark,
#   catppuccin, nord, light, or mono, then override any individual colour.
#   hotkey/hint colour the list markup; unset fields inherit the preset.
# Each [[entries]] block is one row in the picker:
#   label   shown in the list
#   key     one character; press it in the picker to launch this entry
#   command shell command run when the row is picked
#   hint    short text next to the label (optional, defaults to the command)
#   mode    "normal" runs the command, "clipboard" copies its stdout instead
#   needs   optional list of programs; the row hides unless one is installed

display = 9
border = "curved"

[theme]
foreground = "#bbc9b0"
background = "#10120f"
label = "#bbc9b0"
muted = "#8c9484"
border = "#6aa84f"
title = "#6aa84f"
accent = "#6aa84f"
focus_foreground = "#10120f"
focus_background = "#6aa84f"
input_foreground = "#d7dfd0"
input_background = "#181a16"
danger = "#d97777"
error = "#d97777"
hotkey = "#6aa84f"
hint = "#7fa86b"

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
label = "partition"
command = "rparted"
key = "g"
needs = ["rparted"]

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
"##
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
        assert_eq!(menu.theme, Theme::default());
        let entries = &menu.entries;
        assert_eq!(entries.len(), 11);
        // the rstl row comes first, so it is on screen without scrolling
        assert_eq!(entries[0].key, 'r');
        assert_eq!(entries[0].label, "rstl");
        assert_eq!(entries[0].command, "rstl");
        assert_eq!(entries[1].key, 'n');
        assert_eq!(entries[6].label, "files");
        assert!(!entries[6].available() || entries[6].needs.is_some());
        assert_eq!(entries[7].label, "partition");
        assert_eq!(entries[7].command, "rparted");
        assert_eq!(entries[7].key, 'g');
        assert_eq!(entries[7].needs.as_ref().unwrap(), &["rparted".to_string()]);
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

    #[test]
    fn parses_theme_preset_with_overrides() {
        let src = r##"
[theme]
preset = "nord"
accent = "#ff8800"
hotkey = "#00ff00"
hint = "#112233"

[[entries]]
label = "test"
command = "echo hi"
key = "t"
"##;
        let menu = parse(src).unwrap();
        assert_eq!(menu.theme.foreground, "#d8dee9");
        assert_eq!(menu.theme.background, "#2e3440");
        assert_eq!(menu.theme.accent, "#ff8800");
        assert_eq!(menu.theme.hotkey, "#00ff00");
        assert_eq!(menu.theme.hint, "#112233");
    }

    #[test]
    fn rejects_unknown_theme_preset_and_field() {
        let bad_preset = r##"
[theme]
preset = "vaporwave"

[[entries]]
label = "test"
command = "true"
key = "t"
"##;
        assert!(parse(bad_preset)
            .unwrap_err()
            .contains("unknown theme preset"));

        let bad_field = r##"
[theme]
sparkle = "#ffffff"

[[entries]]
label = "test"
command = "true"
key = "t"
"##;
        assert!(parse(bad_field).is_err());
    }

    #[test]
    fn rejects_unsafe_theme_colour() {
        let src = r##"
[theme]
accent = "#fff\"<"

[[entries]]
label = "test"
command = "true"
key = "t"
"##;
        assert!(parse(src).unwrap_err().contains("theme colour"));
    }
}
