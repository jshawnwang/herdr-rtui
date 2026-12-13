import { View, div } from "gpui-kit";
import { label } from "./helper.js";
import { state } from "./shared.js";

export default class AsyncMod extends View {
  async init(props, cx) {
    this.title = props.title;
    this.msg = "waiting";
    cx.spawn(async (cx) => {
      await cx.sleep(100);
      this.msg = "awake";
      cx.notify();
    });
  }
  render() {
    return div().child(this.title + " " + label() + " same=" + (state.evals === 1) + " " + this.msg);
  }
}
