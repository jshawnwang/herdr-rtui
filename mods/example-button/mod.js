// example-button — the smallest clickable mod.
// Shows: one gpui-base Button, .on_click(fn) state change,
// cx.notify() re-render. Written the herdr-app way
// (gpui-kit/gpui-base + theme()), so the same file installs
// in herdr-app (rename mod.js to main.js) and runs here in
// cells. Click the button; the count and label change.
// No keyboard path: rtui does not deliver keystrokes into
// JS mods yet, so this example is click-only, honestly.
// Run: cargo run -p herdr-rtui -- --mod mods/example-button/mod.js
import { View, div } from "gpui-kit";
import { v_flex, Button } from "gpui-base";
import { theme } from "herdr";

export default class ButtonExample extends View {
  init(props, cx) {
    this.clicks = 0;
  }

  render(cx) {
    const t = theme();
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().text_size(16)
        .text_color(t.foreground).child("button"))
      .child(div().text_size(12).text_color(t.muted)
        .child("clicked " + this.clicks + " time(s)"))
      .child(Button.new("example-button")
        .px(12).py(6).bg(t.raised)
        .on_click((_e, cx) => { this.clicks++; cx.notify(); })
        .child(this.clicks === 0 ? "Click me" : "Click again"));
  }
}
