// paint-clock — analog clock written the herdr-app way:
// GPUI PathBuilder + window.paint_path from "gpui-kit", a
// View class ticking via cx.notify(). The same mod installs
// in both apps:
//
//   herdr-app: copy this directory to
//     ~/.config/herdr-app/mods/paint-clock/, rename mod.js
//     to main.js (upstream canonical entry), keep mod.json.
//     Renders as native vector art.
//   herdr-rtui: bundled; open it from the mod picker
//     (prefix+m) or run
//     cargo run -p herdr-rtui -- --mod mods/paint-clock/mod.js
//     PathBuilder commands are captured and auto-routed to
//     the braille canvas backend (route B, #172):
//     uniform-scale letterbox, one fg per braille cell (last
//     shape painted wins a shared cell). Approximated, not
//     pixel-identical.
//
// Why not canvas()? canvas() is an rtui extension, not a
// herdr-app API — a canvas() clock would not install in
// herdr-app. Why not braille-clock? That one draws braille
// text rows in JS (rtui overlay, one color per row, hands
// share the face color). This is the second clock version:
// paint_path per hand, so hour/minute/second each get
// their own color in both apps.
//
// Manifest is valid in both: place "right", size 320
// (320px upstream; rtui reads manifest size over 100 as
// upstream pixels, ~10px per cell, so a 32-cell dock). No
// overlay declaration: docked in both, no overlay parity
// claimed. All face geometry is percent coords in a
// 100x100 design space, so every paint_path call shares
// one viewport and the hands stay registered on the rim
// under rtui's letterbox; solid Backgrounds only (rtui
// degrades gradients to their first color).
import { View, div, PathBuilder, Background } from "gpui-kit";
import { v_flex, Button } from "gpui-base";

const pad = (n) => String(n).padStart(2, "0");
// Percent point at `deg` clockwise from 12 o'clock, radius
// `r` (percent units), center 50/50 — like a real hand.
const at = (deg, r) => {
  const t = (deg * Math.PI) / 180;
  return [`${50 + r * Math.sin(t)}%`, `${50 - r * Math.cos(t)}%`];
};
const hand = (deg, r, width) => {
  const [x, y] = at(deg, r);
  return PathBuilder.stroke(width).move_to("50%", "50%").line_to(x, y).build();
};

export default class PaintClock extends View {
  init(props, cx) {
    this.ticks = 0;
    setInterval(() => { this.ticks++; cx.notify(); }, 1000);
  }

  render(cx) {
    const now = new Date();
    const clock = `${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
    const s = now.getSeconds() + now.getMilliseconds() / 1000;
    const m = now.getMinutes() + s / 60;
    const h = (now.getHours() % 12) + m / 60;

    const rim = PathBuilder.stroke(2).add_circle("50%", "50%", 46).build();
    let ticks = PathBuilder.stroke(2);
    for (let i = 0; i < 12; i++) {
      const [x1, y1] = at(i * 30, 40);
      const [x2, y2] = at(i * 30, 46);
      ticks = ticks.move_to(x1, y1).line_to(x2, y2);
    }
    const hub = PathBuilder.fill().add_circle("50%", "50%", 2.5).build();

    return v_flex()
      .p(8)
      .gap(8)
      .child(div().font_semibold().child("paint clock"))
      // Consecutive paint_path siblings overlay in one
      // canvas node in rtui, z-order = call order: rim and
      // ticks first, hands over them, hub last.
      .child(window.paint_path(rim, Background.solid("#8fa3bf")))
      .child(window.paint_path(ticks.build(), Background.solid("#e8ecf4")))
      .child(window.paint_path(hand(h * 30, 26, 5), Background.solid("#ffc440")))
      .child(window.paint_path(hand(m * 6, 36, 3.5), Background.solid("#00d4ff")))
      .child(window.paint_path(hand(s * 6, 42, 1.5), Background.solid("#ff5555")))
      .child(window.paint_path(hub, Background.solid("#e8ecf4")))
      .child(div().child(clock))
      .child(div().child("PathBuilder clock · ticks " + this.ticks))
      .child(v_flex().gap(8)
        .child(Button.new("paint-clock-refresh").on_click((_e, cx) => cx.notify())
          .child("Refresh"))
        .child(Button.new("paint-clock-quit")
          .on_click((_e, cx) => { if (cx.quit) cx.quit(); })
          .child("Quit (Ctrl+B q)")));
  }
}
