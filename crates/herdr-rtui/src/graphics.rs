//! Kitty graphics in the attached pane (refs #456, design A):
//! viewer-side only, hc untouched. Upstream hc already forwards
//! kitty APC raw to attach viewers and holds DA1/`0n` briefly
//! for a viewer answer; this module is the viewer half:
//!
//! - [`StreamParser`] splits the attach byte stream into text
//!   (for the VT grid) and kitty commands, across chunk bounds.
//! - [`Graphics`] tracks transmitted images, remaps ids into an
//!   rtui namespace, enforces caps, and decides replies and
//!   placement intents. It never decodes pixels: the base64
//!   payload passes through to the outer terminal.
//! - [`probe_outer`] asks the outer terminal once at startup
//!   whether kitty graphics work there. A pane query is only
//!   answered OK when the outer terminal really said OK —
//!   never lie, tools keep their own fallbacks.
//!
//! Security: only direct transmission (`t=d`) is accepted.
//! `t=f`/`t=s`/`t=t` would make the outer terminal read local
//! files / shared memory on a pane program's say-so (the pane
//! may be on another machine), so they are refused. Deletes
//! are scoped to images this module uploaded; a pane `d=a`
//! never deletes outer-terminal images it does not own.
//!
//! Rendering (placeholder cells vs classic placement) is the
//! caller's half; this module emits renderer-neutral intents.
//!
//! Principle: Mods fit the layout (primary), UI (secondary).
//! Class: generic-adoptable.
//! Boundary: viewer-side kitty graphics with caps; hc untouched and forged sequences from pane programs are stripped.
//! Stock upstream: degrades honestly — braille/text fallback when the terminal does not answer kitty.

use std::collections::HashMap;

/// Per-image base64 payload cap. A 4K RGBA frame is ~44 MB of
/// base64; pane images are far smaller. Refuse, don't OOM.
pub const MAX_IMAGE_B64: usize = 8 * 1024 * 1024;
/// Total stored payload cap across images (evict oldest).
pub const MAX_TOTAL_B64: usize = 32 * 1024 * 1024;
/// Stored image count cap (evict oldest).
pub const MAX_IMAGES: usize = 64;
/// One APC sequence cap while streaming (a chunk is ~4 KB in
/// practice; this only stops unbounded buffering).
const MAX_APC: usize = MAX_IMAGE_B64 + 4096;
/// Outer ids stay under 2^24 so a placeholder foreground
/// truecolor can encode the id exactly.
const OUTER_ID_LIMIT: u32 = 1 << 24;

/// One outer-id allocator for pane images AND mod images
/// (refs #465): placeholder fg encodes the id, so the two
/// must never collide in the same outer terminal.
static NEXT_OUTER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn alloc_outer_id() -> u32 {
    use std::sync::atomic::Ordering;
    loop {
        let cur = NEXT_OUTER.load(Ordering::Relaxed);
        if cur == 0 || cur >= OUTER_ID_LIMIT {
            let base = outer_id_base();
            if NEXT_OUTER
                .compare_exchange(cur, base + 1, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return base;
            }
        } else if NEXT_OUTER
            .compare_exchange(cur, cur + 1, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            return cur;
        }
    }
}

/// Minimal base64 (RFC 4648, padded) — no new dependency.
pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Upload bytes for a mod image (refs #465): PNG (`f=100`)
/// virtual placement, quiet, chunked at 4096 like pane images.
pub fn mod_upload_bytes(id: u32, cols: u16, rows: u16, png: &[u8]) -> Vec<u8> {
    let payload = base64_encode(png);
    let mut out = Vec::new();
    let chunks: Vec<&str> = payload
        .as_bytes()
        .chunks(4096)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let more = i + 1 < chunks.len();
        if i == 0 {
            out.extend_from_slice(
                format!("\x1b_Ga=T,U=1,i={id},c={cols},r={rows},f=100,q=2,m={};{chunk}\x1b\\", more as u8)
                    .as_bytes(),
            );
        } else {
            out.extend_from_slice(format!("\x1b_Gm={};{chunk}\x1b\\", more as u8).as_bytes());
        }
    }
    out
}

fn outer_id_base() -> u32 {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    0x100000 + ((pid.wrapping_mul(2654435761) ^ nanos) % 0xE00000)
}

/// What the outer terminal told us at startup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OuterCaps {
    /// Plain kitty query answered OK.
    pub kitty: bool,
    /// Feature query (`e=T,U=1`) advertised `U=1`. Some
    /// terminals paint placeholders without answering feature
    /// queries, so false means "not advertised", not "no".
    pub placeholder_feature: bool,
    /// Cell size in pixels from `CSI 16 t`, when answered.
    pub cell_px: Option<(u16, u16)>,
    /// Rio X-window capture acked the startup probe
    /// (refs #468). False = not Rio / no support: capture
    /// requests get an honest message, never a fake.
    pub rio_xwindow: bool,
}

/// One parsed kitty command: control keys + base64 payload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub keys: Vec<(String, String)>,
    pub payload: String,
}

impl Command {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
    pub fn num(&self, key: &str) -> Option<u32> {
        self.get(key).and_then(|v| v.parse().ok())
    }
    pub fn action(&self) -> Option<char> {
        self.get("a").and_then(|v| v.chars().next())
    }
}

/// A piece of the attach stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    /// Bytes for the VT grid, untouched.
    Text(Vec<u8>),
    /// A complete kitty APC command (stripped from the grid).
    Kitty(Command),
}

/// Incremental splitter for the attach stream. Kitty APC
/// (`ESC _ G ... ESC \`) becomes [`Segment::Kitty`]; everything
/// else passes through as text, including other APC/OSC/CSI.
/// A partial APC at a chunk boundary is held, never guessed.
#[derive(Default)]
pub struct StreamParser {
    buf: Vec<u8>,
    /// Forged Rio capture sequences stripped from the pane
    /// stream (refs #468): only rtui may emit those, and
    /// only after a user gesture. Counted so the strip is
    /// observable, not incidental.
    pub stripped_xwindow: usize,
}

impl StreamParser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Segment> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            match find_kitty_apc(&self.buf) {
                Apc::Complete { start, end, forged } => {
                    if start > 0 {
                        out.push(Segment::Text(self.buf[..start].to_vec()));
                    }
                    if forged {
                        // Pane-forged Rio capture request:
                        // drop it whole, never forward.
                        self.stripped_xwindow += 1;
                    } else {
                        let body = &self.buf[start + 3..end - 2];
                        out.push(Segment::Kitty(parse_command(body)));
                    }
                    self.buf.drain(..end);
                }
                Apc::Partial { start } => {
                    if self.buf.len() > MAX_APC {
                        // Oversized APC: drop it whole rather
                        // than buffering forever or leaking
                        // payload into the grid as text.
                        self.buf.clear();
                        break;
                    }
                    if start > 0 {
                        out.push(Segment::Text(self.buf[..start].to_vec()));
                        self.buf.drain(..start);
                    }
                    break;
                }
                Apc::None { safe } => {
                    if safe > 0 {
                        out.push(Segment::Text(self.buf[..safe].to_vec()));
                        self.buf.drain(..safe);
                    }
                    if self.buf.len() > MAX_APC {
                        // Unterminated non-kitty APC held too
                        // long: drop it, keep the stream live.
                        self.buf.clear();
                    }
                    break;
                }
            }
        }
        out
    }
}

enum Apc {
    /// Complete kitty (or forged XW) APC at `start..end`
    /// (end past `ESC \`).
    Complete {
        start: usize,
        end: usize,
        forged: bool,
    },
    /// A kitty APC starts at `start` but has no terminator yet.
    Partial { start: usize },
    /// No kitty APC; first `safe` bytes are plain text (the
    /// tail may be a split `ESC` / `ESC _` prefix).
    None { safe: usize },
}

fn find_kitty_apc(buf: &[u8]) -> Apc {
    let mut i = 0;
    while i < buf.len() {
        if buf[i] != 0x1b {
            i += 1;
            continue;
        }
        // Possible APC opener at i.
        if i + 1 >= buf.len() {
            return Apc::None { safe: i };
        }
        if buf[i + 1] != b'_' {
            i += 1;
            continue;
        }
        if i + 2 >= buf.len() {
            return Apc::None { safe: i };
        }
        // Rio capture APC (`ESC _ XW;...`, refs #468) in a
        // pane stream is forged by definition — only rtui
        // emits it, to the outer terminal. Strip it whole.
        // A split `X` / `XW` prefix at the chunk tail is
        // held, never guessed.
        let tail = &buf[i + 2..];
        if tail == b"X" || tail == b"XW" {
            return Apc::None { safe: i };
        }
        if tail.starts_with(b"XW;") {
            match find_st(buf, i + 5) {
                Some(end) => {
                    return Apc::Complete {
                        start: i,
                        end,
                        forged: true,
                    }
                }
                None => return Apc::Partial { start: i },
            }
        }
        if buf[i + 2] != b'G' {
            // Other APC: skip to its terminator so a kitty
            // opener inside it is not mistaken for a command.
            match find_st(buf, i + 2) {
                Some(end) => i = end,
                None => return Apc::None { safe: i },
            }
            continue;
        }
        match find_st(buf, i + 3) {
            Some(end) => {
                return Apc::Complete {
                    start: i,
                    end,
                    forged: false,
                }
            }
            None => return Apc::Partial { start: i },
        }
    }
    Apc::None { safe: buf.len() }
}

/// Index just past the next `ESC \` at or after `from`.
fn find_st(buf: &[u8], from: usize) -> Option<usize> {
    let mut i = from;
    while i + 1 < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'\\' {
            return Some(i + 2);
        }
        i += 1;
    }
    None
}

fn parse_command(body: &[u8]) -> Command {
    let text = String::from_utf8_lossy(body);
    let (ctrl, payload) = match text.split_once(';') {
        Some((c, p)) => (c, p),
        None => (text.as_ref(), ""),
    };
    let keys = ctrl
        .split(',')
        .filter_map(|field| {
            let (k, v) = field.split_once('=')?;
            (!k.is_empty()).then(|| (k.to_string(), v.to_string()))
        })
        .collect();
    Command {
        keys,
        payload: payload.to_string(),
    }
}

/// A placement the renderer should show in the pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Fresh outer-terminal image id for this placement
    /// (cloned upload; see [`Graphics`]).
    pub outer_id: u32,
    /// Base64 payload chunks, passthrough, no decode.
    pub payload: String,
    /// Transmission keys to re-emit (`f`, `s`, `v`, `o`).
    pub transmit: Vec<(String, String)>,
    /// Display keys from the program (`x`, `y`, `w`, `h`,
    /// `X`, `Y`, `z`), validated numeric, passthrough.
    pub display: Vec<(String, String)>,
    pub cols: u16,
    pub rows: u16,
    /// `C=1`: cursor stays. Otherwise it moves right `cols`
    /// and down `rows` from the placement origin.
    pub cursor_stays: bool,
    /// Program asked for a virtual placement (`U=1`) and will
    /// print its own placeholder cells (fg = program id).
    /// Renderer must not double-place; see module docs.
    pub program_virtual: bool,
}

/// What handling one command produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Bytes to send back through attach DATA to the program.
    Reply(Vec<u8>),
    /// Show this placement at the grid cursor.
    Place(Placement),
    /// Delete this outer image (evicted / replaced / scoped
    /// delete). Renderer emits `a=d,d=I,i=<id>` to the outer.
    DeleteOuter(u32),
}

struct StoredImage {
    payload: String,
    transmit: Vec<(String, String)>,
    width_px: Option<u32>,
    height_px: Option<u32>,
    /// Outer clones placed from this image: (outer id,
    /// program placement id `p=` when given).
    clones: Vec<(u32, Option<u32>)>,
    seq: u64,
}

/// Image store + command handling for one attached pane.
/// A fresh `Graphics` per attach: ids never leak across panes.
pub struct Graphics {
    caps: OuterCaps,
    /// Whether the chosen renderer uses unicode placeholders;
    /// only affects the feature-query answer.
    placeholder_renderer: bool,
    /// Program image id -> stored image.
    by_id: HashMap<u32, StoredImage>,
    /// Program image number (`I=`) -> newest program id.
    by_number: HashMap<u32, u32>,
    /// Chunked upload in progress: first command + payload.
    chunk: Option<(Command, String)>,
    next_seq: u64,
    total_b64: usize,
}

impl Graphics {
    pub fn new(caps: OuterCaps, placeholder_renderer: bool) -> Self {
        Graphics {
            caps,
            placeholder_renderer,
            by_id: HashMap::new(),
            by_number: HashMap::new(),
            chunk: None,
            // Start at a per-process offset, away from small
            // ids other programs in the outer terminal may
            // use. Not a guarantee: the outer id space is
            // shared, and placeholder fg must encode the id.
            next_seq: 1,
            total_b64: 0,
        }
    }

    fn alloc_outer(&mut self) -> u32 {
        alloc_outer_id()
    }

    /// Handle one kitty command. `pane_cols`/`pane_rows` bound
    /// placement size; cursor position is the renderer's.
    pub fn handle(&mut self, cmd: Command, pane_cols: u16, pane_rows: u16) -> Vec<Event> {
        // Chunked transmission: only the first chunk carries
        // control keys; the rest carry `m=` alone.
        if let Some((first, mut payload)) = self.chunk.take() {
            if cmd.action().is_none() {
                payload.push_str(&cmd.payload);
                if payload.len() > MAX_IMAGE_B64 {
                    return self.error(&first, "EINVAL: image too large");
                }
                if cmd.num("m") == Some(1) {
                    self.chunk = Some((first, payload));
                    return Vec::new();
                }
                let mut whole = first;
                whole.payload = payload;
                return self.handle_whole(whole, pane_cols, pane_rows);
            }
            // A new action aborts the partial upload.
            drop(payload);
        }
        if cmd.num("m") == Some(1) && matches!(cmd.action(), Some('t' | 'T' | 'q' | 'f')) {
            if cmd.payload.len() > MAX_IMAGE_B64 {
                return self.error(&cmd, "EINVAL: image too large");
            }
            let payload = cmd.payload.clone();
            self.chunk = Some((cmd, payload));
            return Vec::new();
        }
        self.handle_whole(cmd, pane_cols, pane_rows)
    }

    fn handle_whole(&mut self, cmd: Command, pane_cols: u16, pane_rows: u16) -> Vec<Event> {
        match cmd.action() {
            Some('q') => self.query(&cmd),
            Some('t') => self.transmit(cmd, false, pane_cols, pane_rows),
            Some('T') => self.transmit(cmd, true, pane_cols, pane_rows),
            Some('p') => self.place(&cmd, pane_cols, pane_rows),
            Some('d') => self.delete(&cmd),
            Some('f' | 'a' | 'c') => {
                self.error(&cmd, "ENOTSUPPORTED: animation not supported in pane")
            }
            _ => self.error(&cmd, "EINVAL: unknown kitty action"),
        }
    }

    /// Validate transmission keys. Ok = (width, height) px
    /// when known. Only `t=d` ever passes.
    fn validate_transmit(&self, cmd: &Command) -> Result<(Option<u32>, Option<u32>), &'static str> {
        match cmd.get("t") {
            None | Some("d") => {}
            Some(_) => return Err("EINVAL: only direct transmission (t=d) in pane"),
        }
        if cmd.payload.len() > MAX_IMAGE_B64 {
            return Err("EINVAL: image too large");
        }
        if !cmd
            .payload
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return Err("EINVAL: payload is not base64");
        }
        let format = cmd.num("f").unwrap_or(32);
        let (mut w, mut h) = (cmd.num("s"), cmd.num("v"));
        match format {
            24 | 32 => {
                if w.is_none() || h.is_none() {
                    return Err("EINVAL: RGB/RGBA needs s and v");
                }
            }
            100 => {
                if w.is_none() || h.is_none() {
                    if let Some((pw, ph)) = png_dimensions(&cmd.payload) {
                        w = Some(pw);
                        h = Some(ph);
                    }
                }
            }
            _ => return Err("EINVAL: unsupported format"),
        }
        if w == Some(0) || h == Some(0) {
            return Err("EINVAL: zero image size");
        }
        Ok((w, h))
    }

    fn query(&mut self, cmd: &Command) -> Vec<Event> {
        // Feature query: answer only what we really support.
        if let Some(feature) = cmd.get("e") {
            if !self.caps.kitty || feature != "T" {
                return Vec::new();
            }
            let mut keys = format!("i={}", cmd.num("i").unwrap_or(0));
            keys.push_str(",e=T");
            if self.placeholder_renderer && cmd.get("U") == Some("1") {
                keys.push_str(",U=1");
            }
            if cmd.get("C") == Some("1") {
                keys.push_str(",C=1");
            }
            return vec![Event::Reply(format!("\x1b_G{keys};OK\x1b\\").into_bytes())];
        }
        if !self.caps.kitty {
            // No kitty outer: silence. DA1/0n after the query
            // tells the program images do not work here.
            return Vec::new();
        }
        match self.validate_transmit(cmd) {
            Ok(_) => self.ok(cmd, None),
            Err(msg) => self.error(cmd, msg),
        }
    }

    fn transmit(
        &mut self,
        cmd: Command,
        display: bool,
        pane_cols: u16,
        pane_rows: u16,
    ) -> Vec<Event> {
        // No kitty outer: still tracked so the renderer can
        // reserve the cursor-advance rows as blank space, but
        // never answered OK (see query) and never uploaded.
        let (w, h) = match self.validate_transmit(&cmd) {
            Ok(v) => v,
            Err(msg) => return self.error(&cmd, msg),
        };
        if cmd.get("U") == Some("1") && !display {
            // Virtual placement without display is a=p's job;
            // a=t,U=1 is not a shape we honor.
            return self.error(&cmd, "EINVAL: U=1 needs a=T or a=p");
        }
        // Resolve the program-side id. Anonymous uploads get a
        // private id no program can address later.
        let (prog_id, allocated) = match (cmd.num("i"), cmd.num("I")) {
            (Some(i), None) => (i, None),
            (None, Some(n)) => {
                let id = self.alloc_outer();
                self.by_number.insert(n, id);
                (id, Some(id))
            }
            (None, None) => (self.alloc_outer(), None),
            (Some(_), Some(_)) => return self.error(&cmd, "EINVAL: both i and I"),
        };
        let transmit: Vec<(String, String)> = ["f", "s", "v", "o"]
            .iter()
            .filter_map(|k| cmd.get(k).map(|v| (k.to_string(), v.to_string())))
            .collect();
        let mut events = Vec::new();
        // Re-transmitting an id replaces the image and its
        // placements (kitty semantics).
        if let Some(old) = self.by_id.remove(&prog_id) {
            self.total_b64 -= old.payload.len();
            events.extend(old.clones.into_iter().map(|(id, _)| Event::DeleteOuter(id)));
        }
        self.total_b64 += cmd.payload.len();
        let seq = self.next_seq;
        self.next_seq += 1;
        self.by_id.insert(
            prog_id,
            StoredImage {
                payload: cmd.payload.clone(),
                transmit,
                width_px: w,
                height_px: h,
                clones: Vec::new(),
                seq,
            },
        );
        events.extend(self.evict(prog_id));
        if display {
            events.extend(self.make_placement(prog_id, &cmd, pane_cols, pane_rows));
        }
        events.extend(self.ok(&cmd, allocated));
        events
    }

    fn place(&mut self, cmd: &Command, pane_cols: u16, pane_rows: u16) -> Vec<Event> {
        let prog_id = match (cmd.num("i"), cmd.num("I")) {
            (Some(i), None) => Some(i),
            (None, Some(n)) => self.by_number.get(&n).copied(),
            _ => None,
        };
        let Some(prog_id) = prog_id.filter(|id| self.by_id.contains_key(id)) else {
            return self.error(cmd, "ENOENT: no such image in pane");
        };
        let mut events = self.make_placement(prog_id, cmd, pane_cols, pane_rows);
        events.extend(self.ok(cmd, None));
        events
    }

    /// Clone-upload placement: every placement gets a fresh
    /// outer id, so placement ids, retransmits and deletes
    /// never alias each other in the outer terminal.
    fn make_placement(
        &mut self,
        prog_id: u32,
        cmd: &Command,
        pane_cols: u16,
        pane_rows: u16,
    ) -> Vec<Event> {
        let Some(image) = self.by_id.get(&prog_id) else {
            return Vec::new();
        };
        let (cols, rows) = placement_cells(
            cmd.num("c"),
            cmd.num("r"),
            image.width_px,
            image.height_px,
            self.caps.cell_px,
            pane_cols,
            pane_rows,
        );
        let payload = image.payload.clone();
        let transmit = image.transmit.clone();
        let outer_id = self.alloc_outer();
        let placement = Placement {
            outer_id,
            payload,
            transmit,
            display: ["x", "y", "w", "h", "X", "Y", "z"]
                .iter()
                .filter_map(|k| {
                    cmd.get(k)
                        .filter(|v| v.parse::<i64>().is_ok())
                        .map(|v| (k.to_string(), v.to_string()))
                })
                .collect(),
            cols,
            rows,
            cursor_stays: cmd.num("C") == Some(1),
            program_virtual: cmd.get("U") == Some("1"),
        };
        if !placement.program_virtual {
            if let Some(image) = self.by_id.get_mut(&prog_id) {
                image.clones.push((outer_id, cmd.num("p")));
            }
        }
        vec![Event::Place(placement)]
    }

    fn delete(&mut self, cmd: &Command) -> Vec<Event> {
        let mode = cmd.get("d").and_then(|v| v.chars().next()).unwrap_or('a');
        let mut events = Vec::new();
        let drop_image = |g: &mut Self, prog_id: u32, events: &mut Vec<Event>| {
            if let Some(old) = g.by_id.remove(&prog_id) {
                g.total_b64 -= old.payload.len();
                events.extend(old.clones.into_iter().map(|(id, _)| Event::DeleteOuter(id)));
            }
        };
        match mode {
            // All placements *we* own. Never a bare outer d=a:
            // the outer screen is shared with other programs.
            'a' | 'A' => {
                let ids: Vec<u32> = self.by_id.keys().copied().collect();
                for id in ids {
                    drop_image(self, id, &mut events);
                }
            }
            'i' | 'I' => {
                if let (Some(id), Some(p)) = (cmd.num("i"), cmd.num("p")) {
                    // Placement-scoped: only that clone dies,
                    // the stored image stays placeable.
                    if let Some(image) = self.by_id.get_mut(&id) {
                        let mut kept = Vec::new();
                        for (outer, placement) in image.clones.drain(..) {
                            if placement == Some(p) {
                                events.push(Event::DeleteOuter(outer));
                            } else {
                                kept.push((outer, placement));
                            }
                        }
                        image.clones = kept;
                    }
                } else if let Some(id) = cmd.num("i") {
                    drop_image(self, id, &mut events);
                }
            }
            'n' | 'N' => {
                if let Some(id) = cmd.num("I").and_then(|n| self.by_number.get(&n).copied()) {
                    drop_image(self, id, &mut events);
                }
            }
            'r' | 'R' => {
                let (lo, hi) = (cmd.num("x").unwrap_or(0), cmd.num("y").unwrap_or(0));
                let ids: Vec<u32> = self
                    .by_id
                    .keys()
                    .copied()
                    .filter(|id| *id >= lo && *id <= hi)
                    .collect();
                for id in ids {
                    drop_image(self, id, &mut events);
                }
            }
            // Position/z-index selectors: we do not track
            // placement positions here; honest no-op rather
            // than deleting the wrong outer images.
            _ => {}
        }
        events.extend(self.ok(cmd, None));
        events
    }

    /// Evict oldest stored images until caps hold. The image
    /// just stored (`keep`) is never evicted by its own insert.
    fn evict(&mut self, keep: u32) -> Vec<Event> {
        let mut events = Vec::new();
        while self.by_id.len() > MAX_IMAGES || self.total_b64 > MAX_TOTAL_B64 {
            let Some(oldest) = self
                .by_id
                .iter()
                .filter(|(id, _)| **id != keep)
                .min_by_key(|(_, img)| img.seq)
                .map(|(id, _)| *id)
            else {
                break;
            };
            if let Some(old) = self.by_id.remove(&oldest) {
                self.total_b64 -= old.payload.len();
                events.extend(old.clones.into_iter().map(|(id, _)| Event::DeleteOuter(id)));
            }
        }
        events
    }

    /// All outer ids currently placed (for detach cleanup).
    pub fn placed_outer_ids(&self) -> Vec<u32> {
        self.by_id
            .values()
            .flat_map(|i| i.clones.iter().map(|(id, _)| *id))
            .collect()
    }

    fn ok(&self, cmd: &Command, allocated: Option<u32>) -> Vec<Event> {
        if !self.caps.kitty || cmd.num("q") == Some(1) {
            return Vec::new();
        }
        reply(cmd, allocated, "OK")
    }

    fn error(&self, cmd: &Command, msg: &str) -> Vec<Event> {
        if cmd.num("q") == Some(2) {
            return Vec::new();
        }
        reply(cmd, None, msg)
    }
}

/// Reply addressed the way the program addressed us, so hc's
/// per-viewer correlation matches it to the held DA1/`0n`.
/// Anonymous commands (no `i`/`I`) get no reply, per spec.
fn reply(cmd: &Command, allocated: Option<u32>, body: &str) -> Vec<Event> {
    let mut keys = Vec::new();
    if let Some(id) = allocated {
        keys.push(format!("i={id}"));
    } else if let Some(i) = cmd.num("i") {
        keys.push(format!("i={i}"));
    }
    if let Some(n) = cmd.num("I") {
        keys.push(format!("I={n}"));
    }
    if let Some(p) = cmd.num("p") {
        keys.push(format!("p={p}"));
    }
    if keys.is_empty() {
        return Vec::new();
    }
    vec![Event::Reply(
        format!("\x1b_G{};{}\x1b\\", keys.join(","), body).into_bytes(),
    )]
}

/// Placement size in cells. Both `c`/`r` given: as asked
/// (bounded by the pane). One given: the other from aspect.
/// Neither: pixel size over outer cell size. Unknown pixels
/// (PNG without IHDR read): a modest default box.
fn placement_cells(
    c: Option<u32>,
    r: Option<u32>,
    w_px: Option<u32>,
    h_px: Option<u32>,
    cell_px: Option<(u16, u16)>,
    pane_cols: u16,
    pane_rows: u16,
) -> (u16, u16) {
    let (cell_w, cell_h) = cell_px.unwrap_or((10, 20));
    let aspect = match (w_px, h_px) {
        (Some(w), Some(h)) if w > 0 && h > 0 => Some((w as f64, h as f64)),
        _ => None,
    };
    let (cols, rows) = match (c, r) {
        (Some(c), Some(r)) => (c, r),
        (Some(c), None) => {
            let rows = aspect
                .map(|(w, h)| ((c as f64 * cell_w as f64) * h / w / cell_h as f64).ceil() as u32)
                .unwrap_or(1);
            (c, rows)
        }
        (None, Some(r)) => {
            let cols = aspect
                .map(|(w, h)| ((r as f64 * cell_h as f64) * w / h / cell_w as f64).ceil() as u32)
                .unwrap_or(1);
            (cols, r)
        }
        (None, None) => match aspect {
            Some((w, h)) => (
                (w / cell_w as f64).ceil() as u32,
                (h / cell_h as f64).ceil() as u32,
            ),
            None => (16, 8),
        },
    };
    (
        cols.clamp(1, (pane_cols.max(1) as u32).min(DIACRITICS.len() as u32)) as u16,
        rows.clamp(1, (pane_rows.max(1) as u32).min(DIACRITICS.len() as u32)) as u16,
    )
}

/// PNG width/height from the IHDR chunk, reading only the
/// base64 prefix. No pixel decode.
fn png_dimensions(payload_b64: &str) -> Option<(u32, u32)> {
    let bytes = b64_decode_prefix(payload_b64, 32)?;
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

fn b64_decode_prefix(s: &str, want: usize) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while out.len() < want && i + 4 <= bytes.len() {
        let mut acc = 0u32;
        let mut pad = 0;
        for &b in &bytes[i..i + 4] {
            if b == b'=' {
                pad += 1;
                acc <<= 6;
            } else {
                acc = (acc << 6) | val(b)?;
            }
        }
        out.push((acc >> 16) as u8);
        if pad < 2 {
            out.push((acc >> 8) as u8);
        }
        if pad < 1 {
            out.push(acc as u8);
        }
        i += 4;
    }
    Some(out)
}

/// Probe query bytes: plain kitty query, placeholder feature
/// query, cell-size query, Rio X-window query, DA1
/// terminator. Reply parsing is [`parse_probe_reply`]. DA1
/// alone does NOT end the probe: Rio answers DA1
/// synchronously in its VT thread but forwards the XW query
/// to its frontend event loop, so the ack can land after
/// DA1. [`probe_outer`] grace-waits for that ack.
pub const PROBE_ID: u32 = 0xFFFFF1;
pub const PROBE_FEATURE_ID: u32 = 0xFFFFF2;

pub fn probe_query() -> Vec<u8> {
    let mut q = format!(
        "\x1b_Gi={PROBE_ID},s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\
         \x1b_Ga=q,i={PROBE_FEATURE_ID},e=T,U=1\x1b\\\
         \x1b[16t"
    )
    .into_bytes();
    // Rio X-window capture query (refs #468) before the DA1
    // terminator, so its ack lands in the same window.
    q.extend(crate::xwindow::query_bytes());
    q.extend(b"\x1b[c");
    q
}

/// Parse whatever the outer terminal sent back. Unknown or
/// absent replies leave caps false — never assume support.
pub fn parse_probe_reply(data: &[u8]) -> OuterCaps {
    let text = String::from_utf8_lossy(data);
    let mut caps = OuterCaps::default();
    caps.kitty = text
        .split("\x1b\\")
        .any(|seg| seg.contains(&format!("i={PROBE_ID}")) && seg.contains(";OK"));
    if caps.kitty && text.contains("U=1") && text.contains(&format!("i={PROBE_FEATURE_ID}")) {
        caps.placeholder_feature = true;
    }
    // CSI 6 ; height ; width t
    if let Some(pos) = text.find("\x1b[6;") {
        let rest = &text[pos + 4..];
        if let Some(end) = rest.find('t') {
            let mut parts = rest[..end].split(';');
            if let (Some(h), Some(w)) = (parts.next(), parts.next()) {
                if let (Ok(h), Ok(w)) = (h.parse::<u16>(), w.parse::<u16>()) {
                    if w > 0 && h > 0 {
                        caps.cell_px = Some((w, h));
                    }
                }
            }
        }
    }
    caps.rio_xwindow = crate::xwindow::ack_ok(data);
    caps
}

/// True when `data` contains a DA1 reply (probe terminator).
pub fn probe_done(data: &[u8]) -> bool {
    // ESC [ ? ... c
    let mut i = 0;
    while i + 2 < data.len() {
        if data[i] == 0x1b && data[i + 1] == b'[' && data[i + 2] == b'?' {
            let mut j = i + 3;
            while j < data.len() && (data[j].is_ascii_digit() || data[j] == b';') {
                j += 1;
            }
            if j < data.len() && data[j] == b'c' {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Grace after DA1 for Rio's async XW ack (refs #468).
/// Non-Rio terminals never ack, so this is also the bounded
/// startup cost there: DA1 normally arrives instantly, so
/// worst case is ~150 ms once at startup. Rio acking sooner
/// (ok=1 or ok=0) ends the probe immediately.
pub const PROBE_ACK_GRACE_MS: u64 = 150;
/// Hard cap for the whole probe window.
pub const PROBE_TOTAL_MS: u64 = 400;

/// Pure stop decision: stop when the XW ack has been seen,
/// or when DA1 arrived at least `PROBE_ACK_GRACE_MS` ago
/// (`since_da1`), whichever first. No DA1 yet: keep waiting
/// (the caller's total deadline still bounds it).
pub fn probe_should_stop(data: &[u8], since_da1: Option<std::time::Duration>) -> bool {
    if crate::xwindow::ack_seen(data) {
        return true;
    }
    match since_da1 {
        Some(elapsed) => elapsed >= std::time::Duration::from_millis(PROBE_ACK_GRACE_MS),
        None => false,
    }
}

/// Ask the outer terminal once. Call after raw mode, before
/// the event loop starts reading stdin, so replies are not
/// eaten as keystrokes. Bounded: XW ack, DA1 + grace, or
/// total timeout. Bytes typed during the probe window are
/// discarded with the replies. A final nonblocking drain
/// swallows any ack bytes already buffered so they can
/// never leak into the TUI as typed text.
#[cfg(unix)]
pub fn probe_outer(out: &mut impl std::io::Write) -> OuterCaps {
    use std::io::Read;
    if out.write_all(&probe_query()).is_err() || out.flush().is_err() {
        return OuterCaps::default();
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(PROBE_TOTAL_MS);
    let mut data = Vec::new();
    let mut stdin = std::io::stdin().lock();
    let mut da1_at: Option<std::time::Instant> = None;
    loop {
        let now = std::time::Instant::now();
        if da1_at.is_none() && probe_done(&data) {
            da1_at = Some(now);
        }
        if now >= deadline || probe_should_stop(&data, da1_at.map(|t| now - t)) {
            break;
        }
        // Wake at the grace expiry at the latest.
        let mut wake = deadline;
        if let Some(t) = da1_at {
            wake = wake.min(t + std::time::Duration::from_millis(PROBE_ACK_GRACE_MS));
        }
        let timeout_ms = (wake - now).as_millis().min(50) as i32;
        let mut pfd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
        if ready > 0 && pfd.revents & libc::POLLIN != 0 {
            let mut chunk = [0u8; 1024];
            match stdin.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => data.extend_from_slice(&chunk[..n]),
                Err(_) => break,
            }
        }
    }
    // Drain whatever is already buffered (late ack tail)
    // without waiting: it belongs to the probe, not the TUI.
    for _ in 0..8 {
        let mut pfd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut pfd, 1, 0) };
        if ready <= 0 || pfd.revents & libc::POLLIN == 0 {
            break;
        }
        let mut chunk = [0u8; 1024];
        match stdin.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => data.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    parse_probe_reply(&data)
}

#[cfg(not(unix))]
pub fn probe_outer(_out: &mut impl std::io::Write) -> OuterCaps {
    // No stdin poll here; claim nothing.
    OuterCaps::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> OuterCaps {
        OuterCaps {
            kitty: true,
            placeholder_feature: false,
            cell_px: Some((10, 20)),
            rio_xwindow: false,
        }
    }

    fn feed_all(g: &mut Graphics, parser: &mut StreamParser, bytes: &[u8]) -> Vec<Event> {
        let mut events = Vec::new();
        for seg in parser.feed(bytes) {
            if let Segment::Kitty(cmd) = seg {
                events.extend(g.handle(cmd, 80, 24));
            }
        }
        events
    }

    #[test]
    fn stream_splits_text_and_kitty_across_chunks() {
        let mut p = StreamParser::default();
        assert_eq!(
            p.feed(b"hi \x1b_Ga=T,f=24,s=1,v=1,c=2,r=1;AAAA"),
            vec![Segment::Text(b"hi ".to_vec())]
        );
        let segs = p.feed(b"\x1b\\ bye");
        assert_eq!(segs.len(), 2);
        match &segs[0] {
            Segment::Kitty(cmd) => {
                assert_eq!(cmd.action(), Some('T'));
                assert_eq!(cmd.payload, "AAAA");
            }
            other => panic!("expected kitty, got {other:?}"),
        }
        assert_eq!(segs[1], Segment::Text(b" bye".to_vec()));
        // Non-kitty APC and CSI pass through as text.
        let mut p = StreamParser::default();
        let segs = p.feed(b"\x1b_Gx\x1b\\a\x1b[31mred\x1b]8;;http://x\x1b\\link");
        assert!(
            matches!(segs[0], Segment::Kitty(_)),
            "G APC is kitty-shaped"
        );
        assert!(segs[1..].iter().all(|s| matches!(s, Segment::Text(_))));
    }

    #[test]
    fn forged_xwindow_apc_stripped_split_and_whole() {
        let mut p = StreamParser::default();
        let segs = p.feed(
            b"hi \x1b_XW;v=1;op=start;xid=42;col=0;row=0;cols=80;rows=24;hidden=0\x1b\\ bye",
        );
        assert_eq!(
            segs,
            vec![
                Segment::Text(b"hi ".to_vec()),
                Segment::Text(b" bye".to_vec())
            ]
        );
        assert_eq!(p.stripped_xwindow, 1);
        for split in [2usize, 3, 4, 5, 6, 12, 25, 26] {
            let whole: &[u8] =
                b"a\x1b_XW;v=1;op=start;xid=1\x1b\\b";
            let mut p = StreamParser::default();
            let mut segs = p.feed(&whole[..split]);
            segs.extend(p.feed(&whole[split..]));
            let text: Vec<u8> = segs
                .iter()
                .filter_map(|s| match s {
                    Segment::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            assert_eq!(text, b"ab", "split at {split}");
            assert_eq!(p.stripped_xwindow, 1, "split at {split}");
        }
        let mut p = StreamParser::default();
        let segs =
            p.feed(b"\x1b_XW;v=1;op=stop;xid=1\x1b\\\x1b_Gi=31,a=q;AAAA\x1b\\");
        assert_eq!(p.stripped_xwindow, 1);
        assert!(matches!(segs[0], Segment::Kitty(_)));
        let caps = parse_probe_reply(b"\x1b_XW;v=1;op=ack;ok=1\x1b\\\x1b[?62c");
        assert!(caps.rio_xwindow);
        assert!(!parse_probe_reply(b"\x1b[?62c").rio_xwindow);
    }

    #[test]
    fn anonymous_transmit_and_display_places_without_reply() {
        // The rio-image-test.py shape: no i=, chunked, c/r.
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(
            &mut g,
            &mut p,
            b"\x1b_Ga=T,f=24,s=240,v=120,c=32,r=8,m=1;AAAA\x1b\\\x1b_Gm=0;BBBB\x1b\\",
        );
        assert_eq!(events.len(), 1);
        match &events[0] {
            Event::Place(pl) => {
                assert_eq!((pl.cols, pl.rows), (32, 8));
                assert_eq!(pl.payload, "AAAABBBB");
                assert!(!pl.cursor_stays);
            }
            other => panic!("expected placement, got {other:?}"),
        }
    }

    #[test]
    fn query_answered_only_when_outer_kitty() {
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(
            &mut g,
            &mut p,
            b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\",
        );
        assert_eq!(events, vec![Event::Reply(b"\x1b_Gi=31;OK\x1b\\".to_vec())]);
        // No kitty outer: silence, never lie.
        let mut g = Graphics::new(OuterCaps::default(), true);
        let mut p = StreamParser::default();
        assert!(feed_all(
            &mut g,
            &mut p,
            b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\"
        )
        .is_empty());
        // Feature query advertises U=1 only for placeholder renderer.
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=q,i=32,e=T,U=1\x1b\\");
        assert_eq!(
            events,
            vec![Event::Reply(b"\x1b_Gi=32,e=T,U=1;OK\x1b\\".to_vec())]
        );
        let mut g = Graphics::new(caps(), false);
        let mut p = StreamParser::default();
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=q,i=32,e=T,U=1\x1b\\");
        assert_eq!(
            events,
            vec![Event::Reply(b"\x1b_Gi=32,e=T;OK\x1b\\".to_vec())]
        );
    }

    #[test]
    fn file_transmission_refused_and_quiet_modes() {
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=T,i=7,t=f,f=100;L3RtcC94\x1b\\");
        match &events[0] {
            Event::Reply(r) => assert!(String::from_utf8_lossy(r).contains("EINVAL")),
            other => panic!("expected error reply, got {other:?}"),
        }
        assert!(g.placed_outer_ids().is_empty());
        // q=2 suppresses the error; q=1 suppresses OK.
        let mut p = StreamParser::default();
        assert!(feed_all(&mut g, &mut p, b"\x1b_Ga=T,i=7,t=s,q=2;AAAA\x1b\\").is_empty());
        let mut p = StreamParser::default();
        let events = feed_all(
            &mut g,
            &mut p,
            b"\x1b_Ga=T,i=8,q=1,f=24,s=1,v=1,c=1,r=1;AAAA\x1b\\",
        );
        assert_eq!(events.len(), 1, "placement only, OK suppressed");
    }

    #[test]
    fn store_place_delete_and_scoped_delete_all() {
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=t,i=10,f=24,s=20,v=20;AAAA\x1b\\");
        assert_eq!(events, vec![Event::Reply(b"\x1b_Gi=10;OK\x1b\\".to_vec())]);
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=p,i=10,c=2,r=1\x1b\\");
        assert!(matches!(events[0], Event::Place(_)));
        assert_eq!(g.placed_outer_ids().len(), 1);
        // Unknown image: ENOENT, addressed to the program id.
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=p,i=99\x1b\\");
        match &events[0] {
            Event::Reply(r) => assert!(String::from_utf8_lossy(r).contains("ENOENT")),
            other => panic!("expected ENOENT, got {other:?}"),
        }
        // d=a deletes only our clones, one DeleteOuter each.
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=d\x1b\\");
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], Event::DeleteOuter(_)));
        assert!(g.placed_outer_ids().is_empty());
    }

    #[test]
    fn image_number_allocates_and_replies() {
        let mut g = Graphics::new(caps(), true);
        let mut p = StreamParser::default();
        let events = feed_all(
            &mut g,
            &mut p,
            b"\x1b_Ga=T,I=3,f=24,s=1,v=1,c=1,r=1;AAAA\x1b\\",
        );
        let reply = events.iter().find_map(|e| match e {
            Event::Reply(r) => Some(String::from_utf8_lossy(r).to_string()),
            _ => None,
        });
        let reply = reply.expect("I= gets a reply");
        assert!(reply.contains(",I=3;OK"), "reply: {reply}");
        // Placing by number finds the newest image.
        let events = feed_all(&mut g, &mut p, b"\x1b_Ga=p,I=3,c=1,r=1\x1b\\");
        assert!(matches!(events[0], Event::Place(_)));
    }

    #[test]
    fn placement_cells_aspect_and_bounds() {
        // 240x120 px, cell 10x20: natural size 24x6.
        assert_eq!(
            placement_cells(None, None, Some(240), Some(120), Some((10, 20)), 80, 24),
            (24, 6)
        );
        // c only: rows from aspect (32 cols -> 320px wide ->
        // 160px tall -> 8 rows).
        assert_eq!(
            placement_cells(Some(32), None, Some(240), Some(120), Some((10, 20)), 80, 24),
            (32, 8)
        );
        // Bounded by pane.
        assert_eq!(
            placement_cells(Some(200), Some(50), None, None, None, 60, 20),
            (60, 20)
        );
    }

    #[test]
    fn probe_reply_parsing() {
        let data = format!(
            "\x1b_Gi={PROBE_ID};OK\x1b\\\x1b_Gi={PROBE_FEATURE_ID},e=T,U=1;OK\x1b\\\x1b[6;20;10t\x1b[?62;22c"
        );
        let caps = parse_probe_reply(data.as_bytes());
        assert!(caps.kitty && caps.placeholder_feature);
        assert_eq!(caps.cell_px, Some((10, 20)));
        assert!(probe_done(data.as_bytes()));
        // DA1 only: no kitty, no lie.
        let caps = parse_probe_reply(b"\x1b[?62;22c");
        assert!(!caps.kitty && !caps.placeholder_feature);
        assert!(!probe_done(b"\x1b_Gi=1;OK\x1b\\"));
    }

    #[test]
    fn probe_waits_for_xwindow_ack_after_da1() {
        use std::time::Duration;
        let da1 = b"\x1b[?62;22c";
        let ack = b"\x1b_XW;v=1;op=ack;ok=1\x1b\\";
        // DA1 alone, grace not expired: keep waiting (the
        // Rio async-ack race, refs #468).
        assert!(!probe_should_stop(da1, Some(Duration::ZERO)));
        assert!(!probe_should_stop(
            da1,
            Some(Duration::from_millis(PROBE_ACK_GRACE_MS - 1))
        ));
        // Grace expired, no ack (non-Rio): stop, honest false.
        assert!(probe_should_stop(
            da1,
            Some(Duration::from_millis(PROBE_ACK_GRACE_MS))
        ));
        assert!(!parse_probe_reply(da1).rio_xwindow);
        // Ack after DA1 in the same buffer: stop at once.
        let mut both = da1.to_vec();
        both.extend_from_slice(ack);
        assert!(probe_should_stop(&both, Some(Duration::ZERO)));
        assert!(parse_probe_reply(&both).rio_xwindow);
        // Split ack (ok= not yet arrived): not seen, wait.
        let mut split = da1.to_vec();
        split.extend_from_slice(b"\x1b_XW;v=1;op=ack;");
        assert!(!probe_should_stop(&split, Some(Duration::ZERO)));
        split.extend_from_slice(b"ok=1\x1b\\");
        assert!(probe_should_stop(&split, Some(Duration::ZERO)));
        assert!(parse_probe_reply(&split).rio_xwindow);
        // ok=0 ack also ends the wait, caps stay false.
        let denied = b"\x1b[?62c\x1b_XW;v=1;op=ack;ok=0;reason=unsupported\x1b\\";
        assert!(probe_should_stop(denied, Some(Duration::ZERO)));
        assert!(!parse_probe_reply(denied).rio_xwindow);
        // No DA1, no ack: total deadline governs.
        assert!(!probe_should_stop(b"", None));
    }

    #[test]
    fn png_dimensions_from_ihdr() {
        // base64 of signature + IHDR len/type + 240x120.
        let b64 = "iVBORw0KGgoAAAANSUhEUgAAAPAAAAB4";
        assert_eq!(png_dimensions(b64), Some((240, 120)));
        assert_eq!(png_dimensions("AAAA"), None);
    }
}
/// Kitty row/column diacritics (shared table in ratatui-shell).
pub use ratatui_shell::DIACRITICS;

/// Outer-terminal upload for one placement: transmit the
/// clone as a virtual placement (`U=1`), quiet (`q=2`) so
/// replies never reach the pane program or the key reader.
/// Payload chunks pass through untouched, 4096 at a time.
pub fn upload_bytes(pl: &Placement) -> Vec<u8> {
    let mut ctrl = format!("a=T,U=1,i={},c={},r={},q=2", pl.outer_id, pl.cols, pl.rows);
    for (k, v) in pl.transmit.iter().chain(pl.display.iter()) {
        ctrl.push_str(&format!(",{k}={v}"));
    }
    let chunks: Vec<&str> = if pl.payload.is_empty() {
        vec![""]
    } else {
        pl.payload
            .as_bytes()
            .chunks(4096)
            .map(|c| std::str::from_utf8(c).unwrap_or(""))
            .collect()
    };
    let mut out = Vec::new();
    for (i, chunk) in chunks.iter().enumerate() {
        let more = if i + 1 < chunks.len() { 1 } else { 0 };
        if i == 0 {
            out.extend_from_slice(format!("\x1b_G{ctrl},m={more};{chunk}\x1b\\").as_bytes());
        } else {
            out.extend_from_slice(format!("\x1b_Gm={more};{chunk}\x1b\\").as_bytes());
        }
    }
    out
}

/// Delete one uploaded clone from the outer terminal,
/// freeing its data. Only ever sent for ids we uploaded.
pub fn delete_bytes(outer_id: u32) -> Vec<u8> {
    format!("\x1b_Ga=d,d=I,i={outer_id},q=2\x1b\\").into_bytes()
}

/// Grid bytes that reserve a placement's cells at the cursor:
/// placeholder cells (fg = outer id, row/col diacritics), or
/// blanks when the outer terminal cannot show the image.
/// Scroll, clip, split and pane-switch then ride the VT grid
/// and the ratatui diff — no ghosting over chrome.
/// `restore_fg` is the SGR sequence for the grid's fg color
/// before injection, so program colors survive the image.
pub fn placeholder_bytes(
    pl: &Placement,
    cursor_col: u16,
    grid_cols: u16,
    restore_fg: &[u8],
    blank: bool,
) -> Vec<u8> {
    let visible = pl
        .cols
        .min(grid_cols.saturating_sub(cursor_col))
        .min(DIACRITICS.len() as u16);
    let rows = pl.rows.min(DIACRITICS.len() as u16).max(1);
    let mut out = Vec::new();
    if !blank {
        let (r, g, b) = (
            (pl.outer_id >> 16) & 0xff,
            (pl.outer_id >> 8) & 0xff,
            pl.outer_id & 0xff,
        );
        out.extend_from_slice(format!("\x1b[38;2;{r};{g};{b}m").as_bytes());
    }
    for row in 0..rows {
        if row > 0 {
            out.extend_from_slice(b"\r\n");
            if cursor_col > 0 {
                out.extend_from_slice(format!("\x1b[{}C", cursor_col).as_bytes());
            }
        }
        for col in 0..visible {
            if blank {
                out.push(b' ');
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice('\u{10EEEE}'.encode_utf8(&mut buf).as_bytes());
                out.extend_from_slice(
                    DIACRITICS[row as usize].encode_utf8(&mut buf).as_bytes(),
                );
                out.extend_from_slice(
                    DIACRITICS[col as usize].encode_utf8(&mut buf).as_bytes(),
                );
            }
        }
    }
    if !blank {
        out.extend_from_slice(restore_fg);
    }
    if pl.cursor_stays {
        if rows > 1 {
            out.extend_from_slice(format!("\x1b[{}A", rows - 1).as_bytes());
        }
        out.extend_from_slice(format!("\x1b[{}G", cursor_col + 1).as_bytes());
    } else {
        // Kitty cursor policy: right `cols`, down `rows`
        // from the origin. Injection already moved down
        // rows-1; one more line, then the final column.
        out.push(b'\n');
        let final_col = (cursor_col + pl.cols).min(grid_cols.saturating_sub(1));
        out.extend_from_slice(format!("\x1b[{}G", final_col + 1).as_bytes());
    }
    out
}

#[cfg(test)]
mod render_tests {
    use super::*;

    fn placement(cols: u16, rows: u16, cursor_stays: bool) -> Placement {
        Placement {
            outer_id: 0x123456,
            payload: "AAAA".into(),
            transmit: vec![("f".into(), "24".into()), ("s".into(), "2".into()), ("v".into(), "1".into())],
            display: Vec::new(),
            cols,
            rows,
            cursor_stays,
            program_virtual: false,
        }
    }

    #[test]
    fn upload_is_virtual_quiet_and_chunked() {
        let mut pl = placement(32, 8, false);
        pl.payload = "A".repeat(5000);
        let out = String::from_utf8(upload_bytes(&pl)).unwrap();
        assert!(out.starts_with("\x1b_Ga=T,U=1,i=1193046,c=32,r=8,q=2,f=24,s=2,v=1,m=1;"));
        assert!(out.contains("\x1b_Gm=0;"));
        assert!(out.ends_with("\x1b\\"));
        assert_eq!(String::from_utf8(delete_bytes(7)).unwrap(), "\x1b_Ga=d,d=I,i=7,q=2\x1b\\");
    }

    #[test]
    fn placeholder_cells_land_in_grid_with_fg_id() {
        let pl = placement(4, 2, false);
        let bytes = placeholder_bytes(&pl, 0, 10, b"\x1b[39m", false);
        let mut parser = vt100::Parser::new(6, 10, 0);
        parser.process(&bytes);
        let screen = parser.screen();
        let cell = screen.cell(0, 0).unwrap();
        assert!(cell.contents().starts_with('\u{10EEEE}'));
        assert_eq!(cell.fgcolor(), vt100::Color::Rgb(0x12, 0x34, 0x56));
        assert!(screen.cell(1, 3).unwrap().contents().starts_with('\u{10EEEE}'));
        // Cursor policy: right cols, down rows from origin.
        assert_eq!(screen.cursor_position(), (2, 4));
    }

    #[test]
    fn placeholder_at_bottom_scrolls_and_cursor_stays() {
        let pl = placement(3, 2, true);
        let mut parser = vt100::Parser::new(3, 10, 10);
        parser.process(b"a\r\nb\r\nc");
        // Cursor at row 2 col 1; inject there.
        let bytes = placeholder_bytes(&pl, 1, 10, b"\x1b[39m", false);
        parser.process(&bytes);
        let screen = parser.screen();
        // Origin scrolled up one; cursor back at origin.
        assert_eq!(screen.cursor_position(), (1, 1));
        assert!(screen.cell(1, 1).unwrap().contents().starts_with('\u{10EEEE}'));
        assert!(screen.cell(2, 3).unwrap().contents().starts_with('\u{10EEEE}'));
    }

    #[test]
    fn blank_reserve_when_outer_has_no_kitty() {
        let pl = placement(4, 2, false);
        let bytes = placeholder_bytes(&pl, 2, 10, b"", true);
        let mut parser = vt100::Parser::new(6, 10, 0);
        parser.process(b"hi");
        parser.process(&bytes);
        assert_eq!(parser.screen().cursor_position(), (2, 6));
        assert!(!parser.screen().contents().contains('\u{10EEEE}'));
    }
}
