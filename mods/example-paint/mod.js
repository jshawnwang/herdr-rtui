// example-paint — GPUI PathBuilder/paint_path, auto-routed
// to canvas (route B, #172): kitty pixels in kitty
// terminals, braille fallback (refs #513). Written the
// upstream herdr-app
// way: PathBuilder.fill()/stroke() chains + window.paint_path,
// percent and px coords, curves, a gradient Background. hr
// captures the commands as data and rasterizes them on the
// route A canvas backend (uniform-scale letterbox, fill +
// stroke; gradients degrade to their first color).
//
// Which example do you want? This one (B) is the convenient
// path: upstream-shaped, so herdr-app mods port unchanged.
// mods/example-canvas (A) is the beautiful path: declarative
// per-shape color, normalized coords, aspect-corrected
// circles, predictable height/title — finer control in cells.
// New hr-native mods wanting beauty/control prefer canvas();
// porting upstream mods use this auto-route.
//
// Run: cargo run -p herdr-rtui -- --mod mods/example-paint/mod.js
import { View, div, PathBuilder, Background } from "gpui-kit";
import { v_flex, Button } from "gpui-base";

export default class PaintExample extends View {
  init(props, cx) {
    this.ticks = 0;
    setInterval(() => { this.ticks++; cx.notify(); }, 1000);
  }

  render(cx) {
    // Sun disc (percent coords, curve-flattened circle) with a
    // gradient Background — braille keeps the first color.
    const sun = PathBuilder.fill().add_circle("78%", "27%", 13).build();
    // Sun rays: one stroke builder, several subpaths.
    const rays = PathBuilder.stroke(3)
      .move_to("78%", "6%").line_to("78%", "11%")
      .move_to("60%", "27%").line_to("65%", "27%")
      .move_to("91%", "27%").line_to("96%", "27%")
      .move_to("65%", "14%").line_to("69%", "18%")
      .move_to("87%", "36%").line_to("91%", "40%")
      .build();
    // Cloud: stroked quadratic curves (percent coords).
    const cloud = PathBuilder.stroke(3)
      .move_to("8%", "24%")
      .curve_to("16%", "12%", "27%", "20%")
      .curve_to("36%", "27%", "44%", "21%")
      .build();
    // Mountains: filled polygon with a curved saddle.
    const mountains = PathBuilder.fill()
      .move_to("0%", "80%")
      .line_to("28%", "42%")
      .curve_to("42%", "64%", "58%", "46%")
      .line_to("82%", "66%")
      .line_to("100%", "80%")
      .close()
      .build();
    // Lake: filled shape, wavy top edge.
    const lake = PathBuilder.fill()
      .move_to("0%", "82%")
      .curve_to("25%", "76%", "50%", "82%")
      .curve_to("75%", "88%", "100%", "82%")
      .line_to("100%", "100%")
      .line_to("0%", "100%")
      .close()
      .build();
    // Frame + trail in px coords (100x100 design space, so the
    // px bounding-box viewport aligns with the percent scene).
    const frame = PathBuilder.stroke(2)
      .add_rect(2, 2, 96, 96)
      .move_to(44, 98).line_to(51, 86).line_to(47, 76)
      .build();

    return v_flex()
      .p(8)
      .gap(8)
      .child(div().font_semibold().child("paint scene"))
      // Consecutive paint_path siblings overlay in one canvas
      // node, z-order = call order.
      .child(window.paint_path(sun,
        Background.linear_gradient(90, "#ffc440", "#ff5555")))
      .child(window.paint_path(rays, Background.solid("#ffc440")))
      .child(window.paint_path(cloud, Background.solid("#e8ecf4")))
      .child(window.paint_path(mountains, Background.solid("#2e7d5f")))
      .child(window.paint_path(lake, Background.solid("#1d4e89")))
      .child(window.paint_path(frame, Background.solid("#8fa3bf")))
      .child(div().child("PathBuilder + paint_path"))
      .child(div().child("ticks " + this.ticks + " · kitty/braille auto"))
      .child(v_flex().gap(8)
        .child(Button.new("paint-refresh").on_click((_e, cx) => cx.notify())
          .child("Refresh (r)"))
        .child(Button.new("paint-close")
          .on_click((_e, cx) => { if (cx.close) cx.close(); })
          .child("Close")));
  }
}
