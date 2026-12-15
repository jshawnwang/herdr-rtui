# Gameboy demo 🎮

A killer demo, just for fun: real Game Boy games running
inside Herdr. Libbet and the Magic Floor by default, Tobu
Tobu Girl one tap away (Game button). Attract mode plays
itself; tap the joypad chips for a short press.

Not an emulator product: no ROM loading, no sound, no
saves, and honest slow-motion (header shows ms/frame and
~fps/60). No commercial ROMs — both games are free
homebrew, embedded with licenses included.

## Install in herdr-app

Copy `mods/gameboy/` to `~/.config/herdr-app/mods/gameboy/`
(entry is already `main.js`), then open it as a pane.
Verified with herdr-app 0.1.21 (`herdr-app check` passed,
GUI screenshot in preview.png).

## Also try herdr-rtui

The same mod runs in
[herdr-rtui](https://github.com/jshawnwang/herdr-rtui), a
lightweight terminal UI for herdr-core — static musl
binary, bundled core, much lighter on headless / no-GPU
machines, same mod pattern. Try it in the browser:
https://jshawnwang.github.io/herdr-rtui/try.html
or grab a build from the repo. Issues and ideas welcome!

In herdr-rtui the screen renders as braille in the right
dock; in herdr-app as painted rects on dark mint.

## Credits / licenses

- Core: roblouie/gameboy-emulator (ISC), vendored subset
  with patches in `mods/gameboy/vendor/`.
- Libbet and the Magic Floor © Damian Yerrick (zlib).
- Tobu Tobu Girl © Tangram Games (code MIT, assets
  CC BY 4.0).
- License texts ship beside the ROMs in `mods/gameboy/`.
