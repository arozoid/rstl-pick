# Releases

`$ rstl-pick v2.7.5`

this release makes the picker card background match the search box and entry list.

fixes:
- the picker layout now uses `input_background`, so the outer card and padding share the background of the list and input panels

https://github.com/arozoid/rstl-pick/compare/v2.7.4...v2.7.5

`$ rstl-pick v2.7.4`

this release returns to the picker after a launched entry exits instead of quitting the picker.

fixes:
- quitting a launched entry (such as `rparted`) returns to `rstl-pick` with that entry still selected; only `q`, `esc`, or cancelling exits the picker

https://github.com/arozoid/rstl-pick/compare/v2.7.3...v2.7.4

`$ rstl-pick v2.7.3`

this release adds aligned list columns, `<color>` markup styling, configurable themes, and `rparted` in the default config.

features:
- list labels and hints align into consistent columns
- with `ratl` >= 1.6.0, entry hotkeys render bold in `hotkey`, labels render brighter in `label`, and hints render slightly greener in `hint` via `<color>` markup; older `ratl` releases fall back to plain aligned rows
- new `[theme]` table supports presets (`forest`, `dark`, `catppuccin`, `nord`, `light`, `mono`) and per-field overrides including `hotkey` and `hint`
- default config adds `partition` (`rparted`, hotkey `g`)
- picker cards center against the full terminal dimensions on `ratl` >= 1.6.0

https://github.com/arozoid/rstl-pick/compare/v2.7.2...v2.7.3

`$ rstl-pick v2.7.2`

this release adds a one-row margin between the search bar and the entry list.

changes:
- add a single blank row between the search box and the picker list

https://github.com/arozoid/rstl-pick/compare/v2.7.1...v2.7.2

`$ rstl-pick v2.7.1`

this release fixes picker shortcuts when an entry uses the `f` key and keeps the remaining shortcuts working with older `ratl` releases.

fixes:
- pressing an entry's configured `f` key now launches it with `ratl` >= 1.5.1 instead of all hotkeys being dropped after an `unknown hotkey "f"` validation error
- when `ratl` rejects one hotkey, the fallback removes only that binding and keeps the other entry keys, `j`/`k`, and `q` working

https://github.com/arozoid/rstl-pick/compare/v2.7.0...v2.7.1

`$ rstl-pick v2.7.0`

this release moves the picker hints outside the box, keeps the first match selected while filtering, and adds configurable border styles.

features:
- picker hints render on the terminal's bottom row outside the `pick` card through ratl's top-level footer support
- new top-level `border` config option: `square`/`plain`, `curved`/`rounded`, `double`, `thick`, `dashed`, `curved_dashed`, `triple`, `quadruple`, `heavy_dashed`, `heavy_triple`, `heavy_quadruple`, `left`, or `none` (default `curved`)
- typing or deleting in the search box always selects the first visible match, even when the filtered order does not change
- fallbacks keep older `ratl` releases working with earlier border styles and inline hints

https://github.com/arozoid/rstl-pick/compare/v2.6.0...v2.7.0

`$ rstl-pick v2.6.0`

this release restores the pre-ratl picker feel: plain search box, focused input, highlighted list, spacing above the hints, and config-key shortcuts.

features:
- pressing an entry's configured key launches it immediately instead of typing into the search box (`while-typing` hotkeys in `ratl` >= 1.4.0)
- `j`/`k` move between list entries, and `tab`/`shift+tab` keep focus on the search input
- `q` quits the picker, alongside `esc`

fixes:
- the search input stays focused with its plain border and no focus highlight, while the selected entry gets the highlight and arrow marker in the list
- a blank row separates the entry list from the footer hints
- cancelling the picker exits quietly instead of printing the dialog JSON

https://github.com/arozoid/rstl-pick/compare/v2.5.1...v2.6.0

`$ rstl-pick v2.5.1`

this release removes the extra border around the entry list.

fixes:
- the entry list has no surrounding border, matching the older picker layout

https://github.com/arozoid/rstl-pick/compare/v2.5.0...v2.5.1

`$ rstl-pick v2.5.0`

this release brings back the separate search box and entry list layout.

features:
- the search input and entry list are now separate, independently styled elements (`text.filter` in `ratl` >= 1.3.3)
- typing filters the list, arrow keys move through matches, and `enter` runs the first visible match
- `activation: "immediate"` lets a mouse click on an entry launch it right away
- falls back to `ratl` 1.2.0 searchable boxes and 1.1.0 plain lists when `text.filter` is unavailable

https://github.com/arozoid/rstl-pick/compare/v2.4.0...v2.5.0

`$ rstl-pick v2.4.0`

this release ports the picker to ratl.

features:
- the picker UI is rendered through `ratl`, using a searchable select list
- config parsing, `needs` filtering, clipboard mode, and command launching are preserved

changes:
- requires `ratl` at runtime for the interactive picker UI

https://github.com/arozoid/rstl-pick/compare/v2.3.0...v2.4.0
