// Legacy herdr hotkeys, as a mod.
//
// Legacy herdr (the TUI, herdrdev/herdr) uses a tmux-like prefix
// mode: default prefix ctrl+b, then a key. Defaults verified
// 2026-12-11 against herdrdev/herdr master
// src/config/model.rs (KeysConfig::default) and
// docs/next/website/src/content/docs/configuration.mdx:
//   prefix+q detach, prefix+n/p next/previous tab,
//   prefix+1..9 switch tab, prefix+h/j/k/l pane focus,
//   prefix+tab / prefix+shift+tab cycle pane,
//   prefix+v split vertical, prefix+minus split horizontal,
//   prefix+x close pane, prefix+shift+x close tab,
//   prefix+z zoom, prefix+b toggle sidebar, prefix+? help,
//   prefix+s settings, prefix+r resize mode,
//   prefix+shift+r reload config, prefix+c new tab
//   (rtui #427: stack on = new pane in same tab),
//   prefix+w workspace picker, prefix+g session navigator.
//
// Only bindings with an rtui equivalent are registered below.
// Tabs (#97/#427) are real: prefix+c new pane in stack
// (stack off: new tab; menu/tab.new always a real tab),
// prefix+n new space (#459; tab cycle Alt+Left/Right),
// prefix+, rename space, prefix+1..9 select, prefix+x close
// split pane else tab (terminal keeps running), click a
// tab to switch. Splits (#78): prefix+v beside,
// prefix+minus below (demo mode
// adds a labelled demo pane). The rest (close, zoom,
// workspace, pickers, resize, settings) have no rtui action
// yet and are listed in the panel, not silently dropped.
//
// Config: settings.json "prefix" changes the prefix key;
// "hotkeys": false disables mod hotkeys entirely, and
// "hotkeys": {"remap": {"prefix+q": "refresh"},
//             "disable": ["prefix+b"]} remaps/disables singles.
// keys.json bindings win conflicts over these.

import { terminals, source } from "herdr";
import { v_flex, div, paragraph, table } from "ratatui-shell";

// #163: every legacy prefix key is in hr's core prefix
// table now (q/n/,/1..9/hjkl spatial/tab cycle/b/?/shift+r/
// c/x/v/-/m/shift+l), and core beats mods — registering them here
// would only shadow. This mod is now the panel that lists
// the core table; it binds nothing itself.
export const hotkeys = {};
const CORE_KEYS = [
  ["prefix+q", "quit"], ["prefix+n", "space_new"],
  ["prefix+,", "space_rename"],
  ["prefix+1..9", "tab_select"], ["prefix+h/j/k/l", "spatial focus"],
  ["prefix+tab/shift+tab", "cycle focus"], ["prefix+b", "toggle_sidebar"],
  ["prefix+?", "help"], ["prefix+shift+r", "reload_config"],
  ["prefix+c", "new_tab_or_stack_pane"],
  ["prefix+x/shift+x", "close_tab (split else tab, not mod)"],
  ["prefix+v", "split_vertical"],
  ["prefix+minus", "split_horizontal"], ["prefix+g", "locked_toggle"],
  ["prefix+esc/enter", "unfocus/focus"],
  ["prefix+m", "mod_picker"], ["prefix+shift+l", "layout_switch"],
];

const UNSUPPORTED = [
  "prefix+z zoom",
  "prefix+w workspace picker, prefix+s settings (prefix+g is locked toggle in hr),",
  "prefix+r resize mode, prefix+e scrollback, prefix+[ copy mode",
];

export default function render() {
  const rows = CORE_KEYS;
  return v_flex([
    paragraph("legacy herdr hotkeys (prefix = ctrl+b by default)"),
    paragraph("source: " + source() + " · terminals: " + terminals().length),
    div([table([["key", "action"], ...rows])], { weight: 5 }),
    paragraph("no rtui equivalent yet: " + UNSUPPORTED.join("; ")),
  ]);
}
