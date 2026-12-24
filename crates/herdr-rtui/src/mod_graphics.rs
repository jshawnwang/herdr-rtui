//! Mod svg()/image() + canvas rasterize + upload
//! (refs #465 slice 3, #513 canvas).
//!
//! Host side of the Option A design: ratatui-shell reserves
//! capped cells and paints kitty placeholder cells; this
//! module rasterizes the asset (resvg + system fonts for
//! `<text>`, refs #570), caches by
//! (path, mtime, cols, rows, tint), uploads PNG (`f=100`)
//! virtual placements through the shared outer-id allocator
//! (pane images use the same one), and deletes uploads whose
//! node leaves the tree. Anything over cap / unparseable /
//! unsupported stays glyph fallback — never a silent blank,
//! never a crash.
//!
//! Canvas/paint_path (refs #513): the same upload path with
//! host-generated SVG from the shape list. A canvas rect is
//! only known at draw time, so frame N records each canvas
//! rect (tree id + structural path) and frame N+1 uploads at
//! that rect; a rect change is one braille frame, then
//! pixels at the new size — never a stretched image, never
//! placeholders into a terminal that did not answer the
//! kitty probe (the caller gates on the probe).
//!
//! Security: assets resolve against the mod root only (`..` /
//! absolute refused in ratatui-shell), SVG scripts never run
//! (resvg has no script engine), external references are
//! refused by overriding BOTH usvg resolvers (the default
//! resolver reads files off disk — spike finding), `data:`
//! refused in v1. `<text>` renders in the system sans:
//! system fonts load once, lazily, only when an SVG
//! actually contains text (icons/canvas never scan).
//! A mod may ship both label layers delimited by
//! `<!--hr-font-text-->` / `<!--hr-font-fallback-->`
//! markers; the host keeps the text layer when system
//! fonts exist and the fallback layer when they do not,
//! so labels never silently vanish on a no-font machine
//! (causal-graph flowchart, refs #570). Unmarked `<text>`
//! on a no-font machine renders nothing — documented,
//! keep a fallback for must-not-vanish labels.
//!
//! Principle: Mods fit the layout (primary), UI (secondary).
//! Class: identity.
//! Boundary: mod svg/image/canvas rasterize with caps; kitty pixels when the terminal answers, braille at the same cells otherwise.
//! Stock upstream: degrades honestly — braille fallback, text-first evidence stays readable.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::SystemTime;

use ratatui_shell::{
    resolve_asset, CanvasKey, CanvasShape, ClickRegion, ImageKey, UiNode,
};

use crate::graphics;

/// SVG source cap. Upstream caps assets at 16 MiB; a mod icon
/// or chart is far smaller — refuse, don't OOM.
const MAX_SVG_BYTES: u64 = 2 * 1024 * 1024;
/// Raster dimension cap (reserved cells are 32x6 max, so this
/// only bites on huge cell_px probes).
const MAX_RASTER_PX: u32 = 1024;
/// Live mod images per frame; over cap stays glyph.
const MAX_LIVE: usize = 32;
/// Live canvas uploads per frame; over cap stays braille.
const MAX_CANVAS_LIVE: usize = 8;
/// Cached canvas PNGs (a ticking clock mints a key a
/// second); over cap the cache clears to live keys only.
const MAX_CANVAS_CACHE: usize = 64;
/// Cache budget in RGBA bytes; oldest evicted first.
const MAX_CACHE_BYTES: usize = 16 * 1024 * 1024;
/// Hover/pressed outline variants kept uploaded beside
/// their base picture (refs #581): a hover transition
/// must be a placeholder-id swap only — deleting the
/// base on hover-enter and re-uploading it on leave
/// (and vice versa) churned kitty placements and
/// flickered, worst when the upload raced an
/// agent-refresh frame. Bounded by count AND decoded
/// bytes (refs #610): at a large pane/cell size each
/// full-panel variant is MiBs of terminal-side RGBA,
/// so base + 5 pre-warmed variants held 24 MiB. Past
/// the byte budget a variant is first-use only (hover
/// uploads it once, oldest retained variant released);
/// pre-warm never re-adds a released variant, so idle
/// and refresh frames still upload/delete nothing.
const MAX_RETAINED_VARIANTS: usize = 16;
const MAX_RETAINED_VARIANT_BYTES: usize = 6 * 1024 * 1024;
/// Pre-warm only small variants (refs #608 pale
/// blocks): a large panel variant is MiBs of terminal
/// RGBA; uploading base + every hover variant in one
/// frame may exceed the terminal image store, which
/// then paints placeholder glyph blocks for evicted
/// ids. Large variants are first-use (one upload on
/// first hover, then retained within the byte budget).
const MAX_PREWARM_VARIANT_BYTES: usize = 1024 * 1024;

/// Graphics diagnostic for DBG overlay (refs #608):
/// last upload/delete + live totals, so a pale-block
/// report can distinguish probe/cell/id/eviction.
#[derive(Clone, Default)]
pub struct GfxDiag {
    pub uploads: u64, pub upload_bytes: usize,
    pub deletes: u64, pub last_id: u32,
    pub last_cols: u16, pub last_rows: u16,
    pub last_png: usize, pub cell_px: (u16, u16),
    pub live: usize, pub live_bytes: usize,
    pub retained: usize, pub retained_bytes: usize,
}
static GFX_DIAG: std::sync::Mutex<Option<GfxDiag>> =
    std::sync::Mutex::new(None);
pub fn gfx_diag() -> GfxDiag {
    GFX_DIAG.lock().map(|g| g.clone().unwrap_or_default())
        .unwrap_or_default()
}
fn note_diag(f: impl FnOnce(&mut GfxDiag)) {
    if let Ok(mut g) = GFX_DIAG.lock() {
        f(g.get_or_insert_with(GfxDiag::default));
    }
}

struct Cached {
    png: Vec<u8>,
    rgba_bytes: usize,
    mtime: Option<SystemTime>,
    seq: u64,
}

/// Hovered/pressed image click region this frame (refs
/// #573): the host outlines it in the inline-SVG raster
/// (cell paint cannot show over opaque pixels). Identity
/// is the image content hash + region key; a variant
/// raster is cached per region/state, so moving inside a
/// region never re-rasterizes and idle never uploads.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionState {
    pub image: String,
    pub region: ClickRegion,
    pub pressed: bool,
}

impl RegionState {
    /// Derive from last frame's hitboxes (refs #573):
    /// pressed cell wins over hover pointer, topmost
    /// (last recorded) region wins overlaps.
    pub fn at(
        hitboxes: &[ratatui_shell::Hitbox],
        pointer: Option<(u16, u16)>,
        pressed: Option<(u16, u16)>,
    ) -> Option<RegionState> {
        let find = |cell: (u16, u16), pressed: bool| {
            hitboxes.iter().rev().find_map(|h| {
                let r = h.region.as_ref()?;
                h.contains(cell.0, cell.1).then(|| RegionState {
                    image: r.image.clone(),
                    region: r.region.clone(),
                    pressed,
                })
            })
        };
        pressed
            .and_then(|c| find(c, true))
            .or_else(|| pointer.and_then(|c| find(c, false)))
    }

    /// Variant cache identity for `key`, or None when this
    /// state is not on `node`'s picture.
    fn variant_src(&self, node: &UiNode, key: &ImageKey) -> Option<String> {
        if self.image != key.src
            || !node
                .click_regions
                .iter()
                .any(|r| r.key() == self.region.key() && r.action == self.region.action)
        {
            return None;
        }
        Some(format!(
            "{}:{}:{}",
            key.src,
            if self.pressed { "pressed" } else { "hover" },
            self.region.key()
        ))
    }
}

/// One frame's prepared mod images: key -> outer id for the
/// render lookup, plus upload bytes to flush before draw.
#[derive(Default)]
pub struct FrameImages {
    /// Hovered/pressed click region (refs #573).
    pub region_state: Option<RegionState>,
    pub ids: HashMap<ImageKey, u32>,
    /// Canvas uploads this frame (refs #513): key -> id.
    pub canvas_ids: HashMap<CanvasKey, u32>,
    pub uploads: Vec<u8>,
    /// x3 hover-tooltip image (refs #486): outer kitty id
    /// for the 3x3 placeholder cells, None = glyph
    /// fallback tooltip (never claimed as x3).
    pub tooltip: Option<u32>,
    /// Canvas rects seen at draw (refs #513): (tree id,
    /// structural child-index path) -> allocated cells.
    /// The host notes these after draw; next frame's
    /// prepare uploads at exactly these rects. Path, not
    /// canvas ordinal: a skipped/zero-area sibling must
    /// not shift another canvas's rect.
    canvas_seen: RefCell<HashMap<(String, Vec<usize>), (u16, u16)>>,
    /// Graphics were enabled for this frame (prepare ran):
    /// a canvas/inline miss then means "rect recorded,
    /// upload next frame", not "no graphics here".
    enabled: bool,
    /// Inline keys that failed rasterize/cap this frame:
    /// honest fallback, never a redraw loop (refs #567).
    failed: HashSet<ImageKey>,
    /// A canvas/inline node allocated a rect this frame
    /// with no upload yet: host must draw ONE more frame
    /// so prepare can upload at the recorded rect. Static
    /// panels get no other dirty event (refs #567/#564:
    /// one extra frame, then idle again).
    pub pending: std::cell::Cell<bool>,
}

impl FrameImages {
    /// Render lookup (refs #465/#513): svg/image by asset
    /// key, canvas by shape key at its allocated rect.
    /// Canvas calls also record the rect for next frame,
    /// hit or miss, so a first/resized frame is braille
    /// and the next is pixels.
    pub fn lookup(
        &self,
        tree: &str,
        node: &UiNode,
        cap: Option<u16>,
        cells: (u16, u16),
        cell_px: (u16, u16),
        path: &[usize],
    ) -> Option<u32> {
        if node.kind == "canvas" {
            if cells.0 > 0 && cells.1 > 0 {
                self.canvas_seen
                    .borrow_mut()
                    .insert((tree.to_string(), path.to_vec()), cells);
            }
            let key = node.canvas_key(cells.0, cells.1, cell_px)?;
            let hit = self.canvas_ids.get(&key).copied();
            if hit.is_none() && self.enabled && cells.0 > 0 && cells.1 > 0 {
                self.pending.set(true);
            }
            return hit;
        }
        if node.svg_text.is_some() {
            if cells.0 > 0 && cells.1 > 0 {
                self.canvas_seen
                    .borrow_mut()
                    .insert((tree.to_string(), path.to_vec()), cells);
            }
            let mut key = node.image_key_capped(cell_px, cap)?;
            key.cols = cells.0.min(ratatui_shell::MAX_PANEL_IMAGE_COLS).max(1);
            key.rows = cells.1.min(ratatui_shell::MAX_PANEL_IMAGE_ROWS).max(1);
            if let Some(src) = self
                .region_state
                .as_ref()
                .and_then(|s| s.variant_src(node, &key))
            {
                key.src = src;
            }
            let hit = self.ids.get(&key).copied();
            if hit.is_none() && self.enabled && cells.0 > 0 && cells.1 > 0
                && !self.failed.contains(&key) {
                self.pending.set(true);
            }
            return hit;
        }
        node.image_key_capped(cell_px, cap)
            .and_then(|k| self.ids.get(&k).copied())
    }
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
    /// Canvas uploads currently live in the terminal.
    canvas_live: HashMap<CanvasKey, u32>,
    /// Rasterized canvas PNGs by key (refs #513).
    canvas_cache: HashMap<CanvasKey, Vec<u8>>,
    /// Canvas rects from the last drawn frame(s).
    canvas_seen_prev: HashMap<(String, Vec<usize>), (u16, u16)>,
    /// Outline variant keys kept live beside their base
    /// picture, oldest first (refs #581).
    retained_variants: Vec<ImageKey>,
}

impl ModGraphics {
    pub fn new() -> Self {
        Self::default()
    }

    /// Prepare one frame: scan `trees` (dock + overlays,
    /// each with a stable tree id for canvas rect tracking)
    /// for image nodes (`images`) and canvas nodes
    /// (`canvas`, refs #513), rasterize/upload new keys, and
    /// return the lookup map + upload bytes. `root` is the
    /// mod asset root; `cell_px` the probed (or fallback)
    /// cell size; `default_tint` the host fg for `svg` /
    /// canvas shapes without one. Deletes for keys no
    /// longer present are queued via [`Self::take_deletes`]
    /// after the frame draws.
    pub fn prepare(
        &mut self,
        trees: &[(&str, &UiNode, &Path)],
        cell_px: (u16, u16),
        default_tint: (u8, u8, u8),
        images: bool,
        canvas: bool,
        region_state: Option<RegionState>,
    ) -> FrameImages {
        let mut wanted: Vec<(ImageKey, PathBuf)> = Vec::new();
        if images {
            for (_, tree, root) in trees {
                let mut keys = Vec::new();
                collect_keys(tree, cell_px, &mut keys);
                wanted.extend(keys.into_iter().map(|k| (k, root.to_path_buf())));
            }
        }
        let mut frame = FrameImages::default();
        frame.region_state = region_state;
        frame.enabled = images || canvas;
        if canvas {
            self.prepare_canvas(trees, cell_px, default_tint, &mut frame);
        }
        if images {
            self.prepare_inline(trees, cell_px, &mut frame);
        }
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
                        self.evict_except(&key);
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
                    let Some(cached) = self.cache.get(&key) else {
                        continue;
                    };
                    let id = graphics::alloc_outer_id();
                    let png = &cached.png;
                    frame
                        .uploads
                        .extend(graphics::mod_upload_bytes(id, key.cols, key.rows, png));
                    self.live.insert(key.clone(), id);
                    id
                }
            };
            frame.ids.insert(key, id);
        }
        let live = self.live.len() + self.canvas_live.len();
        let live_bytes: usize = self.live.keys()
            .filter_map(|k| self.cache.get(k)).map(|c| c.rgba_bytes).sum();
        let retained = self.retained_variants.len();
        let retained_bytes = self.variant_bytes();
        note_diag(|d| { d.live = live; d.live_bytes = live_bytes;
            d.retained = retained; d.retained_bytes = retained_bytes;
            d.cell_px = cell_px; });
        frame
    }

    /// Inline-SVG half of prepare (refs #567): upload at
    /// the rect the last drawn frame allocated (canvas
    /// rule); content-hash key means a static flowchart
    /// rasterizes/uploads once, never per frame (#564).
    fn prepare_inline(
        &mut self,
        trees: &[(&str, &UiNode, &Path)],
        cell_px: (u16, u16),
        frame: &mut FrameImages,
    ) {
        for (tree_id, tree, _) in trees {
            let mut nodes: Vec<(Vec<usize>, &UiNode)> = Vec::new();
            collect_inline(tree, &mut Vec::new(), &mut nodes);
            for (path, node) in nodes {
                if frame.ids.len() >= MAX_LIVE {
                    return;
                }
                let Some(&(cols, rows)) =
                    self.canvas_seen_prev.get(&((*tree_id).to_string(), path))
                else {
                    continue;
                };
                let Some(mut key) = node.image_key_capped(cell_px, None) else {
                    continue;
                };
                key.cols = cols.min(ratatui_shell::MAX_PANEL_IMAGE_COLS).max(1);
                key.rows = rows.min(ratatui_shell::MAX_PANEL_IMAGE_ROWS).max(1);
                // Base picture always prepared (refs #581):
                // hover must not evict it, or leave
                // re-uploads the whole PNG.
                self.ensure_inline(frame, &key, node, cell_px, None);
                // Hover/pressed region outline variant
                // (refs #573): same picture, outlined region,
                // cached under its own key — and retained
                // live after first use (refs #581), so
                // enter/leave/move between regions uploads
                // and deletes nothing.
                let outline = frame
                    .region_state
                    .as_ref()
                    .and_then(|s| s.variant_src(node, &key).map(|src| (src, s.clone())));
                if let Some((src, state)) = &outline {
                    let mut vkey = key.clone();
                    vkey.src = src.clone();
                    if self.ensure_inline(frame, &vkey, node, cell_px, Some(state)) {
                        self.retain_variant(vkey);
                    }
                }
                // Pre-warm hover variants (refs #581):
                // first hover must also be an id-swap, not
                // an upload the terminal may not have
                // decoded by draw time. Bounded to small
                // region sets; pressed stays first-use
                // (press already paints cell feedback).
                if node.click_regions.len() <= 8 {
                    for region in &node.click_regions {
                        let st = RegionState {
                            image: key.src.clone(),
                            region: region.clone(),
                            pressed: false,
                        };
                        if let Some(src) = st.variant_src(node, &key) {
                            let mut vkey = key.clone();
                            vkey.src = src;
                            // Byte budget (refs #610): skip
                            // pre-warm past it instead of
                            // retain-then-release, which
                            // would re-upload every frame.
                            // The variant stays first-use:
                            // hovering it ensures + retains
                            // it, releasing the oldest.
                            if self.variant_rgba_bytes(&key, cell_px)
                                    <= MAX_PREWARM_VARIANT_BYTES
                                && (self.retained_variants.contains(&vkey)
                                || self.variant_bytes()
                                    + self.variant_rgba_bytes(&key, cell_px)
                                    <= MAX_RETAINED_VARIANT_BYTES)
                            {
                                if self.ensure_inline(
                                    frame, &vkey, node, cell_px, Some(&st))
                                {
                                    self.retain_variant(vkey);
                                }
                            }
                        }
                    }
                }
                // Retained variants of this picture at this
                // size stay in the frame's keep set (ids
                // map) so take_deletes leaves them uploaded.
                let retained: Vec<ImageKey> = self
                    .retained_variants
                    .iter()
                    .filter(|k| {
                        k.cols == key.cols
                            && k.rows == key.rows
                            && k.src.starts_with(&format!("{}:", key.src))
                    })
                    .cloned()
                    .collect();
                for vkey in retained {
                    if frame.ids.len() >= MAX_LIVE {
                        break;
                    }
                    if let Some(&id) = self.live.get(&vkey) {
                        frame.ids.insert(vkey, id);
                    }
                }
            }
        }
    }

    /// Rasterize (once, cached) + upload (once, live)
    /// one inline key into `frame`; false on cap/parse
    /// failure (honest fallback, recorded in `failed`).
    fn ensure_inline(
        &mut self,
        frame: &mut FrameImages,
        key: &ImageKey,
        node: &UiNode,
        cell_px: (u16, u16),
        outline: Option<&RegionState>,
    ) -> bool {
        if frame.ids.contains_key(key) {
            return true;
        }
        if frame.ids.len() >= MAX_LIVE {
            return false;
        }
        if !self.cache.contains_key(key) {
            let Some(svg) = node.svg_text.as_deref() else { return false };
            if svg.len() > 64 * 1024 {
                frame.failed.insert(key.clone());
                return false;
            }
            let (w, h) = raster_dims(key.cols, key.rows, cell_px);
            let png = match outline {
                Some(state) => rasterize_svg_text_fit_outline(
                    svg,
                    w,
                    h,
                    &state.region,
                    state.pressed,
                ),
                None => rasterize_svg_text_fit(svg, w, h),
            };
            let Some(png) = png else {
                frame.failed.insert(key.clone());
                return false;
            };
            self.seq += 1;
            let seq = self.seq;
            self.cache.insert(key.clone(), Cached {
                png, rgba_bytes: (w * h * 4) as usize, mtime: None, seq,
            });
            self.evict_except(key);
        }
        let id = match self.live.get(key) {
            Some(&id) => id,
            None => {
                let Some(cached) = self.cache.get(key) else {
                    return false;
                };
                let id = graphics::alloc_outer_id();
                let png = &cached.png;
                let bytes = graphics::mod_upload_bytes(id, key.cols, key.rows, png);
                note_diag(|d| { d.uploads += 1; d.upload_bytes += bytes.len();
                    d.last_id = id; d.last_cols = key.cols; d.last_rows = key.rows;
                    d.last_png = png.len(); d.cell_px = cell_px; });
                frame.uploads.extend(bytes);
                self.live.insert(key.clone(), id);
                id
            }
        };
        frame.ids.insert(key.clone(), id);
        true
    }

    /// Canvas half of prepare (refs #513): upload each
    /// canvas node at the rect the last drawn frame
    /// allocated it. No recorded rect (first frame, new
    /// mod, resize) = braille this frame; draw records the
    /// rect and the next frame is pixels.
    fn prepare_canvas(
        &mut self,
        trees: &[(&str, &UiNode, &Path)],
        cell_px: (u16, u16),
        default_tint: (u8, u8, u8),
        frame: &mut FrameImages,
    ) {
        for (tree_id, tree, _) in trees {
            let mut nodes: Vec<(Vec<usize>, &UiNode)> = Vec::new();
            collect_canvas(tree, &mut Vec::new(), &mut nodes);
            for (path, node) in nodes {
                if frame.canvas_ids.len() >= MAX_CANVAS_LIVE {
                    return;
                }
                let Some(&(cols, rows)) =
                    self.canvas_seen_prev.get(&((*tree_id).to_string(), path))
                else {
                    continue;
                };
                let Some(key) = node.canvas_key(cols, rows, cell_px) else {
                    continue;
                };
                if frame.canvas_ids.contains_key(&key) {
                    continue;
                }
                if !self.canvas_cache.contains_key(&key) {
                    let Some(png) = rasterize_canvas(node, &key, default_tint) else {
                        continue;
                    };
                    if self.canvas_cache.len() >= MAX_CANVAS_CACHE {
                        let live: HashSet<CanvasKey> = self.canvas_live.keys().cloned().collect();
                        self.canvas_cache.retain(|k, _| live.contains(k));
                    }
                    self.canvas_cache.insert(key.clone(), png);
                }
                let id = match self.canvas_live.get(&key) {
                    Some(&id) => id,
                    None => {
                        let Some(png) = self.canvas_cache.get(&key) else {
                            continue;
                        };
                        let id = graphics::alloc_outer_id();
                        frame
                            .uploads
                            .extend(graphics::mod_upload_bytes(id, key.cols, key.rows, png));
                        self.canvas_live.insert(key.clone(), id);
                        id
                    }
                };
                frame.canvas_ids.insert(key, id);
            }
        }
    }

    /// Note the canvas rects a drawn frame allocated
    /// (refs #513); next prepare uploads at these rects.
    /// Merged, not replaced: a tree hidden this frame
    /// keeps its last rect for when it returns.
    pub fn note_canvas_seen(&mut self, frame: &FrameImages) {
        if self.canvas_seen_prev.len() > 64 {
            self.canvas_seen_prev.clear();
        }
        for (k, v) in frame.canvas_seen.borrow().iter() {
            self.canvas_seen_prev.insert(k.clone(), *v);
        }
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
        // Variants whose picture left (or fell out of
        // the retained cap) were just deleted above;
        // forget them so a returning picture re-uploads
        // cleanly instead of trusting a dead id (#581).
        self.retained_variants.retain(|k| self.live.contains_key(k));
        let keep: HashSet<&CanvasKey> = frame.canvas_ids.keys().collect();
        self.canvas_live.retain(|key, id| {
            if keep.contains(key) {
                true
            } else {
                out.extend(graphics::delete_bytes(*id));
                false
            }
        });
        if !out.is_empty() {
            let n = String::from_utf8_lossy(&out).matches("a=d").count() as u64;
            note_diag(|d| d.deletes += n);
        }
        out
    }

    /// Delete every live upload (quit / graphics off).
    pub fn delete_all(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for (_, id) in self.live.drain() {
            out.extend(graphics::delete_bytes(id));
        }
        for (_, id) in self.canvas_live.drain() {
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

    /// Decoded RGBA bytes of one variant of `key` at
    /// `cell_px` (same dims ensure_inline rasterizes).
    fn variant_rgba_bytes(
        &self,
        key: &ImageKey,
        cell_px: (u16, u16),
    ) -> usize {
        let (w, h) = raster_dims(key.cols, key.rows, cell_px);
        (w * h * 4) as usize
    }

    /// Decoded bytes of all retained variants (cached
    /// accounting; a variant whose cache entry was
    /// evicted counts 0 — it is not live either).
    fn variant_bytes(&self) -> usize {
        self.retained_variants
            .iter()
            .filter_map(|k| self.cache.get(k))
            .map(|c| c.rgba_bytes)
            .sum()
    }

    /// Keep `vkey` uploaded beside its base, releasing
    /// oldest retained variants past the count/byte
    /// caps (refs #581/#610). Released variants leave
    /// the frame keep-set, so take_deletes deletes them
    /// after draw; the base and the just-retained
    /// (displayed) variant are never released here.
    fn retain_variant(&mut self, vkey: ImageKey) {
        if !self.retained_variants.contains(&vkey) {
            self.retained_variants.push(vkey.clone());
        }
        while self.retained_variants.len() > MAX_RETAINED_VARIANTS
            || self.variant_bytes() > MAX_RETAINED_VARIANT_BYTES
        {
            let Some(pos) = self
                .retained_variants
                .iter()
                .position(|k| *k != vkey)
            else {
                break;
            };
            self.retained_variants.remove(pos);
        }
    }

    /// Evict oldest non-live cache entries over budget,
    /// never `keep`: the just-inserted key is not live
    /// yet, and at large panel sizes base + pre-warmed
    /// variants alone exceed the budget, so plain evict
    /// removed the key about to upload and the caller
    /// panicked indexing the cache (refs #608, resize
    /// crash to shell). Live + kept entries may hold
    /// the cache over budget until they depart.
    fn evict_except(&mut self, keep: &ImageKey) {
        let mut total: usize = self.cache.values().map(|c| c.rgba_bytes).sum();
        while total > MAX_CACHE_BYTES {
            let Some(oldest) = self
                .cache
                .iter()
                .filter(|(k, _)| *k != keep && !self.live.contains_key(*k))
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

/// Canvas nodes with structural paths (refs #513), in
/// render order. Only containers that render children
/// (v_flex/h_flex/div) are descended — a canvas inside a
/// button/list/input never renders as canvas, so collect
/// and draw must agree on which nodes exist. Path, not
/// ordinal: skipped/zero-area siblings shift nothing.
fn collect_inline<'a>(
    node: &'a UiNode,
    path: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, &'a UiNode)>,
) {
    match node.kind.as_str() {
        "image" if node.svg_text.is_some() => out.push((path.clone(), node)),
        "v_flex" | "h_flex" | "div" => {
            for (i, child) in node.children.iter().enumerate() {
                path.push(i);
                collect_inline(child, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

fn collect_canvas<'a>(
    node: &'a UiNode,
    path: &mut Vec<usize>,
    out: &mut Vec<(Vec<usize>, &'a UiNode)>,
) {
    match node.kind.as_str() {
        "canvas" => out.push((path.clone(), node)),
        "v_flex" | "h_flex" | "div" => {
            for (i, child) in node.children.iter().enumerate() {
                path.push(i);
                collect_canvas(child, path, out);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Raster dims for a cols x rows picture at `cell_px`,
/// capped at MAX_RASTER_PX on the long side with aspect
/// preserved (refs #610, same rule canvas already used).
/// Capping each side independently turned a large
/// 96x32 panel at cell 20x40 into a 1024x1024 square
/// (4 MiB decoded per upload, letterbox waste stretched
/// over a 3:2 rect); proportional is 1024x683
/// (2.67 MiB) with the same content resolution. Under
/// the cap dims are exact, so normal sizes are unchanged.
fn raster_dims(cols: u16, rows: u16, cell_px: (u16, u16)) -> (u32, u32) {
    let w = u32::from(cols) * u32::from(cell_px.0.max(1));
    let h = u32::from(rows) * u32::from(cell_px.1.max(1));
    let scale = (f64::from(MAX_RASTER_PX) / f64::from(w.max(h).max(1))).min(1.0);
    (
        ((f64::from(w) * scale).round() as u32).max(1),
        ((f64::from(h) * scale).round() as u32).max(1),
    )
}

/// Rasterize one canvas node to PNG at its allocated cells
/// (refs #513): shapes -> SVG -> the same resvg path as
/// svg()/image(). None = braille fallback.
fn rasterize_canvas(node: &UiNode, key: &CanvasKey, default_tint: (u8, u8, u8)) -> Option<Vec<u8>> {
    let w = u32::from(key.cols) * u32::from(key.cell_w);
    let h = u32::from(key.rows) * u32::from(key.cell_h);
    if w == 0 || h == 0 {
        return None;
    }
    let svg = canvas_svg(node, w, h, (key.cell_w, key.cell_h), default_tint);
    // Raster cap: scale down preserving aspect (the kitty
    // placement still spans cols x rows cells).
    let scale = (f64::from(MAX_RASTER_PX) / f64::from(w.max(h))).min(1.0);
    let rw = ((f64::from(w) * scale).round() as u32).max(1);
    let rh = ((f64::from(h) * scale).round() as u32).max(1);
    rasterize_svg_text(&svg, rw, rh, None)
}

/// Shape list -> SVG text in a `w`x`h` px box (refs #513),
/// mirroring the braille geometry: normalized shapes
/// stretch to the box, circle radius is a fraction of the
/// smaller dimension, `path` shapes letterbox with one
/// uniform scale (never independent x/y stretch). Colors
/// are validated hex only — mod text never reaches the
/// SVG unescaped.
fn canvas_svg(
    node: &UiNode,
    w: u32,
    h: u32,
    cell_px: (u16, u16),
    default_tint: (u8, u8, u8),
) -> String {
    let (wf, hf) = (f64::from(w), f64::from(h));
    let hex = |(r, g, b): (u8, u8, u8)| format!("#{r:02x}{g:02x}{b:02x}");
    let color = |shape: &CanvasShape| {
        shape
            .fg
            .as_deref()
            .and_then(hex_rgb)
            .or_else(|| node.fg.as_deref().and_then(hex_rgb))
            .map(hex)
            .unwrap_or_else(|| hex(default_tint))
    };
    let clamp01 = |v: f64| {
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    // One braille dot in px (~cell_w/2 by cell_h/4, square):
    // line/circle/rect stroke width in the pixel backend.
    let dot = (f64::from(cell_px.0.max(1)) / 2.0)
        .min(f64::from(cell_px.1.max(1)) / 4.0)
        .max(1.0);
    let mut out = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' width='{w}' height='{h}'>"
    );
    if let Some(bg) = node.bg.as_deref().and_then(hex_rgb) {
        out.push_str(&format!(
            "<rect width='{w}' height='{h}' fill='{}'/>",
            hex(bg)
        ));
    }
    for shape in &node.shapes {
        let c = color(shape);
        match shape.kind.as_str() {
            "line" => {
                if let (Some(x1), Some(y1), Some(x2), Some(y2)) =
                    (shape.x1, shape.y1, shape.x2, shape.y2)
                {
                    out.push_str(&format!(
                        "<line x1='{:.2}' y1='{:.2}' x2='{:.2}' y2='{:.2}' stroke='{c}' stroke-width='{dot:.2}' stroke-linecap='round'/>",
                        clamp01(x1) * wf,
                        clamp01(y1) * hf,
                        clamp01(x2) * wf,
                        clamp01(y2) * hf,
                    ));
                }
            }
            "circle" => {
                if let (Some(cx), Some(cy), Some(r)) = (shape.cx, shape.cy, shape.r) {
                    out.push_str(&format!(
                        "<circle cx='{:.2}' cy='{:.2}' r='{:.2}' fill='none' stroke='{c}' stroke-width='{dot:.2}'/>",
                        clamp01(cx) * wf,
                        clamp01(cy) * hf,
                        clamp01(r) * wf.min(hf),
                    ));
                }
            }
            "rect" => {
                if let (Some(x), Some(y), Some(rw), Some(rh)) = (shape.x, shape.y, shape.w, shape.h)
                {
                    let x = clamp01(x);
                    let y = clamp01(y);
                    let rw = clamp01(rw).min(1.0 - x);
                    let rh = clamp01(rh).min(1.0 - y);
                    out.push_str(&format!(
                        "<rect x='{:.2}' y='{:.2}' width='{:.2}' height='{:.2}' fill='none' stroke='{c}' stroke-width='{dot:.2}'/>",
                        x * wf,
                        y * hf,
                        rw * wf,
                        rh * hf,
                    ));
                }
            }
            "points" => {
                for p in &shape.points {
                    out.push_str(&format!(
                        "<circle cx='{:.2}' cy='{:.2}' r='{:.2}' fill='{c}'/>",
                        clamp01(p[0]) * wf,
                        clamp01(p[1]) * hf,
                        dot / 2.0,
                    ));
                }
            }
            "path" => {
                if let Some(d) = canvas_path_d(shape, wf, hf) {
                    if shape.fill {
                        out.push_str(&format!("<path d='{d}' fill='{c}' fill-rule='evenodd'/>"));
                    } else {
                        let width = shape.width.filter(|v| *v > 0.0).unwrap_or(1.0)
                            * path_scale(shape, wf, hf);
                        out.push_str(&format!(
                            "<path d='{d}' fill='none' stroke='{c}' stroke-width='{:.2}' stroke-linecap='round' stroke-linejoin='round'/>",
                            width.max(1.0),
                        ));
                    }
                }
            }
            _ => {} // unknown shape: degrade, not crash
        }
    }
    out.push_str("</svg>");
    out
}

/// Uniform letterbox scale for a `path` shape into a
/// `wf`x`hf` px box (same rule as braille `path_dots`).
fn path_scale(shape: &CanvasShape, wf: f64, hf: f64) -> f64 {
    let (view_w, view_h) = path_view(shape);
    match (view_w > 0.0, view_h > 0.0) {
        (true, true) => (wf / view_w).min(hf / view_h),
        (true, false) => wf / view_w,
        (false, true) => hf / view_h,
        (false, false) => 1.0,
    }
}

fn path_view(shape: &CanvasShape) -> (f64, f64) {
    let pts: Vec<(f64, f64)> = shape
        .points
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| (p[0], p[1]))
        .collect();
    if pts.is_empty() {
        return (0.0, 0.0);
    }
    let (min_x, min_y) = pts
        .iter()
        .fold((f64::MAX, f64::MAX), |(a, b), p| (a.min(p.0), b.min(p.1)));
    let (max_x, max_y) = pts
        .iter()
        .fold((f64::MIN, f64::MIN), |(a, b), p| (a.max(p.0), b.max(p.1)));
    (
        shape.view_w.filter(|v| *v > 0.0).unwrap_or(max_x - min_x),
        shape.view_h.filter(|v| *v > 0.0).unwrap_or(max_y - min_y),
    )
}

/// SVG path data for one `path` shape, letterboxed into
/// the px box (origin rule mirrors braille `path_dots`:
/// declared viewport + points inside it keeps origin 0,
/// otherwise shift by the bounding-box min).
fn canvas_path_d(shape: &CanvasShape, wf: f64, hf: f64) -> Option<String> {
    let pts: Vec<(f64, f64)> = shape
        .points
        .iter()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|p| (p[0], p[1]))
        .collect();
    if pts.is_empty() {
        return None;
    }
    let (min_x, min_y) = pts
        .iter()
        .fold((f64::MAX, f64::MAX), |(a, b), p| (a.min(p.0), b.min(p.1)));
    let (max_x, max_y) = pts
        .iter()
        .fold((f64::MIN, f64::MIN), |(a, b), p| (a.max(p.0), b.max(p.1)));
    let (view_w, view_h) = path_view(shape);
    let (ox, oy) = if shape.view_w.is_some()
        && min_x >= 0.0
        && min_y >= 0.0
        && max_x <= view_w.max(1.0)
        && max_y <= view_h.max(1.0)
    {
        (0.0, 0.0)
    } else {
        (min_x, min_y)
    };
    let scale = path_scale(shape, wf, hf);
    let off_x = (wf - view_w * scale) / 2.0;
    let off_y = (hf - view_h * scale) / 2.0;
    let mut d = String::new();
    for (i, p) in pts.iter().enumerate() {
        d.push_str(&format!(
            "{}{:.2} {:.2}",
            if i == 0 { "M" } else { "L" },
            off_x + (p.0 - ox) * scale,
            off_y + (p.1 - oy) * scale,
        ));
    }
    if shape.closed || shape.fill {
        d.push('Z');
    }
    Some(d)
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
    if node.svg_text.is_none() {
        if let Some(key) = node.image_key_capped(cell_px, cap) {
            out.push(key);
        }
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
    let (w, h) = raster_dims(key.cols, key.rows, cell_px);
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


/// System font database, loaded once on first text SVG
/// (refs #570). `load_system_fonts` scans font dirs /
/// fontconfig, so it must never run per rasterize or for
/// text-free icons/canvas.
fn system_fontdb() -> &'static Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        repair_generic_families(&mut db);
        Arc::new(db)
    })
}


/// fontdb's generic defaults are Arial / Times New Roman /
/// Courier New; on a Linux box without those (and without
/// a fontconfig alias landing), `font-family: sans-serif`
/// would select nothing and labels would vanish despite
/// fonts being present. Point each generic at a family
/// that actually exists, preferring common sans/serif/
/// mono names, else any face (refs #570).
fn repair_generic_families(db: &mut resvg::usvg::fontdb::Database) {
    use resvg::usvg::fontdb::{Family, Query};
    let families: Vec<String> = db
        .faces()
        .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
        .collect();
    if families.is_empty() {
        return;
    }
    let pick = |candidates: &[&str], needle: &str| -> String {
        for cand in candidates {
            if families.iter().any(|f| f == cand) {
                return (*cand).to_string();
            }
        }
        families
            .iter()
            .find(|f| f.to_lowercase().contains(needle))
            .cloned()
            .unwrap_or_else(|| families[0].clone())
    };
    if db
        .query(&Query {
            families: &[Family::SansSerif],
            ..Default::default()
        })
        .is_none()
    {
        let name = pick(
            &[
                "Noto Sans", "DejaVu Sans", "Liberation Sans", "Arial",
                "Helvetica", "Segoe UI", "Roboto", "Ubuntu", "Cantarell",
                "Fira Sans", "Inter", "Noto Sans CJK TC", "Noto Sans CJK SC",
            ],
            "sans",
        );
        db.set_sans_serif_family(name);
    }
    if db
        .query(&Query {
            families: &[Family::Serif],
            ..Default::default()
        })
        .is_none()
    {
        let name = pick(
            &[
                "DejaVu Serif", "Noto Serif", "Liberation Serif",
                "Times New Roman", "Georgia", "Noto Serif CJK TC",
                "Noto Serif CJK SC",
            ],
            "serif",
        );
        db.set_serif_family(name);
    }
    if db
        .query(&Query {
            families: &[Family::Monospace],
            ..Default::default()
        })
        .is_none()
    {
        let name = pick(
            &[
                "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono",
                "Courier New", "Menlo", "Consolas", "Ubuntu Mono",
            ],
            "mono",
        );
        db.set_monospace_family(name);
    }
}

fn system_font_resolver() -> &'static resvg::usvg::FontdbResolver {
    static RESOLVER: OnceLock<resvg::usvg::FontdbResolver> = OnceLock::new();
    RESOLVER.get_or_init(|| {
        let db = system_fontdb().clone();
        resvg::usvg::FontdbResolver::new(move || db)
    })
}

/// Remove one `<!--open-->...<!--/open-->` marker block.
/// None when the block is absent or malformed.
fn strip_marker_block(svg: &str, name: &str) -> Option<String> {
    let open = format!("<!--{name}-->");
    let close = format!("<!--/{name}-->");
    let start = svg.find(&open)?;
    let end = svg[start..].find(&close)? + start + close.len();
    let mut out = String::with_capacity(svg.len() - (end - start));
    out.push_str(&svg[..start]);
    out.push_str(&svg[end..]);
    Some(out)
}

/// Keep exactly one font label layer (refs #570): the
/// real-`<text>` layer when system fonts exist, the
/// fallback (stroke-path) layer when they do not.
/// Unmarked SVG is returned unchanged; a malformed
/// marker pair is also unchanged (usvg ignores comments,
/// both layers would paint — a mod bug, visible, not
/// silently blank).
fn select_font_layer<'a>(svg: &'a str, has_fonts: bool) -> Cow<'a, str> {
    if !svg.contains("hr-font-") {
        return Cow::Borrowed(svg);
    }
    let drop = if has_fonts {
        "hr-font-fallback"
    } else {
        "hr-font-text"
    };
    match strip_marker_block(svg, drop) {
        Some(out) => Cow::Owned(out),
        None => Cow::Borrowed(svg),
    }
}

/// Rasterize SVG text to PNG at w x h (refs #465/#486):
/// refuse-resolvers always (external refs never read
/// disk), scripts never run. `tint` = alpha-mask colour
/// (svg() semantics + hover tooltip); None keeps source
/// colours (image()).
fn rasterize_svg_text_fit(text: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    rasterize_svg_text_mode(text, w, h, None, true, true)
}

/// Inline SVG with one click region outlined (refs #573):
/// double outline (dark outer, white hover / amber
/// pressed inner) drawn into the raster at the
/// letterboxed content rect, so hover/pressed shows over
/// opaque pixels where cell paint cannot.
fn rasterize_svg_text_fit_outline(
    text: &str,
    w: u32,
    h: u32,
    region: &ClickRegion,
    pressed: bool,
) -> Option<Vec<u8>> {
    let (mut rgba, content) =
        rasterize_svg_text_rgba(text, w, h, None, true, true)?;
    let (tx, ty, cw, ch) = content;
    let x0 = (tx + region.x.clamp(0.0, 1.0) * cw).round() as i32;
    let y0 = (ty + region.y.clamp(0.0, 1.0) * ch).round() as i32;
    let x1 = (tx + (region.x + region.w).clamp(0.0, 1.0) * cw).round() as i32;
    let y1 = (ty + (region.y + region.h).clamp(0.0, 1.0) * ch).round() as i32;
    let inner: [u8; 4] = if pressed {
        [0xff, 0xd1, 0x66, 0xff]
    } else {
        [0xff, 0xff, 0xff, 0xff]
    };
    let mut put = |x: i32, y: i32, px: [u8; 4]| {
        if x >= 0 && y >= 0 && x < w as i32 && y < h as i32 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&px);
        }
    };
    // Outer dark ring, then inner bright ring just inside.
    for (inset, thick, px) in
        [(0, 3, [0x0b, 0x0e, 0x14, 0xff]), (3, if pressed { 4 } else { 3 }, inner)]
    {
        for t in 0..thick {
            let (a, b, c, d) = (
                x0 + inset + t,
                y0 + inset + t,
                x1 - inset - t,
                y1 - inset - t,
            );
            for x in a..=c {
                put(x, b, px);
                put(x, d, px);
            }
            for y in b..=d {
                put(a, y, px);
                put(c, y, px);
            }
        }
    }
    encode_png(w, h, &rgba)
}

fn rasterize_svg_text(
    text: &str,
    w: u32,
    h: u32,
    tint: Option<(u8, u8, u8)>,
) -> Option<Vec<u8>> {
    rasterize_svg_text_mode(text, w, h, tint, false, true)
}

/// `use_system_fonts=false` is the no-font-machine path
/// (tests): empty fontdb, fallback layer selected.
fn rasterize_svg_text_mode(
    text: &str,
    w: u32,
    h: u32,
    tint: Option<(u8, u8, u8)>,
    fit: bool,
    use_system_fonts: bool,
) -> Option<Vec<u8>> {
    let (rgba, _) =
        rasterize_svg_text_rgba(text, w, h, tint, fit, use_system_fonts)?;
    encode_png(w, h, &rgba)
}

/// Rasterize to premultiplied RGBA plus the content rect
/// `(x, y, w, h)` in output px (letterboxed when `fit`,
/// else the whole frame) — click-region outlines map
/// normalized coords over exactly this rect (refs #573).
fn rasterize_svg_text_rgba(
    text: &str,
    w: u32,
    h: u32,
    tint: Option<(u8, u8, u8)>,
    fit: bool,
    use_system_fonts: bool,
) -> Option<(Vec<u8>, (f32, f32, f32, f32))> {
    if w == 0 || h == 0 {
        return None;
    }
    if text.contains("data:") && text.contains("href") {
        // data: references refused outright (refs #465
        // spec, enforced here for file + inline #567);
        // refuse-resolvers below are the hard guarantee
        // for every other external reference.
        return None;
    }
    // Fonts only when the SVG can contain text: icons and
    // canvas shapes never trigger a system font scan.
    let needs_fonts = text.contains("<text") || text.contains("hr-font-");
    let has_fonts = needs_fonts
        && use_system_fonts
        && system_fontdb().faces().next().is_some();
    let svg_text = select_font_layer(text, has_fonts);
    let opts = resvg::usvg::Options {
        resources_dir: None,
        // Default family for <text> without font-family:
        // system sans, not usvg's Times New Roman.
        font_family: "sans-serif".to_string(),
        ..Default::default()
    };
    // Empty resolver = no fonts: unmarked <text> drops,
    // marker fallback layer (selected above) paints.
    // Declared before `resolvers` for drop order.
    let no_fonts = resvg::usvg::FontdbResolver::default();
    // HARD RULE (spike): never Resolvers::default() — its
    // image resolver reads files off disk. Refuse everything.
    let mut resolvers = resvg::usvg::Resolvers::default();
    resolvers.image_href = resvg::usvg::ImageHrefResolver {
        resolve_data: Box::new(|_, _, _, _| None),
        resolve_string: Box::new(|_, _, _| None),
    };
    resolvers.font = if has_fonts {
        system_font_resolver()
    } else {
        &no_fonts
    };
    let tree = resvg::usvg::Tree::from_str(&svg_text, &opts, &resolvers).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    if size.width() <= 0.0 || size.height() <= 0.0 {
        return None;
    }
    let (transform, content) = if fit {
        // Letterbox (refs #567): flowchart aspect preserved
        // inside the allocated panel rect, centered.
        let scale = (w as f32 / size.width()).min(h as f32 / size.height());
        let tx = (w as f32 - size.width() * scale) / 2.0;
        let ty = (h as f32 - size.height() * scale) / 2.0;
        (
            resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty),
            (tx, ty, size.width() * scale, size.height() * scale),
        )
    } else {
        (
            resvg::tiny_skia::Transform::from_scale(
                w as f32 / size.width(),
                h as f32 / size.height(),
            ),
            (0.0, 0.0, w as f32, h as f32),
        )
    };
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
    Some((rgba, content))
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
        let frame = mg.prepare(&[("dock", &tree, &dir)], (10, 20), (200, 200, 200), true, true, None);
        assert_eq!(frame.ids.len(), 2, "svg + chart only: {:?}", frame.ids.keys().collect::<Vec<_>>());
        let up = String::from_utf8_lossy(&frame.uploads);
        assert!(up.contains("a=T,U=1"), "virtual placement: {up:.80}");
        assert!(up.contains("f=100"), "PNG upload");
        assert!(up.contains("c=2,r=1"), "icon cells");
        assert!(up.contains("c=29,r=6"), "chart cells");
        // Second frame: cache hit, no re-upload, same ids.
        let frame2 = mg.prepare(&[("dock", &tree, &dir)], (10, 20), (200, 200, 200), true, true, None);
        assert!(frame2.uploads.is_empty());
        assert_eq!(frame.ids, frame2.ids);
        // Node leaves: delete queued.
        let empty = ratatui_shell::v_flex(vec![]);
        let frame3 = mg.prepare(&[("dock", &empty, &dir)], (10, 20), (200, 200, 200), true, true, None);
        let deletes = mg.take_deletes(&frame3);
        assert_eq!(String::from_utf8_lossy(&deletes).matches("a=d").count(), 2);
    }

    #[test]
    fn collect_canvas_paths_skip_nonrendered_subtrees() {
        // #513: canvas inside a button never renders; the
        // visible canvas keeps its structural path [1], so
        // a skipped sibling cannot shift its recorded rect.
        let shape = || CanvasShape::circle(0.5, 0.5, 0.45);
        let mut btn = ratatui_shell::button("x");
        btn.children = vec![ratatui_shell::canvas(vec![shape()])];
        let tree = ratatui_shell::v_flex(vec![
            btn,
            ratatui_shell::div(vec![ratatui_shell::canvas(vec![shape()])]),
        ]);
        let mut out = Vec::new();
        collect_canvas(&tree, &mut Vec::new(), &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, vec![1, 0]);
    }

    #[test]
    fn canvas_kitty_two_frame_upload_change_and_braille_off() {
        // #513: frame 1 has no recorded rect -> no upload
        // (braille), draw lookup records the rect; frame 2
        // uploads pixels at that rect; a shape change is a
        // new id and the old upload deletes after draw;
        // canvas disabled = never uploads.
        let dir = std::env::temp_dir();
        let clock = |deg: f64| {
            let mut hand = CanvasShape::path(
                vec![
                    [50.0, 50.0],
                    [50.0 + 40.0 * deg.sin(), 50.0 - 40.0 * deg.cos()],
                ],
                100.0,
                100.0,
            )
            .fg("#ff5555");
            hand.width = Some(2.0);
            ratatui_shell::v_flex(vec![ratatui_shell::canvas(vec![
                CanvasShape::circle(0.5, 0.5, 0.45).fg("#8fa3bf"),
                hand,
            ])])
        };
        let tree = clock(0.0);
        let canvas_node = &tree.children[0];
        let mut mg = ModGraphics::new();
        let frame = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            true,
            None,
        );
        assert!(frame.canvas_ids.is_empty(), "first frame braille");
        assert_eq!(
            frame.lookup("dock", canvas_node, None, (30, 10), (10, 20), &[0]),
            None,
            "miss records rect"
        );
        mg.note_canvas_seen(&frame);
        let frame = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            true,
            None,
        );
        assert_eq!(frame.canvas_ids.len(), 1, "second frame pixels");
        let up = String::from_utf8_lossy(&frame.uploads);
        assert!(
            up.contains("a=T,U=1") && up.contains("c=30,r=10"),
            "placement: {up:.80}"
        );
        let id = frame.lookup("dock", canvas_node, None, (30, 10), (10, 20), &[0]);
        assert!(id.is_some(), "lookup hit at recorded rect");
        assert_eq!(
            frame.lookup("dock", canvas_node, None, (20, 10), (10, 20), &[0]),
            None,
            "rect change misses (braille), never stretched"
        );
        mg.note_canvas_seen(&frame);
        // Resized rect recorded: next prepare uploads at
        // 20x10 (new key), then static shapes reuse it.
        let frame2 = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            true,
            None,
        );
        assert_eq!(frame2.canvas_ids.len(), 1);
        assert_ne!(frame.canvas_ids, frame2.canvas_ids);
        assert!(
            frame2
                .lookup("dock", canvas_node, None, (20, 10), (10, 20), &[0])
                .is_some(),
            "pixels at resized rect"
        );
        mg.note_canvas_seen(&frame2);
        let deletes = mg.take_deletes(&frame2);
        assert_eq!(
            String::from_utf8_lossy(&deletes).matches("a=d").count(),
            1,
            "old-size upload deletes after resize frame"
        );
        let frame2b = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            true,
            None,
        );
        assert!(frame2b.uploads.is_empty(), "static canvas reuses upload");
        assert_eq!(frame2.canvas_ids, frame2b.canvas_ids);
        // Tick: new shapes -> new id, old deletes after draw.
        let tree = clock(1.0);
        let frame3 = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            true,
            None,
        );
        assert_eq!(frame3.canvas_ids.len(), 1);
        assert_ne!(frame3.canvas_ids, frame2b.canvas_ids);
        let deletes = mg.take_deletes(&frame3);
        assert_eq!(String::from_utf8_lossy(&deletes).matches("a=d").count(), 1);
        // Braille mode: prepare with canvas off uploads
        // nothing and the live upload deletes.
        let frame4 = mg.prepare(
            &[("dock", &tree, &dir)],
            (10, 20),
            (200, 200, 200),
            true,
            false,
            None,
        );
        assert!(frame4.canvas_ids.is_empty());
        let deletes = mg.take_deletes(&frame4);
        assert_eq!(String::from_utf8_lossy(&deletes).matches("a=d").count(), 1);
        // SVG geometry: percent path letterboxes, colors kept.
        let svg = canvas_svg(canvas_node, 300, 200, (10, 20), (1, 2, 3));
        assert!(svg.contains("#ff5555") && svg.contains("#8fa3bf"), "{svg}");
        assert!(svg.contains("M150.00 100.00"), "hand from center: {svg}");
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

    #[test]
    fn inline_svg_two_frame_upload_pending_and_refusals() {
        // #567: frame 1 fallback + pending (one extra
        // frame), frame 2 pixels at allocated rect, static
        // reuse (no re-upload, #564), resize deletes old,
        // external href / oversize refused with no loop.
        let dir = std::env::temp_dir();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"                    viewBox=\"0 0 100 80\"><rect width=\"100\"                    height=\"80\" fill=\"#12351f\"/></svg>";
        let tree = ratatui_shell::v_flex(vec![
            ratatui_shell::image_svg(svg, "flow")]);
        let node = &tree.children[0];
        let mut mg = ModGraphics::new();
        let frame = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(frame.ids.is_empty(), "first frame fallback");
        assert_eq!(frame.lookup("dock", node, None, (60, 20), (10, 20), &[0]), None);
        assert!(frame.pending.get(), "one more frame to upload");
        mg.note_canvas_seen(&frame);
        let frame = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert_eq!(frame.ids.len(), 1, "second frame pixels");
        let up = String::from_utf8_lossy(&frame.uploads);
        assert!(up.contains("a=T,U=1") && up.contains("c=60,r=20"), "{up:.80}");
        assert!(frame.lookup("dock", node, None, (60, 20), (10, 20), &[0]).is_some());
        assert!(!frame.pending.get(), "hit = no extra frame");
        let frame2 = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(frame2.uploads.is_empty(), "static reuse, no re-upload");
        assert_eq!(frame.ids, frame2.ids);
        // Resize: miss records new rect + pending; next
        // prepare uploads new size, old deletes.
        assert_eq!(frame2.lookup("dock", node, None, (40, 20), (10, 20), &[0]), None);
        assert!(frame2.pending.get());
        mg.note_canvas_seen(&frame2);
        let frame3 = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(String::from_utf8_lossy(&frame3.uploads).contains("c=40,r=20"));
        assert_eq!(String::from_utf8_lossy(&mg.take_deletes(&frame3))
            .matches("a=d").count(), 1, "old-size delete");
        // External reference refused (never fetched/run).
        let evil = ratatui_shell::v_flex(vec![ratatui_shell::image_svg(
            "<svg xmlns=\"http://www.w3.org/2000/svg\"              xmlns:xlink=\"http://www.w3.org/1999/xlink\">             <image xlink:href=\"https://example.invalid/x.png\"              width=\"10\" height=\"10\"/></svg>", "evil")]);
        let enode = &evil.children[0];
        // Rect for (dock,[0]) already recorded above, so
        // this prepares in one frame.
        let f = mg.prepare(&[("dock", &evil, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(f.lookup("dock", enode, None, (40, 20), (10, 20), &[0]).is_some());
        mg.note_canvas_seen(&f);
        let f = mg.prepare(&[("dock", &evil, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        // Refuse-resolvers drop the external image; the
        // rest of the SVG still renders, nothing fetched.
        assert_eq!(f.ids.len(), 1, "external image dropped, svg renders");
        assert!(f.lookup("dock", enode, None, (40, 20), (10, 20), &[0]).is_some());
        assert!(!f.pending.get(), "hit = no redraw loop");
        // data: href is refused outright (fallback).
        let data = ratatui_shell::v_flex(vec![ratatui_shell::image_svg(
            "<svg xmlns=\"http://www.w3.org/2000/svg\">             <image href=\"data:image/png;base64,AAAA\"              width=\"10\" height=\"10\"/></svg>", "data")]);
        let dnode = &data.children[0];
        let f = mg.prepare(&[("dock", &data, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        let _ = f.lookup("dock", dnode, None, (40, 20), (10, 20), &[0]);
        mg.note_canvas_seen(&f);
        let f = mg.prepare(&[("dock", &data, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(f.ids.is_empty(), "data: href refused");
        assert_eq!(f.lookup("dock", dnode, None, (40, 20), (10, 20), &[0]), None);
        assert!(!f.pending.get(), "failed = fallback, no redraw loop");
        // Oversize inline string refused the same way.
        let big = ratatui_shell::v_flex(vec![ratatui_shell::image_svg(
            format!("<svg><!--{}--></svg>", "x".repeat(70 * 1024)), "big")]);
        let bnode = &big.children[0];
        let f = mg.prepare(&[("dock", &big, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        let _ = f.lookup("dock", bnode, None, (40, 20), (10, 20), &[0]);
        mg.note_canvas_seen(&f);
        let f = mg.prepare(&[("dock", &big, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        assert!(f.ids.is_empty(), "oversize refused");
        assert_eq!(f.lookup("dock", bnode, None, (40, 20), (10, 20), &[0]), None);
        assert!(!f.pending.get(), "oversize = fallback, no loop");
    }

    fn png_alpha_pixels(png: &[u8]) -> usize {
        let pixmap = resvg::tiny_skia::Pixmap::decode_png(png)
            .expect("rasterize returns decodable PNG");
        pixmap.data().chunks_exact(4).filter(|px| px[3] > 0).count()
    }

    const LAYERED_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' \
        viewBox='0 0 240 60' width='240' height='60'>\
        <!--hr-font-text--><text x='8' y='40' font-family='sans-serif' \
        font-size='32' fill='#ffffff'>Label</text><!--/hr-font-text-->\
        <!--hr-font-fallback--><path d='M8 40 L60 12 L112 40' \
        fill='none' stroke='#ffffff' stroke-width='4'/>\
        <!--/hr-font-fallback--></svg>";

    #[test]
    fn font_layer_selection_keeps_exactly_one() {
        let with = select_font_layer(LAYERED_SVG, true);
        assert!(with.contains("<text"), "fonts: text layer kept");
        assert!(!with.contains("hr-font-fallback"), "fallback dropped");
        let without = select_font_layer(LAYERED_SVG, false);
        assert!(!without.contains("<text"), "no fonts: text dropped");
        assert!(without.contains("<path"), "fallback kept");
        let plain = "<svg><rect width='4' height='4'/></svg>";
        assert_eq!(select_font_layer(plain, true), plain, "unmarked unchanged");
        assert_eq!(select_font_layer(plain, false), plain);
    }

    #[test]
    fn svg_text_renders_real_pixels_with_system_fonts() {
        // No-font CI machine: nothing to prove here; the
        // fallback test below covers that path. With fonts,
        // <text> must paint, not silently drop (refs #570).
        if system_fontdb().faces().next().is_none() {
            return;
        }
        let png = rasterize_svg_text_mode(LAYERED_SVG, 240, 60, None, false, true)
            .expect("layered svg rasterizes");
        assert!(png_alpha_pixels(&png) > 100,
            "real-font label paints pixels");
        let plain_text = "<svg xmlns='http://www.w3.org/2000/svg' \
            viewBox='0 0 240 60'><text x='8' y='40' \
            font-size='32' fill='#ffffff'>Sans default</text></svg>";
        let png = rasterize_svg_text_mode(plain_text, 240, 60, None, false, true)
            .expect("plain text svg rasterizes");
        assert!(png_alpha_pixels(&png) > 100,
            "unmarked <text> paints in system sans");
    }

    #[test]
    fn svg_text_fallback_paints_without_fonts() {
        // No-font machine: fallback stroke layer paints,
        // label is not silently blank (refs #570).
        let png = rasterize_svg_text_mode(LAYERED_SVG, 240, 60, None, false, false)
            .expect("layered svg rasterizes without fonts");
        assert!(png_alpha_pixels(&png) > 50,
            "fallback layer paints pixels");
        // Unmarked <text> without fonts drops (documented);
        // the rest of the SVG still renders.
        let unmarked = "<svg xmlns='http://www.w3.org/2000/svg' \
            viewBox='0 0 240 60'><rect width='240' height='60' \
            fill='#12351f'/><text x='8' y='40' font-size='32' \
            fill='#ffffff'>gone</text></svg>";
        let png = rasterize_svg_text_mode(unmarked, 240, 60, None, false, false)
            .expect("unmarked svg rasterizes without fonts");
        assert!(png_alpha_pixels(&png) > 1000, "shapes still paint");
    }

    #[test]
    fn inline_region_outline_variant_uploads_and_reuses() {
        // Refs #573: hovered region gets an outlined raster
        // variant; lookup hits it, static hover reuses it,
        // unhover returns to the base upload.
        let dir = std::env::temp_dir();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
            viewBox=\"0 0 100 80\" width=\"100\" height=\"80\">\
            <rect width=\"100\" height=\"80\" fill=\"#12351f\"/></svg>";
        let mut img = ratatui_shell::image_svg(svg, "flow");
        img.px_w = Some(100);
        img.px_h = Some(80);
        img.click_regions = vec![ClickRegion {
            id: "a".into(),
            action: "pick:a".into(),
            x: 0.1, y: 0.1, w: 0.4, h: 0.4, active: false,
        }];
        let tree = ratatui_shell::v_flex(vec![img]);
        let node = &tree.children[0];
        let image = node.image_key((10, 20)).unwrap().src;
        let state = RegionState {
            image,
            region: node.click_regions[0].clone(),
            pressed: false,
        };
        let mut mg = ModGraphics::new();
        let f = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        let _ = f.lookup("dock", node, None, (40, 20), (10, 20), &[0]);
        mg.note_canvas_seen(&f);
        let base = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        let base_id = base.lookup("dock", node, None, (40, 20), (10, 20), &[0]);
        assert!(base_id.is_some(), "base pixels");
        let hover = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, Some(state.clone()));
        let hover_id =
            hover.lookup("dock", node, None, (40, 20), (10, 20), &[0]);
        assert!(hover_id.is_some(), "outlined pixels lookup");
        assert_ne!(base_id, hover_id, "variant is its own upload");
        assert!(hover.uploads.is_empty(),
            "hover variant pre-warmed with base (refs #581)");
        let hover2 = mg.prepare(&[("dock", &tree, &dir)],
            (10, 20), (200, 200, 200), true, true, Some(state));
        assert!(hover2.uploads.is_empty(), "static hover reuses, idle-safe");
        assert_eq!(hover.ids, hover2.ids);
        // Outline actually paints: white ring pixels in RGBA.
        let (rgba, content) =
            rasterize_svg_text_rgba(svg, 400, 400, None, true, true).unwrap();
        let outlined = rasterize_svg_text_fit_outline(
            svg, 400, 400, &node.click_regions[0], false).unwrap();
        assert_ne!(outlined.len(), 0);
        assert!(content.2 > 0.0 && rgba.len() == 400 * 400 * 4);
    }

    #[test]
    fn hover_transitions_upload_and_delete_nothing_after_first_use() {
        // Refs #581: hover enter used to evict the base
        // upload (take_deletes) and leave re-uploaded the
        // whole PNG — kitty placement churn = flicker,
        // worst racing an agent-refresh frame. Base +
        // outline variants now stay live together:
        // transitions are placeholder-id swaps only.
        let dir = std::env::temp_dir();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
            viewBox=\"0 0 100 80\" width=\"100\" height=\"80\">\
            <rect width=\"100\" height=\"80\" fill=\"#12351f\"/></svg>";
        let mut img = ratatui_shell::image_svg(svg, "flow");
        img.px_w = Some(100);
        img.px_h = Some(80);
        img.click_regions = ["a", "b"].iter().enumerate().map(|(i, id)| {
            ClickRegion {
                id: (*id).into(),
                action: format!("pick:{id}"),
                x: 0.1 + 0.5 * i as f32, y: 0.1, w: 0.4, h: 0.4,
                active: false,
            }
        }).collect();
        let tree = ratatui_shell::v_flex(vec![img]);
        let node = &tree.children[0];
        let image = node.image_key((10, 20)).unwrap().src;
        let state = |i: usize, pressed: bool| RegionState {
            image: image.clone(),
            region: node.click_regions[i].clone(),
            pressed,
        };
        let mut mg = ModGraphics::new();
        let mut uploads = 0usize;
        let mut deletes = 0usize;
        let mut frame = |mg: &mut ModGraphics, st: Option<RegionState>| {
            let f = mg.prepare(&[("dock", &tree, &dir)],
                (10, 20), (200, 200, 200), true, true, st);
            let _ = f.lookup("dock", node, None, (40, 20), (10, 20), &[0]);
            mg.note_canvas_seen(&f);
            let up = f.uploads.len();
            let del = mg.take_deletes(&f).len();
            (up, del, f.lookup("dock", node, None, (40, 20), (10, 20), &[0]))
        };
        // Rect-recording frame, then base upload once.
        let _ = frame(&mut mg, None);
        let (up, del, base_id) = frame(&mut mg, None);
        assert!(up > 0 && del == 0 && base_id.is_some(), "base once");
        uploads += up; deletes += del;
        // Hover variants pre-warmed with the base:
        // even first hover A/B uploads/deletes nothing.
        for st in [state(0, false), state(1, false)] {
            let (up, del, id) = frame(&mut mg, Some(st));
            assert_eq!((up, del), (0, 0), "pre-warmed hover id-swap");
            assert!(id.is_some() && id != base_id);
        }
        // Pressed is first-use: one variant upload,
        // never a delete.
        let (up, del, id) = frame(&mut mg, Some(state(0, true)));
        assert!(up > 0, "first-use pressed variant uploads once");
        assert_eq!(del, 0, "pressed never deletes the base");
        assert!(id.is_some() && id != base_id);
        uploads += up; deletes += del;
        // Every later transition — leave, re-enter, move
        // A<->B, pressed, refresh frame with same hover —
        // uploads and deletes NOTHING.
        for st in [None, Some(state(0, false)), Some(state(0, false)),
                   Some(state(1, false)), None, Some(state(0, true)),
                   Some(state(0, false)), None] {
            let (up, del, id) = frame(&mut mg, st);
            assert_eq!((up, del), (0, 0),
                "hover transition must be id-swap only");
            assert!(id.is_some());
            uploads += up; deletes += del;
        }
        assert_eq!(deletes, 0);
        assert!(uploads > 0);
        // Node leaves: base + 3 retained variants delete.
        let empty = ratatui_shell::v_flex(vec![]);
        let f = mg.prepare(&[("dock", &empty, &dir)],
            (10, 20), (200, 200, 200), true, true, None);
        let del = mg.take_deletes(&f);
        assert_eq!(String::from_utf8_lossy(&del).matches("a=d").count(), 4,
            "departed picture deletes base + variants");
    }

    #[test]
    fn large_panel_variants_never_panic_on_cache_evict() {
        // Refs #608: large pane + big cell_px, base + 5
        // pre-warmed hover variants each rasterize at the
        // 1024px cap (4 MiB RGBA accounted), over the
        // 16 MiB cache budget. Evict must never remove
        // the just-inserted key ensure_inline is about
        // to upload — that was a resize/open panic
        // (rtui exited to shell, Rio stayed).
        let dir = std::env::temp_dir();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
            viewBox=\"0 0 100 80\" width=\"100\" height=\"80\">\
            <rect width=\"100\" height=\"80\" fill=\"#12351f\"/></svg>";
        let mut img = ratatui_shell::image_svg(svg, "flow");
        img.px_w = Some(100);
        img.px_h = Some(80);
        img.click_regions = (0..5).map(|i| ClickRegion {
            id: format!("n{i}"),
            action: format!("pick:n{i}"),
            x: 0.05 + 0.18 * i as f32, y: 0.1, w: 0.15, h: 0.4,
            active: false,
        }).collect();
        let tree = ratatui_shell::v_flex(vec![img]);
        let node = &tree.children[0];
        let mut mg = ModGraphics::new();
        for cells in [(96, 32), (80, 28), (96, 32), (60, 24), (96, 32)] {
            let f = mg.prepare(&[("dock", &tree, &dir)],
                (20, 40), (200, 200, 200), true, true, None);
            let _ = f.lookup("dock", node, None, cells, (20, 40), &[0]);
            mg.note_canvas_seen(&f);
            let _ = mg.take_deletes(&f);
            let f = mg.prepare(&[("dock", &tree, &dir)],
                (20, 40), (200, 200, 200), true, true, None);
            assert!(f.lookup("dock", node, None, cells, (20, 40), &[0]).is_some(),
                "base pixels at {cells:?}");
            mg.note_canvas_seen(&f);
            let _ = mg.take_deletes(&f);
        }
    }

    #[test]
    fn large_panel_variants_stay_within_byte_budget() {
        // Refs #610: 96x32 panel at cell 20x40 used to
        // rasterize base + 5 pre-warmed variants at
        // 1024x1024 (4 MiB decoded each, 24 MiB live).
        // Proportional cap + retained-variant byte
        // budget: 1024x683 (2.67 MiB), base + 4 variants
        // live (13.3 MiB), 5th region first-use only,
        // refresh/leave frames upload/delete nothing
        // (no pre-warm churn), resize never panics.
        assert_eq!(raster_dims(96, 32, (20, 40)), (1024, 683));
        assert_eq!(raster_dims(96, 32, (10, 20)), (960, 640),
            "normal size unchanged");
        let dir = std::env::temp_dir();
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \
            viewBox=\"0 0 100 80\" width=\"100\" height=\"80\">\
            <rect width=\"100\" height=\"80\" fill=\"#12351f\"/></svg>";
        let mut img = ratatui_shell::image_svg(svg, "flow");
        img.px_w = Some(100);
        img.px_h = Some(80);
        img.click_regions = (0..5).map(|i| ClickRegion {
            id: format!("n{i}"),
            action: format!("pick:n{i}"),
            x: 0.05 + 0.18 * i as f32, y: 0.1, w: 0.15, h: 0.4,
            active: false,
        }).collect();
        let tree = ratatui_shell::v_flex(vec![img]);
        let node = &tree.children[0];
        let image = node.image_key((20, 40)).unwrap().src;
        let state = |i: usize| RegionState {
            image: image.clone(),
            region: node.click_regions[i].clone(),
            pressed: false,
        };
        let mut mg = ModGraphics::new();
        let mut frame = |mg: &mut ModGraphics,
                         st: Option<RegionState>,
                         cells: (u16, u16)| {
            let f = mg.prepare(&[("dock", &tree, &dir)],
                (20, 40), (200, 200, 200), true, true, st);
            let id = f.lookup("dock", node, None, cells, (20, 40), &[0]);
            mg.note_canvas_seen(&f);
            let up = f.uploads.len();
            let del = mg.take_deletes(&f);
            (up, del, id)
        };
        // Rect-recording frame, then base + pre-warm.
        let _ = frame(&mut mg, None, (96, 32));
        let (up, del, id) = frame(&mut mg, None, (96, 32));
        assert!(up > 0 && del.is_empty() && id.is_some());
        assert_eq!(mg.live.len(), 1, "large: base only, no pre-warm");
        assert!(mg.variant_bytes() <= MAX_RETAINED_VARIANT_BYTES,
            "variant bytes {} over budget", mg.variant_bytes());
        let live_bytes: usize = mg.cache.values()
            .map(|c| c.rgba_bytes).sum();
        assert!(live_bytes < 3 * 1024 * 1024,
            "live decoded {live_bytes} (was 24 MiB)");
        // Refresh silent; first hover each large region
        // uploads once (flicker tradeoff), then retained
        // transitions are id-swap only.
        let (up, del, _) = frame(&mut mg, None, (96, 32));
        assert_eq!((up, del.len()), (0, 0), "refresh silent");
        for i in [0usize, 3] {
            let (up, del, id) = frame(&mut mg, Some(state(i)), (96, 32));
            assert!(up > 0 && del.is_empty() && id.is_some(),
                "first-use large hover uploads once");
        }
        for st in [None, Some(state(0)), Some(state(3)), None] {
            let (up, del, id) = frame(&mut mg, st, (96, 32));
            assert_eq!((up, del.len()), (0, 0), "retained no churn");
            assert!(id.is_some());
        }
        // 5th region is first-use: one upload, oldest
        // retained variant released (one delete), budget
        // still held; then refresh/leave are silent.
        let (up, del, id) = frame(&mut mg, Some(state(4)), (96, 32));
        assert!(up > 0 && id.is_some(), "first-use uploads once");
        assert_eq!(String::from_utf8_lossy(&del).matches("a=d").count(), 1,
            "oldest variant released, base kept");
        assert!(mg.variant_bytes() <= MAX_RETAINED_VARIANT_BYTES);
        assert_eq!(mg.live.len(), 3, "base + 2 retained within 6MiB");
        for st in [Some(state(4)), None, Some(state(4)), None] {
            let (up, del, id) = frame(&mut mg, st, (96, 32));
            assert_eq!((up, del.len()), (0, 0),
                "released variant is not re-pre-warmed");
            assert!(id.is_some());
        }
        // Resize sequence at large cell_px: base pixels
        // every size, no panic (refs #608 path).
        for cells in [(80, 28), (96, 32), (60, 24), (96, 32)] {
            let _ = frame(&mut mg, None, cells);
            let (_, _, id) = frame(&mut mg, None, cells);
            assert!(id.is_some(), "base pixels at {cells:?}");
            assert!(mg.variant_bytes()
                <= MAX_RETAINED_VARIANT_BYTES);
        }
    }
}
