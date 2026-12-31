// example-plan — publish plan items to the web Plan page.
// Shows the generic mod -> web bridge (refs #794):
// herdr.webPublish(items, {ttlSecs}) replaces this mod's
// items by stable id, the daemon brain renders them at
// /plan grouped by column and stamps source/time. The
// refresh action is a declared action: a web click
// resolves webWaitAction, this mod acks with
// webAckAction, one click wins. Items are labelled
// fixture — this example knows no real tracker.
// Run: cargo run -p herdr-rtui -- --mod mods/example-plan/mod.js
// then open the web dashboard (menu) -> plan.
import { live, setBadge, webPublish, webWaitAction, webAckAction } from "herdr";
import { v_flex, text, paragraph, button } from "ratatui-shell";

let status = live() ? "publishing fixture items…" : "demo: web publish needs live hc";
let generation = 0;

function fixtureItems(gen) {
  return [
    {
      id: "example-plan-1",
      title: "Fixture: review the plan page",
      column: "needs-you",
      space: "example",
      provider: "fixture",
      labels: ["fixture"],
      body: "Published by example-plan, generation " + gen + ".",
      actions: [{ kind: "refresh", label: "refresh" }],
    },
    {
      id: "example-plan-2",
      title: "Fixture: doing item",
      column: "doing",
      space: "example",
      provider: "fixture",
      labels: ["fixture"],
    },
    {
      id: "example-plan-3",
      title: "Fixture: next item",
      column: "next",
      space: "example",
      provider: "fixture",
      labels: ["fixture"],
    },
  ];
}

async function publish() {
  generation++;
  const reply = await webPublish(fixtureItems(generation), {
    ttlSecs: 300,
    note: "fixture items from example-plan",
  });
  status = "published " + reply.count + " fixture items (generation " +
    generation + ") — open web dashboard -> plan";
  setBadge("!1");
  // Wait for the declared refresh click, ack it, republish.
  try {
    const action = await webWaitAction("example-plan-1", 290000);
    await webAckAction("example-plan-1");
    status = "refresh clicked by " + (action.actor || "web") + "; republishing…";
    publish().catch((e) => { status = "publish failed: " + e.message; });
  } catch (e) {
    // Timeout/expired is named, never silently live: the
    // ttl lapses and the brain marks the items stale.
    status = "wait ended: " + e.message;
  }
}

let started = false;

export default function render() {
  // live() is only true once the host feeds real data;
  // start publishing on the first live render.
  if (!started && live()) {
    started = true;
    publish().catch((e) => { status = "publish failed: " + e.message; });
  }
  return v_flex([
    text("plan — publish items to the web Plan page", { bold: true }),
    paragraph(status),
    paragraph(
      "Needs-you / Doing / Next fixture items render at /plan; " +
      "the refresh button there round-trips back to this mod."),
    button("Close", "close"),
  ], { gap: 1 });
}
