# rstl-pick

compact fuzzy-search picker for launching terminal apps of the
[`rstl.sway`](https://github.com/arozoid/rstl.sway) rice.

type in the separate search box to filter the entry list, use arrow keys or
`j`/`k` to move through matches, and press `enter` to run. editing the query
always selects the first matching entry. the search input stays focused while
the selected entry is highlighted in the list, and the footer hints sit below
the picker box. pressing a configured entry key launches that entry
immediately, and `q` or `esc` quits. the picker is rendered by
[`ratl`](https://github.com/arozoid/ratl) >= 1.5.0 (with fallbacks for older
releases), so it uses ratl's normal keyboard/mouse behavior. entries whose
program is not installed on the system are hidden from the list.

## configuration

the picker is defined by a TOML file; every launched program, key binding, and
even the menu itself is yours to personalize.

- default config: `${XDG_CONFIG_HOME:-~/.config}/rstl-pick/config.toml`
- override with `-C <path>` / `--config <path>` (also `-C=path` / `--config=path`)
- when the file does not exist, rstl-pick writes the default menu there and
  uses it; a malformed file is rejected with an error

programs are found by searching every directory on `PATH`. the standard
per-user install directories -- `~/.local/bin`, `~/bin`, and `$CARGO_HOME/bin`
(default `~/.cargo/bin`) -- are added to the front of `PATH` at startup, because
sway hands the picker a minimal system `PATH` rather than the one a login shell
builds. this is what lets apps installed for the current user show up and run.

each `[[entries]]` block is one row. the defaults (written on first run):

- `nmtui`: network
- `wiremix`: audio
- `clipse`: clipboard
- `bluetui`: bluetooth
- `latuicon`: icons (the picked icon is copied to the clipboard via
  `wl-copy`, falling back to `xclip`/`xsel`)
- `spf` / `rovr` / `lf`: files (runs the first of them that is installed,
  in that order; `spf` is the superfile binary)
- `rparted`: partition (`g`)
- `eva`: calculator
- `kew`: music
- `chroncal`: calendar

top-level options (before the `[[entries]]` blocks):

| field     | meaning |
|-----------|---------|
| `display` | how many rows the picker shows at once before the list scrolls (default 9) |
| `border`  | picker box border style: `square`, `curved` (default), `double`, `thick`, `dashed`, `curved_dashed`, `triple`, `quadruple`, `heavy_dashed`, `heavy_triple`, `heavy_quadruple`, `left`, or `none` |

`plain` and `rounded` are accepted as aliases for `square` and `curved`.
older `ratl` releases without the newer dashed styles fall back to a rounded
border.

optional `[theme]` table:

set `preset` to `forest`, `dark` (`slate`), `catppuccin` (`mocha`), `nord`,
`light`, or `mono` (`high_contrast`), then override any individual colour:
`foreground`, `background`, `label`, `muted`, `border`, `title`, `accent`,
`focus_foreground`, `focus_background`, `input_foreground`, `input_background`,
`danger`, `error`, `hotkey`, and `hint`. the picker layout uses
`input_background` so the card matches the search box and entry list.

list rows align labels and hints into columns. with `ratl` >= 1.6.0, `hotkey`
colours bold entry keys, `label` colours entry labels (brighter by default),
and `hint` colours the hints (slightly greener by default) via inline `<color>`
markup. older `ratl` releases receive aligned plain rows without markup tags.

fields, per entry:

| field     | meaning |
|-----------|---------|
| `label`   | shown in the list |
| `key`     | one character; press it in the picker to launch this entry (`q`/`j`/`k` are reserved) |
| `command` | shell command run when the row is picked |
| `hint`    | short text next to the label (optional, defaults to the command) |
| `mode`    | `"normal"` runs the command, `"clipboard"` copies its stdout to the clipboard instead |
| `needs`   | optional list of programs; the row hides unless one is installed |

example:

```toml
[[entries]]
label = "ping tool"
command = "gping"
key = "g"
needs = ["gping"]

[[entries]]
label = "password"
command = "pass show work/laptop"
key = "p"
mode = "clipboard"
```