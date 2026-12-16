//! Ratatui adapter for the vendored herdr-shell semantic seam
//! (refs #193 PR3).
//!
//! The vendored headless runtime records a mod render into the
//! upstream semantic `SpecArena` / `RenderSnapshot`. This module
//! materializes that description into hr's existing [`UiNode`]
//! tree, so the current Ratatui renderer and hitbox dispatch draw
//! it and route clicks back to the runtime handler ids.
//!
//! Honest scope: `div` / `v_flex` / `h_flex` / text / `Button`
//! plus the closed style-prop set the headless prelude records.
//! Pixel props map to cells approximately and are reported in
//! [`SemanticMod::warnings`]; unsupported components, ops, or
//! props are errors, never silent blanks or no-ops. This is one
//! simple mod path (example-counter), not full upstream engine
//! compatibility.

use crate::UiNode;

#[cfg(feature = "quickjs")]
use herdr_shell::{
    headless_runtime::{HeadlessHost, HeadlessRuntime},
    spec::{SemanticKind, SpecId, SpecOp},
    value::Bridged,
    RenderSnapshot,
};

/// Environment opt-in for the semantic adapter path in
/// `ModWatcher`. Default off: existing loader behavior is
/// unchanged until a user/agent explicitly asks for the seam.
pub const SEMANTIC_ADAPTER_ENV: &str = "HERDR_RTUI_SEMANTIC_ADAPTER";

pub fn semantic_adapter_enabled() -> bool {
    std::env::var(SEMANTIC_ADAPTER_ENV)
        .map(|v| matches!(v.trim(), "1" | "true" | "yes" | "semantic"))
        .unwrap_or(false)
}

/// One mod running through the vendored semantic seam.
#[cfg(feature = "quickjs")]
pub struct SemanticMod {
    runtime: HeadlessRuntime,
    snapshot: RenderSnapshot,
    node: UiNode,
    warnings: Vec<String>,
}

#[cfg(feature = "quickjs")]
impl SemanticMod {
    /// Load a View-subclass mod source through the headless
    /// runtime and materialize its first snapshot.
    pub fn load(name: &str, source: &str) -> Result<Self, String> {
        let mut runtime = HeadlessRuntime::new(HeadlessHost {
            name: name.to_string(),
        })
        .map_err(|e| format!("semantic adapter: {e}"))?;
        let snapshot = runtime
            .load(name, source)
            .map_err(|e| format!("semantic adapter: {e}"))?;
        let (node, warnings) = snapshot_to_ui_node(&snapshot)?;
        Ok(Self {
            runtime,
            snapshot,
            node,
            warnings,
        })
    }

    pub fn node(&self) -> &UiNode {
        &self.node
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn generation(&self) -> u64 {
        self.snapshot.generation()
    }

    /// Dispatch a hitbox action (button id) to the runtime.
    /// Returns true when a handler ran and the tree was
    /// re-materialized; unknown ids are explicit errors.
    pub fn click(&mut self, action: &str) -> Result<bool, String> {
        let snapshot = self
            .runtime
            .click(action)
            .map_err(|e| format!("semantic adapter: {e}"))?;
        let (node, warnings) = snapshot_to_ui_node(&snapshot)?;
        self.snapshot = snapshot;
        self.node = node;
        self.warnings = warnings;
        Ok(true)
    }
}

#[cfg(not(feature = "quickjs"))]
pub struct SemanticMod {
    _private: (),
}

#[cfg(not(feature = "quickjs"))]
impl SemanticMod {
    pub fn load(_name: &str, _source: &str) -> Result<Self, String> {
        Err(
            "semantic adapter requires the quickjs feature (no-QuickJS build)"
                .to_string(),
        )
    }
    pub fn node(&self) -> &UiNode {
        unreachable!("SemanticMod cannot load without quickjs")
    }
    pub fn warnings(&self) -> &[String] {
        &[]
    }
    pub fn generation(&self) -> u64 {
        0
    }
    pub fn click(&mut self, _action: &str) -> Result<bool, String> {
        Err(
            "semantic adapter requires the quickjs feature (no-QuickJS build)"
                .to_string(),
        )
    }
}

/// Materialize a semantic snapshot into a [`UiNode`] tree.
/// Returns the tree plus approximation warnings.
#[cfg(feature = "quickjs")]
pub fn snapshot_to_ui_node(
    snapshot: &RenderSnapshot,
) -> Result<(UiNode, Vec<String>), String> {
    let mut warnings = Vec::new();
    let node = convert(snapshot, snapshot.root(), 0, &mut warnings)?;
    node.validate()?;
    Ok((node, warnings))
}

#[cfg(feature = "quickjs")]
fn px_to_cells(value: f64) -> u16 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    // GPUI px at terminal scale: ~8px per cell horizontally,
    // one text row is ~16px. Padding/gap use the smaller unit
    // so authored spacing stays visible but bounded.
    ((value / 8.0).round() as i64).clamp(0, 4) as u16
}

#[cfg(feature = "quickjs")]
fn convert(
    snapshot: &RenderSnapshot,
    id: SpecId,
    depth: usize,
    warnings: &mut Vec<String>,
) -> Result<UiNode, String> {
    if depth > crate::MAX_TREE_DEPTH {
        return Err("semantic adapter: snapshot tree too deep".to_string());
    }
    let arena = snapshot.arena();
    let spec = arena
        .node(id)
        .ok_or_else(|| format!("semantic adapter: missing spec node {id}"))?;
    let kind = spec
        .semantic_kind()
        .ok_or_else(|| format!("semantic adapter: empty spec node {id}"))?;

    let mut children = Vec::new();
    for child in spec.children() {
        children.push(convert(snapshot, *child, depth + 1, warnings)?);
    }

    let mut node = match &kind {
        SemanticKind::Div => crate::div(children),
        SemanticKind::VFlex => crate::v_flex(children),
        SemanticKind::HFlex => crate::h_flex(children),
        SemanticKind::Text(text) => {
            if !children.is_empty() {
                return Err("semantic adapter: text node with children".to_string());
            }
            crate::text(text.clone())
        }
        SemanticKind::Button(button_id) => {
            let mut label = String::new();
            for child in &children {
                match child.kind.as_str() {
                    "text" => label.push_str(child.text.as_deref().unwrap_or_default()),
                    other => {
                        return Err(format!(
                            "semantic adapter: unsupported Button child {other:?}"
                        ))
                    }
                }
            }
            crate::button(label).on_click(button_id.clone())
        }
        SemanticKind::Unsupported(name) => {
            return Err(format!(
                "semantic adapter: unsupported component {name:?} (not silently dropped)"
            ))
        }
    };

    for op in spec.ops() {
        match op {
            SpecOp::ParamStyle(name, args) => {
                apply_prop(&mut node, name, args.first(), warnings)?;
            }
            SpecOp::Callback(name, _) => {
                if *name != "on_click" {
                    return Err(format!(
                        "semantic adapter: unsupported callback {name:?}"
                    ));
                }
                if node.on_click.is_none() {
                    return Err(
                        "semantic adapter: on_click on non-Button node has no dispatch id"
                            .to_string(),
                    );
                }
            }
            other => {
                return Err(format!(
                    "semantic adapter: unsupported spec op {other:?}"
                ))
            }
        }
    }
    Ok(node)
}

#[cfg(feature = "quickjs")]
fn apply_prop(
    node: &mut UiNode,
    name: &str,
    arg: Option<&Bridged>,
    warnings: &mut Vec<String>,
) -> Result<(), String> {
    let number = |arg: Option<&Bridged>| -> Result<f64, String> {
        match arg {
            Some(Bridged::Number(n)) => Ok(*n),
            _ => Err(format!("semantic adapter: prop {name:?} expects a number")),
        }
    };
    let string = |arg: Option<&Bridged>| -> Result<String, String> {
        match arg {
            Some(Bridged::Str(s)) => Ok(s.clone()),
            _ => Err(format!("semantic adapter: prop {name:?} expects a string")),
        }
    };
    match name {
        "p" => {
            let cells = px_to_cells(number(arg)?);
            // UiNode padding draws a bordered div; only apply
            // where the renderer treats it as inset. Flex
            // padding is approximated by gap-free inset loss,
            // reported rather than hidden.
            if node.kind == "div" {
                node.padding = cells;
            } else if cells > 0 {
                warnings.push(format!(
                    "semantic adapter: {} padding approximated away in cells",
                    node.kind
                ));
            }
        }
        "px" | "py" => {
            let _ = number(arg)?;
            warnings.push(format!(
                "semantic adapter: {name} pixel padding approximated in cells"
            ));
        }
        "gap" => node.gap = px_to_cells(number(arg)?).max(1),
        "bg" => node.bg = Some(string(arg)?),
        "text_color" => node.fg = Some(string(arg)?),
        "font_semibold" => node.bold = true,
        "flex_1" => node.weight = 2,
        "flex_none" => node.weight = 1,
        "rounded" => {
            let n = number(arg)?;
            node.rounded_corners = Some(if n == 0.0 { 0 } else { 15 });
        }
        "opacity" => {
            node.opacity = Some((number(arg)? as f32).clamp(0.0, 1.0));
        }
        "cursor_pointer" => node.cursor_pointer = true,
        "text_size" | "size" | "truncate" | "items_center"
        | "hover" => {
            warnings.push(format!(
                "semantic adapter: {name} has no cell equivalent; approximated"
            ));
        }
        other => {
            return Err(format!(
                "semantic adapter: unsupported prop {other:?} (not silently dropped)"
            ))
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "quickjs"))]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, layout::Rect, Terminal};

    const COUNTER: &str = include_str!("../../../mods/example-counter/mod.js");

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                out.push_str(buffer[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn counter_snapshot_materializes_to_cells_and_clicks() {
        let mut semantic = SemanticMod::load("example-counter/mod.js", COUNTER).unwrap();
        assert_eq!(semantic.node().kind, "v_flex");
        assert!(!semantic.warnings().is_empty(), "pixel approximations reported");

        let backend = TestBackend::new(40, 12);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut hitboxes = Vec::new();
        terminal
            .draw(|frame| {
                crate::render_with_hitboxes(
                    frame,
                    Rect::new(0, 0, 40, 12),
                    semantic.node(),
                    &mut hitboxes,
                );
            })
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("counter"), "{text}");
        assert!(text.contains("0 click(s) this session"), "{text}");
        assert!(text.contains("[ +1 ]"), "{text}");
        assert!(text.contains("[ reset ]"), "{text}");

        let inc = hitboxes
            .iter()
            .find(|h| h.action == "counter-inc")
            .expect("inc hitbox");
        let action = crate::action_at(
            &hitboxes,
            inc.rect.x + 1,
            inc.rect.y,
        )
        .unwrap()
        .to_string();
        assert!(semantic.click(&action).unwrap());
        assert!(semantic.click("counter-inc").unwrap());

        let mut hitboxes = Vec::new();
        terminal
            .draw(|frame| {
                crate::render_with_hitboxes(
                    frame,
                    Rect::new(0, 0, 40, 12),
                    semantic.node(),
                    &mut hitboxes,
                );
            })
            .unwrap();
        let text = buffer_text(&terminal);
        assert!(text.contains("2 click(s) this session"), "{text}");
        assert!(semantic.click("missing").is_err());
    }

    #[test]
    fn unsupported_mod_errors_explicitly() {
        let err = SemanticMod::load(
            "bad.js",
            "import { View, div } from \"gpui-kit\"; import { Input } from \"gpui-base\"; export default class V extends View { render(){ return div(); } }",
        )
        .err()
        .expect("unsupported export must error");
        assert!(err.contains("semantic adapter"), "{err}");
    }
}
