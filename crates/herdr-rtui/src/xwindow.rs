//! X window in a pane (refs #468): rtui is the sole emitter
//! of the private Rio capture protocol. A gesture-bound mod
//! call (or the `--x-window` CLI trigger) asks rtui to show
//! one X11 window over the selected pane interior; Rio does
//! the capture and drawing. Pane programs can never emit
//! this sequence: the graphics stream parser strips it from
//! the attach stream (see `graphics::StreamParser`).
//!
//! Wire format (APC, rect in terminal cells, 0-based):
//! `ESC _ XW;v=1;op=query|start|rect|stop;xid=N;col=N;row=N;cols=N;rows=N;hidden=0|1 ESC \`
//! Rio answers a query with `ESC _ XW;v=1;op=ack;ok=1 ESC \`.
//!
//! Principle: Mods fit the layout (primary), Honesty (secondary).
//! Class: just-us.
//! Boundary: gesture-bound sole emitter of the private capture protocol spelling; pane programs can never emit it.
//! Stock upstream: unavailable honestly without the Rio fork capture support.

/// Cell rectangle handed to Rio.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellRect {
    pub col: u16,
    pub row: u16,
    pub cols: u16,
    pub rows: u16,
}

impl From<ratatui::layout::Rect> for CellRect {
    fn from(r: ratatui::layout::Rect) -> Self {
        CellRect {
            col: r.x,
            row: r.y,
            cols: r.width,
            rows: r.height,
        }
    }
}

/// Parse an X window id: decimal or `0x` hex, nonzero,
/// fits the 32-bit XID space.
pub fn parse_xid(text: &str) -> Option<u32> {
    let text = text.trim();
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        text.parse::<u32>().ok()?
    };
    (value != 0).then_some(value)
}

pub fn query_bytes() -> Vec<u8> {
    b"\x1b_XW;v=1;op=query\x1b\\".to_vec()
}

/// True when probe reply bytes carry any Rio capture ack
/// (ok=1 or ok=0). A split ack whose ok= field has not
/// arrived yet does not count, so the probe keeps waiting.
pub fn ack_seen(data: &[u8]) -> bool {
    let text = String::from_utf8_lossy(data);
    text.split("\x1b\\")
        .any(|seg| seg.contains("XW;v=1;op=ack") && seg.contains("ok="))
}

/// True when probe reply bytes carry Rio's capture ack.
pub fn ack_ok(data: &[u8]) -> bool {
    let text = String::from_utf8_lossy(data);
    text.split("\x1b\\")
        .any(|seg| seg.contains("XW;v=1;op=ack") && seg.contains("ok=1"))
}

fn frame(op: &str, xid: u32, rect: CellRect, hidden: bool) -> Vec<u8> {
    format!(
        "\x1b_XW;v=1;op={op};xid={xid};col={};row={};cols={};rows={};hidden={}\x1b\\",
        rect.col,
        rect.row,
        rect.cols,
        rect.rows,
        u8::from(hidden)
    )
    .into_bytes()
}

/// Capture state for one pane address. Pure decision logic:
/// the loop feeds it the current selection/rect/modal state
/// each frame and writes whatever bytes it returns, after
/// the frame is drawn.
#[derive(Default)]
pub struct Capture {
    /// Window being shown, once started.
    xid: Option<u32>,
    /// Pane address the capture is bound to; a selection
    /// change away from it stops the capture.
    address: Option<String>,
    /// Last rect/hidden pair sent to Rio.
    sent: Option<(CellRect, bool)>,
    /// Start requested but no frame rect known yet (the
    /// effect arrived between draws).
    pending_start: bool,
}

impl Capture {
    pub fn active(&self) -> bool {
        self.xid.is_some()
    }

    /// Request capture of `xid` over `address`. Returns a
    /// status message; bytes go out on the next frame sync
    /// (rect is only known at draw time).
    pub fn start(&mut self, xid: u32, address: String) -> String {
        self.xid = Some(xid);
        self.address = Some(address);
        self.sent = None;
        self.pending_start = true;
        format!("x-window {xid}: capture requested (Rio confirms first)")
    }

    /// Stop now; returns stop bytes when a capture was live.
    pub fn stop(&mut self) -> Option<Vec<u8>> {
        let xid = self.xid.take()?;
        self.address = None;
        self.sent = None;
        self.pending_start = false;
        Some(frame("stop", xid, CellRect::default(), true))
    }

    /// Per-frame sync. `selected` is the current pane
    /// address, `rect` its interior (None = no pane shown),
    /// `modal` = a modal surface covers the pane. Returns
    /// bytes to write after draw (start / rect / stop), or
    /// None when Rio already has the right state.
    pub fn sync(
        &mut self,
        selected: Option<&str>,
        rect: Option<CellRect>,
        modal: bool,
    ) -> Option<Vec<u8>> {
        let xid = self.xid?;
        if selected != self.address.as_deref() {
            // Pane/tab/space/machine switch: stop, never
            // follow the selection to another pane.
            return self.stop();
        }
        let (rect, hidden) = match rect {
            Some(r) if r.cols > 0 && r.rows > 0 => (r, modal),
            _ => (CellRect::default(), true),
        };
        if self.pending_start {
            self.pending_start = false;
            self.sent = Some((rect, hidden));
            return Some(frame("start", xid, rect, hidden));
        }
        if self.sent == Some((rect, hidden)) {
            return None;
        }
        self.sent = Some((rect, hidden));
        Some(frame("rect", xid, rect, hidden))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> CellRect {
        CellRect {
            col: 10,
            row: 2,
            cols: 80,
            rows: 24,
        }
    }

    #[test]
    fn xid_parse_decimal_hex_and_rejects() {
        assert_eq!(parse_xid("12345"), Some(12345));
        assert_eq!(parse_xid("0x1a2b"), Some(0x1a2b));
        assert_eq!(parse_xid(" 0X10 "), Some(16));
        assert_eq!(parse_xid("0"), None);
        assert_eq!(parse_xid("0x0"), None);
        assert_eq!(parse_xid(""), None);
        assert_eq!(parse_xid("-1"), None);
        assert_eq!(parse_xid("4294967296"), None);
        assert_eq!(parse_xid("12;op=stop"), None);
    }

    #[test]
    fn ack_parse() {
        assert!(ack_ok(b"\x1b_XW;v=1;op=ack;ok=1\x1b\\"));
        assert!(ack_ok(b"\x1b[?62c\x1b_XW;v=1;op=ack;ok=1\x1b\\"));
        assert!(!ack_ok(b"\x1b_XW;v=1;op=ack;ok=0\x1b\\"));
        assert!(!ack_ok(b""));
        assert!(!ack_ok(b"ok=1"));
    }

    #[test]
    fn sync_start_rect_hide_stop_lifecycle() {
        let mut c = Capture::default();
        assert!(!c.active());
        assert_eq!(c.sync(Some("t1"), Some(rect()), false), None);
        c.start(42, "t1".into());
        let bytes = c.sync(Some("t1"), Some(rect()), false).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "\x1b_XW;v=1;op=start;xid=42;col=10;row=2;cols=80;rows=24;hidden=0\x1b\\"
        );
        // Same state: silence.
        assert_eq!(c.sync(Some("t1"), Some(rect()), false), None);
        // Modal covers: hide, same rect.
        let bytes = c.sync(Some("t1"), Some(rect()), true).unwrap();
        assert!(String::from_utf8(bytes).unwrap().contains("op=rect"));
        assert!(
            String::from_utf8(c.sync(Some("t1"), Some(rect()), false).unwrap())
                .unwrap()
                .contains("hidden=0")
        );
        // Resize: rect update.
        let bigger = CellRect {
            cols: 100,
            ..rect()
        };
        assert!(
            String::from_utf8(c.sync(Some("t1"), Some(bigger), false).unwrap())
                .unwrap()
                .contains("cols=100")
        );
        // Selection switch stops and deactivates.
        let bytes = c.sync(Some("t2"), Some(bigger), false).unwrap();
        assert!(String::from_utf8(bytes).unwrap().contains("op=stop"));
        assert!(!c.active());
        assert_eq!(c.stop(), None);
    }

    #[test]
    fn sync_no_rect_hides_and_stop_bytes() {
        let mut c = Capture::default();
        c.start(7, "t1".into());
        let bytes = c.sync(Some("t1"), None, false).unwrap();
        assert!(String::from_utf8(bytes)
            .unwrap()
            .contains("op=start;xid=7;col=0;row=0;cols=0;rows=0;hidden=1"));
        let bytes = c.stop().unwrap();
        assert!(String::from_utf8(bytes).unwrap().contains("op=stop;xid=7"));
    }
}
