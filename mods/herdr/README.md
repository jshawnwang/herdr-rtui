# herdr (dashboard mod)

A functional dashboard mod: live hc status, agent
counts/table, key hints, and a **[ Report issue ]** button
(host-handled: copies the prefilled issue URL with
diagnostics and opens it — the same button is always in the
tab bar, and `prefix+i` does the same from any mod).

Not shown by default (#195): the default frame is sidebar +
terminal only. Open it from the mod picker (`prefix+m`), run
`herdr-rtui --mod herdr`, or set `"mod": "herdr"` in
settings.json to dock it at startup. It docks on the right
at 52 columns (`place`/`size` in mod.json); `{`/`}` or
dragging the separator resizes it, and the picker None row
(or re-selecting it) closes it.
