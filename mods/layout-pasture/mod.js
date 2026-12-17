// layout-pasture — preset 5 "Pasture": agents as sheep in a
// field. Working sheep graze, blocked sheep stare at the fence,
// idle sheep nap. Playful, but every sheep is a real agent and
// the fence line is the real status count.
// Pair with layouts/pasture.json; run standalone:
//   herdr-rtui --demo --mod mods/layout-pasture/mod.js
import { agents, source, live, theme } from "herdr";
import { v_flex, h_flex, div, text, paragraph, button } from "ratatui-shell";

// #163: prefix+n new space, prefix+, rename (tab cycle Alt+Left/Right); terminal
// selection uses unreserved prefix+down/up.
export const hotkeys = { "prefix+down": "select_next", "prefix+up": "select_prev" };

const MOOD = {
  working: ["grazing", "o.o  munch munch"],
  blocked: ["at the fence", "O.O  baa? (needs you)"],
  idle: ["napping", "-.-  z z z"],
  done: ["back in the barn", "^.^  done"],
};

export default function render() {
  const t = theme();
  const rows = agents();
  const count = (s) => rows.filter((a) => a.status === s).length;
  const dot = { working: t.working, blocked: t.blocked, done: t.done, idle: t.idle };
  const sheep = (a) => {
    const [mood, face] = MOOD[a.status] || MOOD.idle;
    return div([
      paragraph(
        "  __\n" +
        " (o o) " + (a.focused ? "<- selected" : "") + "\n" +
        "  \\_/  " + face + "\n" +
        `${a.title} — ${a.status} · ${mood}`,
        { fg: dot[a.status] || t.muted, bold: a.focused }),
    ], { title: ` sheep ${a.tab} `, padding: 0, weight: 1 });
  };
  const field = [];
  for (let i = 0; i < rows.length; i += 2) {
    const pair = rows.slice(i, i + 2).map(sheep);
    if (pair.length === 1) pair.push(div([
      paragraph("  .  .  .\n empty grass", { fg: t.dim }),
    ], { title: " grass ", padding: 1, weight: 1 }));
    field.push(h_flex(pair, { gap: 1, weight: 6 }));
  }
  return v_flex([
    text("5 · Pasture — count your sheep (agents)", { bold: true, fg: t.working }),
    paragraph("~ ~ ~ grass ~ ~ ~  " +
      `${count("working")} grazing · ${count("blocked")} at the fence · ` +
      `${count("idle")} napping · ${count("done")} in the barn`,
      { fg: t.muted }),
    ...(field.length ? field
      : [paragraph("an empty field — no agents yet. Start one in hc and a sheep appears.",
          { fg: t.muted })]),
    paragraph("╪═╪═╪═ fence ╪═╪═╪═  " + (live() ? "hc live" : source()) +
      " · j/k picks a sheep", { fg: t.dim }),
    h_flex([button("Refresh (r)", "refresh"), button("Close", "close")], { gap: 2 }),
  ], { gap: 1 });
}
