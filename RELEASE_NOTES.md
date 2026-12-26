# Releases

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
