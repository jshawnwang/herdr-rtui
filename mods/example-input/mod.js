// example-input — real text fields in a mod: two
// single-line Inputs + one multiline Textarea (Enter =
// newline, Ctrl+Enter submits).
// Shows: InputState/Input, click-to-focus (opening the mod
// never steals typing from the pane), Tab/Shift+Tab cycle,
// Esc back to the pane, change on every edit, submit on
// Enter. Written the herdr-app way (gpui-kit/gpui-base +
// theme()), so the same file installs in herdr-app (rename
// mod.js to main.js) and runs here in cells.
// Run: cargo run -p herdr-rtui -- --mod mods/example-input/mod.js
import { View, div } from "gpui-kit";
import { v_flex, Button, Input, InputState, Textarea, TextareaState } from "gpui-base";
import { theme } from "herdr";

export default class InputExample extends View {
  init(props, cx) {
    this.filter = InputState.new({ placeholder: "filter…" });
    this.name = InputState.new({ placeholder: "your name" });
    this.msg = TextareaState.new({ placeholder: "message…", rows: 3 });
    this.changes = 0;
    this.submitted = "";
    // herdr-app handler shape: (payload, cx); read the
    // value from the state, payload carries submit flags.
    this.filter.on("change", (_e, cx) => { this.changes++; cx.notify(); });
    this.filter.on("submit", (_e, cx) => {
      this.submitted = "filter: " + this.filter.value();
      cx.notify();
    });
    this.name.on("submit", (_e, cx) => {
      this.submitted = "hello, " + this.name.value();
      this.name.set_value("");
      cx.notify();
    });
    this.msg.on("change", (_e, cx) => { this.changes++; cx.notify(); });
    this.msg.on("submit", (_e, cx) => {
      const lines = this.msg.value().split("\n").length;
      this.submitted = "sent " + lines + (lines === 1 ? " line" : " lines");
      this.msg.set_value("");
      cx.notify();
    });
  }

  render(cx) {
    const t = theme();
    return v_flex().p(16).gap(12).bg(t.background)
      .child(div().font_semibold().text_size(16)
        .text_color(t.foreground).child("input"))
      .child(div().text_size(12).text_color(t.muted)
        .child("click field · Tab · Esc pane"))
      .child(Input.new(this.filter))
      .child(Input.new(this.name))
      .child(Textarea.new(this.msg))
      .child(div().text_size(12).text_color(t.muted)
        .child("changes: " + this.changes))
      .child(div().text_size(12).text_color(t.muted)
        .child(this.submitted || "Enter submits"))
      .child(Button.new("example-input-focus")
        .px(12).py(6).bg(t.raised)
        .on_click((_e, cx) => { this.filter.focus(); cx.notify(); })
        .child("Focus filter"));
  }
}
