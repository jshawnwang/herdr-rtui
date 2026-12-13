// Example ratatui-shell mod — real JS ES module, evaluated by
// QuickJS. Import style, herdr-app fashion:
//   import { terminals, source, live } from "herdr";
//   import { v_flex, text, pty_pane, ... } from "ratatui-shell";
// ("gpui-kit" / "gpui-base" are aliases for the builders, and
// relative imports like "./helper.js" work too — see
// mods/example-imports/. The old builder globals + `herdr` global
// still work, as does a plain JSON tree, incl.
// --no-default-features builds, where imports are unavailable.)
// Buttons are clickable ("refresh" / "quit" actions); keyboard
// r/q also work. Click a terminal in the sidebar (or the
// terminal pane below) to type there; Enter sends a
// line, Esc unfocuses. Edit + save while herdr-rtui runs: it
// hot-reloads.
import { terminals, source } from "herdr";
import { v_flex, h_flex, text, paragraph, button, list } from "ratatui-shell";

export default v_flex([
  text("herdr-rtui — character cells, no GPU"),
  paragraph(
    "prefix+Tab focus, j/k select in Sidebar, Enter terminal, prefix+Esc back. Source: " + source(),
    { weight: 1 }
  ),
  // No second terminal view here (#68): the ONE terminal pane
  // is the host pane below this mod ("terminal: ... — type
  // here"). A pty_pane() copy inside the mod made clicks land
  // in the mod while typing went to the pane below.
  paragraph(
    "↓ The terminal pane below is where you type: click a terminal (left) or that pane, type, Enter sends. " +
      terminals().length + " terminal(s) connected.",
    { weight: 3 }
  ),
  h_flex(
    [button("Refresh (r)", "refresh"), button("Quit (Ctrl+B q)", "quit")],
    { gap: 1 }
  ),
  list(
    [
      "test against a real hc",
    ],
    { title: " next ", weight: 2 }
  ),
]);
