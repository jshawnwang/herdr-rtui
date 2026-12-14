// example-progress — a timer-driven progress bar.
// Shows: setInterval + cx.notify() (state survives host
// refreshes), a bar drawn from block characters, and
// Pause/Reset buttons. Written the herdr-app way
// (gpui-kit/gpui-base + theme()), so it installs in
// herdr-app too (rename mod.js to main.js). The bar fills
// 0-100% over about 10 seconds, then holds at 100%.
// --check/--snapshot show the first frame (0%) and exit.
// Run: cargo run -p herdr-rtui -- --mod mods/example-progress/mod.js
import { View, div } from "gpui-kit";
import { v_flex, h_flex, Button } from "gpui-base";
import { theme } from "herdr";

const WIDTH = 20;

export default class ProgressExample extends View {
  init(props, cx) {
    this.percent = 0;
    this.paused = false;
    setInterval(() => {
      if (!this.paused && this.percent < 100) {
        this.percent += 5;
        cx.notify();
      }
    }, 500);
  }

  render(cx) {
    const t = theme();
    const filled = Math.round((this.percent / 100) * WIDTH);
    const bar = "█".repeat(filled) + "░".repeat(WIDTH - filled);
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().text_size(16)
        .text_color(t.foreground).child("progress"))
      .child(div().text_color(t.accent).child(bar))
      .child(div().text_size(12).text_color(t.muted)
        .child(this.percent + "%" + (this.paused ? " (paused)" : "")))
      .child(h_flex().gap(8)
        .child(Button.new("example-progress-pause")
          .px(12).py(6).bg(t.raised)
          .on_click((_e, cx) => { this.paused = !this.paused; cx.notify(); })
          .child(this.paused ? "Resume" : "Pause"))
        .child(Button.new("example-progress-reset")
          .px(12).py(6).bg(t.raised)
          .on_click((_e, cx) => { this.percent = 0; cx.notify(); })
          .child("Reset")));
  }
}
