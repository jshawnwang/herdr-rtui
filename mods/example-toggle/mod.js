// example-toggle — an on/off switch from a Button.
// Shows: boolean state, label + color follow the state,
// cx.notify() re-render. Built from Button on purpose:
// rtui's gpui-base Checkbox/Switch are button-shaped cell
// approximations and their upstream props are not verified
// here, so this example teaches the state pattern with an
// API that is verified in both apps (gpui-kit/gpui-base +
// theme()). Installs in herdr-app too (rename mod.js to
// main.js); click-only, like example-button.
// Run: cargo run -p herdr-rtui -- --mod mods/example-toggle/mod.js
import { View, div } from "gpui-kit";
import { v_flex, Button } from "gpui-base";
import { theme } from "herdr";

export default class ToggleExample extends View {
  init(props, cx) {
    this.on = false;
  }

  render(cx) {
    const t = theme();
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().text_size(16)
        .text_color(t.foreground).child("toggle"))
      .child(div().text_size(12)
        .text_color(this.on ? t.working : t.muted)
        .child("state: " + (this.on ? "ON" : "OFF")))
      .child(Button.new("example-toggle")
        .px(12).py(6).bg(this.on ? t.selected : t.raised)
        .on_click((_e, cx) => { this.on = !this.on; cx.notify(); })
        .child((this.on ? "[x] " : "[ ] ") + "notifications"));
  }
}
