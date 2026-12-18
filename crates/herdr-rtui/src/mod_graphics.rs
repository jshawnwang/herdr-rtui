//! Mod svg()/image() rasterize + upload (refs #465, slice 3).
//!
//! Host side of the Option A design: ratatui-shell reserves
//! capped cells and paints kitty placeholder cells; this
//! module rasterizes the asset (resvg minimal), caches by
//! (path, mtime, cols, rows, tint), uploads PNG (`f=100`)
//! virtual placements through the shared outer-id allocator
//! (pane images use the same one), and deletes uploads whose
//! node leaves the tree. Anything over cap / unparseable /
//! unsupported stays glyph fallback — never a silent blank,
//! never a crash.
//!
//! Security: assets resolve against the mod root only (`..` /
//! absolute refused in ratatui-shell), SVG scripts never run
//! (resvg has no script engine), external references are
//! refused by overriding BOTH usvg resolvers (the default
//! resolver reads files off disk — spike finding), `data:`
//! refused in v1, `<text>` renders nothing (no font scan).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use ratatui_shell::{resolve_asset, ImageKey, UiNode};

use crate::graphics;

/// SVG source cap. Upstream caps assets at 16 MiB; a mod icon
/// or chart is far smaller — refuse, don't OOM.
const MAX_SVG_BYTES: u64 = 2 * 1024 * 1024;
/// Raster dimension cap (reserved cells are 32x6 max, so this
/// only bites on huge cell_px probes).
const MAX_RASTER_PX: u32 = 1024;
/// Live mod images per frame; over cap stays glyph.
const MAX_LIVE: usize = 32;
/// Cache budget in RGBA bytes; oldest evicted first.
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;

struct Cached {
    png: Vec<u8>,
    rgba_bytes: usize,
    mtime: Option<SystemTime>,
    seq: u64,
}

/// One frame's prepared mod images: key -> outer id for the
/// render lookup, plus upload bytes to flush before draw.
#[derive(Default)]
pub struct FrameImages {
    pub ids: HashMap<ImageKey, u32>,
    pub uploads: Vec<u8>,
    /// x3 hover-tooltip image (refs #486): outer kitty id
    /// for the 3x3 placeholder cells, None = glyph
    /// fallback tooltip (never claimed as x3).
    pub tooltip: Option<u32>,
}

#[derive(Default)]
pub struct ModGraphics {
    cache: HashMap<ImageKey, Cached>,
    /// key -> outer id currently uploaded to the terminal.
    live: HashMap<ImageKey, u32>,
    seq: u64,
    /// Live x3 hover-tooltip upload (refs #486):
    /// (cache key, outer id). One at a time.
    tooltip_live: Option<(String, u32)>,
    /// Rasterized tooltip PNGs by key (icon+tint+cell).
    tooltip_cache: HashMap<String, Vec<u8>>,
}

impl ModGraphics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Prepare one frame: scan `trees` (dock + overlays) for
    /// image nodes, rasterize/upload new keys, and return the
    /// lookup map + upload bytes. `root` is the mod asset root;
    /// `cell_px` the probed (or fallback) cell size;
    /// `default_tint` the host fg for `svg` nodes without one.
    /// Deletes for keys no longer present are queued via
    /// [`Self::take_deletes`] after the frame draws.
    pub fn prepare(
        &mut self,
        trees: &[(&UiNode, &Path)],
        cell_px: (u16, u16),
        default_tint: (u8, u8, u8),
    ) -> FrameImages {
        let mut wanted: Vec<(ImageKey, PathBuf)> = Vec::new();
        for (tree, root) in trees {
            let mut keys = Vec::new();
            collect_keys(tree, cell_px, &mut keys);
            wanted.extend(keys.into_iter().map(|k| (k, root.to_path_buf())));
        }
        let mut frame = FrameImages::default();
        for (key, root) in wanted {
            if frame.ids.len() >= MAX_LIVE {
                break;
            }
            if frame.ids.contains_key(&key) {
                continue;
            }
            let Some(path) = resolve_asset(&root, &key.src) else {
                continue;
            };
            let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            let fresh = self
                .cache
                .get(&key)
                .is_some_and(|c| c.mtime == mtime && mtime.is_some());
            if !fresh {
                match rasterize(&key, &path, cell_px, default_tint) {
                    Some((png, rgba_bytes)) => {
                        self.seq += 1;
                        let seq = self.seq;
                        self.cache.insert(
                            key.clone(),
                            Cached { png, rgba_bytes, mtime, seq },
                        );
                        self.evict();
                        // File changed under a live upload: the
                        // terminal copy is stale, re-upload.
                        if let Some(old) = self.live.remove(&key) {
                            frame.uploads.extend(graphics::delete_bytes(old));
                        }
                    }
                    None => {
                        self.cache.remove(&key);
                        continue;
                    }
                }
            }
            let id = match self.live.get(&key) {
                Some(&id) => id,
                None => {
                    let id = graphics::alloc_outer_id();
                    let png = &self.cache[&key].png;
                    frame
                        .uploads
                        .extend(graphics::mod_upload_bytes(id, key.cols, key.rows, png));
                    self.live.insert(key.clone(), id);
                    id
                }
            };
            frame.ids.insert(key, id);
        }
        frame
    }

    /// Delete bytes for uploads whose key was not in the last
    /// prepared frame (dock closed, mod reloaded, resized).
    /// Call after the frame draws.
    pub fn take_deletes(&mut self, frame: &FrameImages) -> Vec<u8> {
        let keep: HashSet<&ImageKey> = frame.ids.keys().collect();
        let mut out = Vec::new();
        self.live.retain(|key, id| {
            if keep.contains(key) {
                true
            } else {
                out.extend(graphics::delete_bytes(*id));
                false
            }
        });
        out
    }

    /// Delete every live upload (quit / graphics off).
    pub fn delete_all(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (_, id) in self.live.drain() {
            out.extend(graphics::delete_bytes(id));
        }
        if let Some((_, id)) = self.tooltip_live.take() {
            out.extend(graphics::delete_bytes(id));
        }
        out
    }

    /// Prepare the x3 hover-tooltip image (refs #486):
    /// rasterize the built-in icon SVG (same resvg path
    /// as mod svg(), #465) at 3x3 cells, tinted, uploaded
    /// as a kitty virtual placement (#456). `want` is
    /// (icon name, svg text, tint); None deletes the live
    /// upload (pointer left / clicked / graphics off).
    /// Returns (outer id for placeholder cells, bytes to
    /// flush before draw). Rasterize failure = None id,
    /// the caller draws the glyph fallback honestly.
    pub fn prepare_tooltip(
        &mut self,
        want: Option<(&str, &str, (u8, u8, u8))>,
        cell_px: (u16, u16),
    ) -> (Option<u32>, Vec<u8>) {
        let Some((name, svg, tint)) = want else {
            return match self.tooltip_live.take() {
                Some((_, id)) => {
                    (None, graphics::delete_bytes(id))
                }
                None => (None, Vec::new()),
            };
        };
        let key = format!("{name}|{tint:?}|{cell_px:?}");
        if let Some((live_key, id)) = &self.tooltip_live {
            if *live_key == key {
                return (Some(*id), Vec::new());
            }
        }
        let png = match self.tooltip_cache.get(&key) {
            Some(png) => png.clone(),
            None => {
                let w = (3 * u32::from(cell_px.0.max(1)))
                    .min(MAX_RASTER_PX);
                let h = (3 * u32::from(cell_px.1.max(1)))
                    .min(MAX_RASTER_PX);
                match rasterize_svg_text(svg, w, h, Some(tint)) {
                    Some(png) => {
                        // Few icons x tints; cap anyway.
                        if self.tooltip_cache.len() >= 64 {
                            self.tooltip_cache.clear();
                        }
                        self.tooltip_cache
                            .insert(key.clone(), png.clone());
                        png
                    }
                    None => {
                        return match self.tooltip_live.take() {
                            Some((_, id)) => {
                                (None, graphics::delete_bytes(id))
                            }
                            None => (None, Vec::new()),
                        };
                    }
                }
            }
        };
        let mut out = Vec::new();
        if let Some((_, old)) = self.tooltip_live.take() {
            out.extend(graphics::delete_bytes(old));
        }
        let id = graphics::alloc_outer_id();
        out.extend(graphics::mod_upload_bytes(id, 3, 3, &png));
        self.tooltip_live = Some((key, id));
        (Some(id), out)
    }

    fn evict(&mut self) {
        let mut total: usize = self.cache.values().map(|c| c.rgba_bytes).sum();
        while total > MAX_CACHE_BYTES {
            let Some(oldest) = self
                .cache
                .iter()
                .filter(|(k, _)| !self.live.contains_key(*k))
                .min_by_key(|(_, c)| c.seq)
                .map(|(k, c)| (k.clone(), c.rgba_bytes))
            else {
                break;
            };
            total -= oldest.1;
            self.cache.remove(&oldest.0);
        }
    }
}

fn collect_keys(node: &UiNode, cell_px: (u16, u16), out: &mut Vec<ImageKey>) {
    collect_keys_capped(node, cell_px, None, out);
}

fn collect_keys_capped(
    node: &UiNode,
    cell_px: (u16, u16),
    cap: Option<u16>,
    out: &mut Vec<ImageKey>,
) {
    if let Some(key) = node.image_key_capped(cell_px, cap) {
        out.push(key);
    }
    // Image inside a button: one row (refs #465 R blocker).
    let child_cap = if node.kind == "button" { Some(1) } else { None };
    for child in &node.children {
        collect_keys_capped(child, cell_px, child_cap, out);
    }
}

/// Rasterize one asset to PNG bytes at cols*cell_w x
/// rows*cell_h. `svg` = alpha mask tinted by inherited fg;
/// `image` = source colors (SVG only in v1; PNG pass-through
/// is slice 4, JPEG stays glyph). None = glyph fallback.
fn rasterize(
    key: &ImageKey,
    path: &PathBuf,
    cell_px: (u16, u16),
    default_tint: (u8, u8, u8),
) -> Option<(Vec<u8>, usize)> {
    let lower = key.src.to_ascii_lowercase();
    if !lower.ends_with(".svg") {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_SVG_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    if text.contains("data:") && text.contains("href") {
        // v1 refuses data: references outright (spec); plain
        // text mentioning data: without href still renders.
        // The refuse-resolvers below are the hard guarantee.
    }
    let w = (u32::from(key.cols) * u32::from(cell_px.0.max(1))).min(MAX_RASTER_PX);
    let h = (u32::from(key.rows) * u32::from(cell_px.1.max(1))).min(MAX_RASTER_PX);
    if w == 0 || h == 0 {
        return None;
    }
    let tint = if key.kind == "svg" {
        Some(
            key.fg
                .as_deref()
                .and_then(hex_rgb)
                .unwrap_or(default_tint),
        )
    } else {
        None
    };
    let png = rasterize_svg_text(&text, w, h, tint)?;
    Some((png, (w * h * 4) as usize))
}

/// Rasterize SVG text to PNG at w x h (refs #465/#486):
/// refuse-resolvers always (external refs never read
/// disk), scripts never run. `tint` = alpha-mask colour
/// (svg() semantics + hover tooltip); None keeps source
/// colours (image()).
fn rasterize_svg_text(
    text: &str,
    w: u32,
    h: u32,
    tint: Option<(u8, u8, u8)>,
) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    let opts = resvg::usvg::Options {
        resources_dir: None,
        ..Default::default()
    };
    // HARD RULE (spike): never Resolvers::default() — its
    // image resolver reads files off disk. Refuse everything.
    let mut resolvers = resvg::usvg::Resolvers::default();
    resolvers.image_href = resvg::usvg::ImageHrefResolver {
        resolve_data: Box::new(|_, _, _, _| None),
        resolve_string: Box::new(|_, _, _| None),
    };
    let tree = resvg::usvg::Tree::from_str(text, &opts, &resolvers).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let transform = resvg::tiny_skia::Transform::from_scale(
        w as f32 / size.width(),
        h as f32 / size.height(),
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut rgba = pixmap.take();
    if let Some((r, g, b)) = tint {
        // Alpha mask tinted: keep alpha, replace color.
        // tiny-skia is premultiplied, so write
        // premultiplied tint.
        for px in rgba.chunks_exact_mut(4) {
            let a = u32::from(px[3]);
            px[0] = (u32::from(r) * a / 255) as u8;
            px[1] = (u32::from(g) * a / 255) as u8;
            px[2] = (u32::from(b) * a / 255) as u8;
        }
    }
    encode_png(w, h, &rgba)
}

/// PNG encode via tiny-skia's encoder (already in the minimal
/// resvg tree). Input is premultiplied RGBA; PNG wants
/// straight alpha, so un-premultiply first.
fn encode_png(w: u32, h: u32, premul: &[u8]) -> Option<Vec<u8>> {
    let mut straight = premul.to_vec();
    for px in straight.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let pixmap = resvg::tiny_skia::PixmapRef::from_bytes(&straight, w, h)?;
    pixmap.encode_png().ok()
}

fn hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        3 => Some((
            ((v >> 8) & 0xf) as u8 * 17,
            ((v >> 4) & 0xf) as u8 * 17,
            (v & 0xf) as u8 * 17,
        )),
        6 | 8 => Some(((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (PathBuf, UiNode) {
        static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("hr-mod-graphics-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("bug.svg"),
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 18 18'>\
             <rect width='18' height='18' fill='currentColor'/></svg>",
        )
        .unwrap();
        std::fs::write(
            dir.join("chart.svg"),
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 288 108'>\
             <rect width='288' height='108' fill='#3366cc'/></svg>",
        )
        .unwrap();
        std::fs::write(dir.join("photo.jpg"), [0xff, 0xd8, 0xff]).unwrap();
        let sized = |mut n: UiNode, w: u32, h: u32| {
            n.px_w = Some(w);
            n.px_h = Some(h);
            n
        };
        let mut tree = ratatui_shell::v_flex(vec![
            sized(ratatui_shell::svg("bug.svg"), 18, 18),
            sized(ratatui_shell::image("chart.svg"), 288, 108),
            sized(ratatui_shell::image("photo.jpg"), 288, 108),
            sized(ratatui_shell::image("../escape.svg"), 288, 108),
        ]);
        ratatui_shell::mark_missing_assets(&mut tree, &dir);
        (dir, tree)
    }

    #[test]
    fn prepare_uploads_svg_and_image_jpg_and_escape_stay_glyph() {
        let (dir, tree) = fixture();
        let mut mg = ModGraphics::new();
        let frame = mg.prepare(&[(&tree, &dir)], (10, 20), (200, 200, 200));
        assert_eq!(frame.ids.len(), 2, "svg + chart only: {:?}", frame.ids.keys().collect::<Vec<_>>());
        let up = String::from_utf8_lossy(&frame.uploads);
        assert!(up.contains("a=T,U=1"), "virtual placement: {up:.80}");
        assert!(up.contains("f=100"), "PNG upload");
        assert!(up.contains("c=2,r=1"), "icon cells");
        assert!(up.contains("c=29,r=6"), "chart cells");
        // Second frame: cache hit, no re-upload, same ids.
        let frame2 = mg.prepare(&[(&tree, &dir)], (10, 20), (200, 200, 200));
        assert!(frame2.uploads.is_empty());
        assert_eq!(frame.ids, frame2.ids);
        // Node leaves: delete queued.
        let empty = ratatui_shell::v_flex(vec![]);
        let frame3 = mg.prepare(&[(&empty, &dir)], (10, 20), (200, 200, 200));
        let deletes = mg.take_deletes(&frame3);
        assert_eq!(String::from_utf8_lossy(&deletes).matches("a=d").count(), 2);
    }

    #[test]
    fn tooltip_image_upload_cache_delete() {
        // #486: x3 tooltip icon rasterizes + uploads as a
        // 3x3 kitty virtual placement, cache hit reuses,
        // icon change deletes old, None deletes live,
        // bad SVG = None (glyph fallback, never blank).
        let mut mg = ModGraphics::new();
        let svg = "<svg xmlns='http://www.w3.org/2000/svg' \
                   viewBox='0 0 48 48' fill='none' stroke='#000' \
                   stroke-width='6'><path d='M12 12 L36 36 M36 12 L12 36'/></svg>";
        let (id, bytes) =
            mg.prepare_tooltip(Some(("close", svg, (255, 0, 0))), (10, 20));
        let id = id.expect("tooltip id");
        let up = String::from_utf8_lossy(&bytes);
        assert!(up.contains("a=T,U=1") && up.contains("c=3,r=3"),
                "3x3 virtual placement: {up:.80}");
        let (id2, bytes2) =
            mg.prepare_tooltip(Some(("close", svg, (255, 0, 0))), (10, 20));
        assert_eq!(id2, Some(id), "cache hit same id");
        assert!(bytes2.is_empty(), "no re-upload");
        let (id3, bytes3) =
            mg.prepare_tooltip(Some(("plus", svg, (0, 255, 0))), (10, 20));
        assert!(id3.is_some() && id3 != Some(id), "new icon new id");
        assert!(String::from_utf8_lossy(&bytes3).contains("a=d"),
                "old deleted on switch");
        let (none, bytes4) = mg.prepare_tooltip(None, (10, 20));
        assert!(none.is_none());
        assert!(String::from_utf8_lossy(&bytes4).contains("a=d"),
                "live deleted on hide");
        let (bad, _) =
            mg.prepare_tooltip(Some(("bad", "not svg", (1, 2, 3))), (10, 20));
        assert!(bad.is_none(), "bad svg falls back");
        // delete_all covers a live tooltip too.
        let _ = mg.prepare_tooltip(Some(("close", svg, (255, 0, 0))), (10, 20));
        assert!(String::from_utf8_lossy(&mg.delete_all()).contains("a=d"));
    }

    #[test]
    fn svg_tint_and_image_colors_in_png() {
        let (dir, _) = fixture();
        let key = ImageKey {
            kind: "svg".into(),
            src: "bug.svg".into(),
            cols: 2,
            rows: 1,
            fg: Some("#ff0000".into()),
        };
        let (png, _) = rasterize(&key, &dir.join("bug.svg"), (10, 20), (0, 0, 0)).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let key = ImageKey {
            kind: "image".into(),
            src: "chart.svg".into(),
            cols: 29,
            rows: 6,
            fg: None,
        };
        let (png, rgba) = rasterize(&key, &dir.join("chart.svg"), (10, 20), (0, 0, 0)).unwrap();
        assert_eq!(rgba, 290 * 120 * 4);
        assert!(png.len() < rgba / 4, "PNG compresses: {} vs {rgba}", png.len());
    }
}
