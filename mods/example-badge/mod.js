// example-badge — a mod changes its status-bar icon.
// Shows: herdr.setBadge(text) (upstream badge API; in
// herdr-rtui the badge is a status-bar slot, refs #355),
// paired with a mod hotkey. Click Cycle or press
// prefix+. to step the badge ○ -> ● -> ! -> cleared.
// Clicking the badge in the status bar focuses this mod;
// hover names the mod, the badge, and the hotkey.
// Semantic glyphs are coloured (! amber, ● green, ○ dim);
// setBadge(null) clears; last call wins across mods;
// closing this mod clears its badge (a pinned mod's
// badge is retained on its pinned button, refs #557).
// Run: cargo run -p herdr-rtui -- --mod mods/example-badge/mod.js
import { action, setBadge } from "herdr";
import { v_flex, text, paragraph, button } from "ratatui-shell";

const STATES = ["○", "●", "!", ""];
let i = 0;

function cycle() {
  i = (i + 1) % STATES.length;
  setBadge(STATES[i] || null);
}

action("badge_cycle", cycle);
export const hotkeys = { "prefix+.": "badge_cycle" };

// Set at load, then only when it changes (upstream
// guidance) — not on every render.
setBadge(STATES[0]);

export default function render() {
  const badge = STATES[i] || "(cleared)";
  return v_flex([
    text("badge — status-bar icon", { bold: true }),
    paragraph("badge: " + badge + "  (○ idle · ● working · ! needs you)"),
    paragraph(
      "Click Cycle or press prefix+. : ○ -> ● -> ! -> cleared. " +
      "The badge sits in the status bar, left of the ≡ menu; " +
      "click it to focus this mod, hover to see its name + hotkey."),
    button("Cycle badge", "badge_cycle"),
    button("Close", "close"),
  ], { gap: 1 });
}
