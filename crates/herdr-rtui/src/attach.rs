//! Raw terminal attach (#287): framed `terminal.attach` stream
//! from hc + a VT grid, so the selected live terminal renders
//! like a normal shell — real cursor, full-screen programs
//! (vim/less) at their own cursor, raw keys in real time.
//!
//! Wire format (verified against real hc 0.1.23, spike on
//! #287): plain-mode `hello {framed:true}` line first, then
//! `[channel u32 LE][kind u8][len u32 LE][payload]` frames.
//! Channel 0 carries JSON-RPC; `terminal.attach
//! {terminal, cols, rows}` replies `{channel, automatic_input}`
//! and that channel then carries raw terminal bytes both ways
//! (kind DATA), flow-controlled by CREDIT (payload: u32 LE
//! bytes consumed), RESIZE (payload: cols u16 LE, rows u16 LE)
//! and CLOSE (detach). Attaching claims the terminal grid at
//! cols x rows, so attach size must be the pane interior.
//!
//! Rendering is the `vt100` crate (MIT; 0.15 pinned, see
//! Cargo.toml for the unicode-width conflict): grid + cursor +
//! alt-screen + mouse/bracketed-paste/application-cursor state
//! + scrollback. Demo/no-hc and attach failure keep the
//! polling + draft-row fallback, labelled as such.
//!
//! Principle: Honesty (primary), Input (secondary).
//! Class: generic-adoptable.
//! Boundary: hc attach wire protocol and VT grid stop here; viewer renders the real terminal, never a reconstruction presented as real.
//! Stock upstream: degrades honestly — without attach, the polling read path is used and labelled by its limits.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::style::{Color, Modifier, Style};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

pub const KIND_DATA: u8 = 0;
pub const KIND_CREDIT: u8 = 1;
pub const KIND_CLOSE: u8 = 2;
pub const KIND_RESIZE: u8 = 3;
/// Refuse absurd frame payloads from an untrusted socket.
const MAX_FRAME_PAYLOAD: usize = 4 * 1024 * 1024;
/// Lines of scrollback kept in the VT grid.
pub const SCROLLBACK_LINES: usize = 1000;

pub fn encode_frame(channel: u32, kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + payload.len());
    out.extend_from_slice(&channel.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Incremental frame decoder: feed socket bytes, get whole
/// frames out. A partial header/payload stays buffered.
#[derive(Default)]
pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<(u32, u8, Vec<u8>)>, String> {
        self.buf.extend_from_slice(bytes);
        let mut frames = Vec::new();
        loop {
            if self.buf.len() < 9 {
                break;
            }
            let channel = u32::from_le_bytes(self.buf[0..4].try_into().unwrap());
            let kind = self.buf[4];
            let len = u32::from_le_bytes(self.buf[5..9].try_into().unwrap()) as usize;
            if len > MAX_FRAME_PAYLOAD {
                return Err(format!("attach frame too large ({len} bytes)"));
            }
            if self.buf.len() < 9 + len {
                break;
            }
            let payload = self.buf[9..9 + len].to_vec();
            self.buf.drain(..9 + len);
            frames.push((channel, kind, payload));
        }
        Ok(frames)
    }
}

enum Cmd {
    Data(Vec<u8>),
    Resize(u16, u16),
    Close,
}

/// Events from the attach thread to the TUI loop, tagged with
/// the terminal address so a stale attach (selection moved on)
/// can be dropped instead of painting the wrong pane.
pub enum AttachEvent {
    Data(String, Vec<u8>),
    Closed(String, String),
}

/// Handle to one attached terminal. Dropping it (or `close`)
/// detaches: the thread sends CLOSE and exits. The terminal
/// itself keeps running in hc.
pub struct AttachHandle {
    pub address: String,
    /// hc socket this attach is bound to; a socket change
    /// makes the handle stale even for the same address
    /// (refs #464).
    pub socket: PathBuf,
    pub cols: u16,
    pub rows: u16,
    tx: Sender<Cmd>,
}

impl AttachHandle {
    pub fn send(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.tx.send(Cmd::Data(bytes));
        }
    }
    pub fn resize(&mut self, cols: u16, rows: u16) {
        if (cols, rows) != (self.cols, self.rows) && cols > 0 && rows > 0 {
            self.cols = cols;
            self.rows = rows;
            let _ = self.tx.send(Cmd::Resize(cols, rows));
        }
    }
    pub fn close(&self) {
        let _ = self.tx.send(Cmd::Close);
    }
}

impl Drop for AttachHandle {
    fn drop(&mut self) {
        self.close();
    }
}

/// Spawn the attach thread for `address` at pane size
/// cols x rows. Failure is reported as `AttachEvent::Closed`
/// with the reason; the caller falls back to polling + draft.
#[cfg(any(unix, windows))]
pub fn spawn(
    socket: PathBuf,
    address: String,
    cols: u16,
    rows: u16,
    events: Sender<AttachEvent>,
) -> AttachHandle {
    let (tx, rx) = std::sync::mpsc::channel::<Cmd>();
    let handle = AttachHandle {
        address: address.clone(),
        socket: socket.clone(),
        cols,
        rows,
        tx,
    };
    std::thread::spawn(move || {
        let reason = run_attach(&socket, &address, cols, rows, rx, &events);
        let _ = events.send(AttachEvent::Closed(address, reason));
    });
    handle
}

#[cfg(not(any(unix, windows)))]
pub fn spawn(
    socket: PathBuf,
    address: String,
    cols: u16,
    rows: u16,
    events: Sender<AttachEvent>,
) -> AttachHandle {
    let (tx, _rx) = std::sync::mpsc::channel::<Cmd>();
    let _ = events.send(AttachEvent::Closed(
        address.clone(),
        "attach: no hc transport on this platform".into(),
    ));
    AttachHandle {
        address,
        socket,
        cols,
        rows,
        tx,
    }
}

#[cfg(any(unix, windows))]
fn send_resize(
    stream: &mut crate::hc::HcStream,
    channel: u32,
    cols: u16,
    rows: u16,
) -> std::io::Result<()> {
    use std::io::Write;
    let mut payload = Vec::with_capacity(4);
    payload.extend_from_slice(&cols.to_le_bytes());
    payload.extend_from_slice(&rows.to_le_bytes());
    stream.write_all(&encode_frame(channel, KIND_RESIZE, &payload))
}

#[cfg(any(unix, windows))]
fn run_attach(
    socket: &PathBuf,
    address: &str,
    cols: u16,
    rows: u16,
    rx: Receiver<Cmd>,
    events: &Sender<AttachEvent>,
) -> String {
    use std::io::{Read, Write};

    let mut stream = match crate::hc::connect_hc(socket, std::time::Duration::from_millis(50)) {
        Ok(s) => s,
        Err(e) => return format!("attach connect failed: {e}"),
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(50)));
    // Plain-mode hello, one JSON line, then framed mode.
    let hello = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"hello\",\"params\":{\"framed\":true}}\n";
    if let Err(e) = stream.write_all(hello.as_bytes()) {
        return format!("attach hello failed: {e}");
    }
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 16384];
    // Read the hello reply line; bytes after the newline are
    // already framed and must not be dropped.
    let hello_reply = loop {
        if let Some(pos) = pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = pending.drain(..=pos).collect();
            break line;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return "attach closed during hello".into(),
            Ok(n) => pending.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock
                || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if pending.len() > 65536 {
                    return "attach hello reply too large".into();
                }
            }
            Err(e) => return format!("attach hello read failed: {e}"),
        }
    };
    let hello_json: serde_json::Value =
        match serde_json::from_slice(&hello_reply) {
            Ok(v) => v,
            Err(e) => return format!("attach hello reply not JSON: {e}"),
        };
    if let Some(err) = hello_json.get("error") {
        return format!("attach hello refused: {err}");
    }
    let features = hello_json
        .get("result")
        .and_then(|r| r.get("features"))
        .and_then(|f| f.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if !features.iter().any(|f| f == "attach") {
        return "hc does not offer terminal.attach".into();
    }
    // terminal.attach on channel 0.
    let attach_req = serde_json::json!({
        "jsonrpc": "2.0", "id": 2, "method": "terminal.attach",
        "params": {"terminal": address, "cols": cols, "rows": rows, "caller": "client:herdr-rtui"},
    })
    .to_string();
    if let Err(e) = stream.write_all(&encode_frame(0, KIND_DATA, attach_req.as_bytes())) {
        return format!("attach request failed: {e}");
    }
    let mut decoder = FrameDecoder::default();
    let mut channel: Option<u32> = None;
    let mut early_data: Vec<Vec<u8>> = Vec::new();
    // Attach size authority: commands that arrive before the
    // attach reply assigns a channel are queued, never
    // dropped. Dropping a Resize here left hc's viewer size
    // stale (the handle had already recorded the new size, so
    // the main loop never resent it) and every later keystroke
    // re-applied the stale size in hc — a pane terminal wider
    // than the pane interior, clipping redraw/prompt TUIs.
    // `latest` tracks the newest requested pane interior size
    // so the reply handler can resend it as the authority.
    let mut queued: Vec<Cmd> = Vec::new();
    let mut latest = (cols, rows);
    // Main loop: socket frames -> events (with CREDIT back),
    // commands -> DATA/RESIZE/CLOSE frames.
    loop {
        // Drain commands first so keystrokes are not delayed
        // behind a busy output stream.
        loop {
            match rx.try_recv() {
                Ok(Cmd::Data(bytes)) => match channel {
                    Some(ch) => {
                        if stream
                            .write_all(&encode_frame(ch, KIND_DATA, &bytes))
                            .is_err()
                        {
                            return "attach write failed".into();
                        }
                    }
                    None => queued.push(Cmd::Data(bytes)),
                },
                Ok(Cmd::Resize(c, r)) => {
                    latest = (c, r);
                    match channel {
                        Some(ch) => {
                            if send_resize(&mut stream, ch, c, r).is_err() {
                                return "attach write failed".into();
                            }
                        }
                        None => queued.push(Cmd::Resize(c, r)),
                    }
                }
                Ok(Cmd::Close) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if let Some(ch) = channel {
                        let _ = stream.write_all(&encode_frame(ch, KIND_CLOSE, &[]));
                    }
                    return "detached".into();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
            }
        }
        let read_result = if pending.is_empty() {
            stream.read(&mut chunk).map(|n| chunk[..n].to_vec())
        } else {
            Ok(std::mem::take(&mut pending))
        };
        match read_result {
            Ok(bytes) if bytes.is_empty() => return "attach stream closed by hc".into(),
            Ok(bytes) => {
                let frames = match decoder.feed(&bytes) {
                    Ok(f) => f,
                    Err(e) => return e,
                };
                for (ch, kind, payload) in frames {
                    if ch == 0 && kind == KIND_DATA {
                        // RPC reply (attach result or an error).
                        let reply: serde_json::Value =
                            serde_json::from_slice(&payload).unwrap_or_default();
                        if let Some(err) = reply.get("error") {
                            return format!("terminal.attach refused: {err}");
                        }
                        if let Some(c) = reply
                            .get("result")
                            .and_then(|r| r.get("channel"))
                            .and_then(|c| c.as_u64())
                        {
                            let ch = c as u32;
                            channel = Some(ch);
                            // Flush queued commands in order,
                            // then resend the current pane
                            // interior size as the authority:
                            // the attach cols may have lost to
                            // a default/other viewer, and a
                            // queued Resize must end as hc's
                            // viewer size, not just pass by.
                            // Reattach / pane switch back spawns
                            // a fresh attach, so this also
                            // re-claims the size then.
                            for cmd in queued.drain(..) {
                                let sent = match cmd {
                                    Cmd::Data(bytes) => {
                                        stream.write_all(&encode_frame(ch, KIND_DATA, &bytes))
                                    }
                                    Cmd::Resize(c, r) => send_resize(&mut stream, ch, c, r),
                                    Cmd::Close => Ok(()),
                                };
                                if sent.is_err() {
                                    return "attach write failed".into();
                                }
                            }
                            if send_resize(&mut stream, ch, latest.0, latest.1).is_err() {
                                return "attach write failed".into();
                            }
                            for data in early_data.drain(..) {
                                let _ = events
                                    .send(AttachEvent::Data(address.to_string(), data));
                            }
                        }
                    } else if Some(ch) == channel && kind == KIND_DATA {
                        let credit = (payload.len() as u32).to_le_bytes();
                        let _ = stream.write_all(&encode_frame(ch, KIND_CREDIT, &credit));
                        if events
                            .send(AttachEvent::Data(address.to_string(), payload))
                            .is_err()
                        {
                            return "detached".into();
                        }
                    } else if kind == KIND_DATA && channel.is_none() {
                        // Paint can race ahead of the reply on
                        // some cores; keep it, deliver in order.
                        early_data.push(payload);
                    } else if Some(ch) == channel && kind == KIND_CLOSE {
                        return "terminal closed the attach".into();
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                // Idle tick: loop back to commands. If the
                // handle is gone, try_recv above returns
                // Disconnected and we detach.
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => return format!("attach read failed: {e}"),
        }
    }
}

/// Translate CSI E (CNL) to CSI B + CR and CSI F (CPL) to
/// CSI A + CR, and strip ESC k <title> ST/BEL (screen/tmux
/// window title): vt100 prints its payload as text, which
/// garbles prompts that emit it (Cloud Shell under tmux,
/// refs #729). Defense for an unfixed/stock hc; non-selected
/// panes render via terminal.read and need the hc fix.
/// Returns translated bytes plus any partial escape
/// sequence at the end, held for the next chunk. Other
/// string sequences (OSC/DCS/APC) pass through untouched.
fn translate_cnl_cpl(input: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] != 0x1b {
            out.push(input[i]);
            i += 1;
            continue;
        }
        if i + 1 >= input.len() {
            return (out, input[i..].to_vec());
        }
        match input[i + 1] {
            b'[' => {
                // CSI: params 0x30-0x3f, intermediates
                // 0x20-0x2f, final 0x40-0x7e.
                let mut j = i + 2;
                while j < input.len() && (0x30..=0x3f).contains(&input[j]) {
                    j += 1;
                }
                let params_end = j;
                while j < input.len() && (0x20..=0x2f).contains(&input[j]) {
                    j += 1;
                }
                if j >= input.len() {
                    return (out, input[i..].to_vec());
                }
                let fin = input[j];
                if !(0x40..=0x7e).contains(&fin) {
                    // Malformed; pass ESC through, rescan.
                    out.push(input[i]);
                    i += 1;
                    continue;
                }
                let params = &input[i + 2..params_end];
                let plain = params.iter().all(|b| b.is_ascii_digit() || *b == b';')
                    && params_end == j;
                if plain && (fin == b'E' || fin == b'F') {
                    out.extend_from_slice(b"\x1b[");
                    out.extend_from_slice(params);
                    out.push(if fin == b'E' { b'B' } else { b'A' });
                    out.push(b'\r');
                } else {
                    out.extend_from_slice(&input[i..=j]);
                }
                i = j + 1;
            }
            b'k' => {
                // Title string: drop until BEL or ST. Partial
                // holds for the next chunk; over the cap the
                // held bytes collapse to the opener (plus a
                // trailing ESC, so a split ST still ends it)
                // and dropping continues next chunk.
                const MAX_TITLE: usize = 512;
                let mut j = i + 2;
                let mut end = None;
                while j < input.len() {
                    if input[j] == 0x07 {
                        end = Some(j + 1);
                        break;
                    }
                    if input[j] == 0x1b {
                        if j + 1 >= input.len() {
                            break;
                        }
                        if input[j + 1] == b'\\' {
                            end = Some(j + 2);
                            break;
                        }
                    }
                    j += 1;
                }
                match end {
                    Some(e) => i = e,
                    None if input.len() - i > MAX_TITLE => {
                        let mut rest = b"\x1bk".to_vec();
                        if input.last() == Some(&0x1b) {
                            rest.push(0x1b);
                        }
                        return (out, rest);
                    }
                    None => return (out, input[i..].to_vec()),
                }
            }
            b']' | b'P' | b'_' | b'X' | b'^' => {
                // String sequence: copy until BEL or ST.
                let mut j = i + 2;
                let mut end = None;
                while j < input.len() {
                    if input[j] == 0x07 {
                        end = Some(j + 1);
                        break;
                    }
                    if input[j] == 0x1b {
                        if j + 1 >= input.len() {
                            return (out, input[i..].to_vec());
                        }
                        if input[j + 1] == b'\\' {
                            end = Some(j + 2);
                            break;
                        }
                    }
                    j += 1;
                }
                match end {
                    Some(e) => {
                        out.extend_from_slice(&input[i..e]);
                        i = e;
                    }
                    None => return (out, input[i..].to_vec()),
                }
            }
            _ => {
                out.extend_from_slice(&input[i..i + 2]);
                i += 2;
            }
        }
    }
    (out, Vec::new())
}

/// VT grid for one attached terminal: feed raw bytes, render
/// cells into the pane interior, report the real cursor.
pub struct VtGrid {
    parser: vt100::Parser,
    pub cols: u16,
    pub rows: u16,
    /// Partial escape sequence held across feed chunks so
    /// CSI E/F translation stays correct when a sequence
    /// splits between attach reads (refs #464).
    pending: Vec<u8>,
}

impl VtGrid {
    pub fn new(cols: u16, rows: u16) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        VtGrid {
            parser: vt100::Parser::new(rows, cols, SCROLLBACK_LINES),
            cols,
            rows,
            pending: Vec::new(),
        }
    }
    pub fn process(&mut self, bytes: &[u8]) {
        // vt100 has no CNL/CPL (CSI E/F) handler, so inline
        // redraw programs that move with ESC[E stack frames
        // in the grid (refs #464). Translate E -> B + CR and
        // F -> A + CR before feeding the parser.
        let mut buf = std::mem::take(&mut self.pending);
        buf.extend_from_slice(bytes);
        let (out, rest) = translate_cnl_cpl(&buf);
        self.pending = rest;
        self.parser.process(&out);
    }
    /// Raw cursor (row, col) in grid cells, for pane
    /// graphics placement (refs #456).
    pub fn cursor_pos(&self) -> (u16, u16) {
        self.parser.screen().cursor_position()
    }
    /// SGR sequence restoring the program's current fg
    /// color after placeholder injection (refs #456).
    /// Attributes (bold etc.) are untouched by injection.
    pub fn fg_restore_sgr(&self) -> Vec<u8> {
        match self.parser.screen().fgcolor() {
            vt100::Color::Default => b"\x1b[39m".to_vec(),
            vt100::Color::Idx(i) => format!("\x1b[38;5;{i}m").into_bytes(),
            vt100::Color::Rgb(r, g, b) => {
                format!("\x1b[38;2;{r};{g};{b}m").into_bytes()
            }
        }
    }
    pub fn set_size(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if (cols, rows) != (self.cols, self.rows) {
            if cols < self.cols {
                self.erase_stranded_wide(cols);
            }
            self.cols = cols;
            self.rows = rows;
            self.parser.set_size(rows, cols);
        }
    }
    /// vt100 0.15 resize truncates rows without clearing a
    /// wide char that lands in the new last column; the
    /// next erase/delete/overwrite then indexes past the
    /// row and panics the whole TUI (refs #727, split on
    /// Windows). Before shrinking, erase any wide char at
    /// the new edge in both the normal and alternate
    /// grids (the hidden one strands too). VPA/CHA move
    /// absolutely regardless of origin mode/scroll region;
    /// ECH clears the pair while its continuation still
    /// exists. Cursor and scrollback offset are restored;
    /// DECSET 47 toggles grids without clearing either.
    fn erase_stranded_wide(&mut self, new_cols: u16) {
        for _ in 0..2 {
            let saved_scroll = self.parser.screen().scrollback();
            self.parser.set_scrollback(0);
            let stranded: Vec<u16> = (0..self.rows)
                .filter(|&row| {
                    self.parser
                        .screen()
                        .cell(row, new_cols - 1)
                        .is_some_and(|cell| cell.is_wide())
                })
                .collect();
            if !stranded.is_empty() {
                let (cursor_row, cursor_col) =
                    self.parser.screen().cursor_position();
                let mut seq = Vec::new();
                for row in stranded {
                    seq.extend_from_slice(
                        format!("\x1b[{}d\x1b[{}G\x1b[X", row + 1, new_cols)
                            .as_bytes(),
                    );
                }
                seq.extend_from_slice(
                    format!(
                        "\x1b[{}d\x1b[{}G",
                        cursor_row + 1,
                        cursor_col + 1
                    )
                    .as_bytes(),
                );
                self.parser.process(&seq);
            }
            self.parser.set_scrollback(saved_scroll);
            let toggle: &[u8] = if self.parser.screen().alternate_screen() {
                b"\x1b[?47l"
            } else {
                b"\x1b[?47h"
            };
            self.parser.process(toggle);
        }
    }
    pub fn alternate_screen(&self) -> bool {
        self.parser.screen().alternate_screen()
    }
    pub fn application_cursor(&self) -> bool {
        self.parser.screen().application_cursor()
    }
    pub fn bracketed_paste(&self) -> bool {
        self.parser.screen().bracketed_paste()
    }
    pub fn mouse_mode(&self) -> vt100::MouseProtocolMode {
        self.parser.screen().mouse_protocol_mode()
    }
    pub fn mouse_encoding(&self) -> vt100::MouseProtocolEncoding {
        self.parser.screen().mouse_protocol_encoding()
    }
    /// Scroll the view into scrollback (positive = older).
    /// New output snaps back to the live bottom in `process`
    /// callers via `reset_scroll` on key input.
    pub fn scroll(&mut self, delta: i32) {
        let cur = self.parser.screen().scrollback() as i32;
        // set_scrollback clamps to the actual history length.
        self.parser.set_scrollback((cur + delta).max(0) as usize);
    }
    pub fn reset_scroll(&mut self) {
        self.parser.set_scrollback(0);
    }
    pub fn scrolled(&self) -> usize {
        self.parser.screen().scrollback()
    }
    /// True when visible row `row` soft-wraps onto the next
    /// row (no hard line break between them). Mouse-selection
    /// copy uses this so a wrapped logical line copies as the
    /// original single line, not with inserted newlines.
    pub fn row_wrapped(&self, row: u16) -> bool {
        self.parser.screen().row_wrapped(row)
    }
    /// Cursor cell inside `area`, or None when the program
    /// hid it / the view is scrolled into history.
    pub fn cursor(&self, area: ratatui::layout::Rect) -> Option<(u16, u16)> {
        let screen = self.parser.screen();
        if screen.hide_cursor() || screen.scrollback() > 0 {
            return None;
        }
        let (row, col) = screen.cursor_position();
        if col >= area.width || row >= area.height {
            return None;
        }
        Some((area.x + col, area.y + row))
    }
    /// Paint the grid into `area`. Default colors resolve to
    /// the theme fg/bg so the pane matches the chrome; cells
    /// with explicit colors keep them (vim/less/agent TUIs).
    pub fn render(
        &self,
        buffer: &mut ratatui::buffer::Buffer,
        area: ratatui::layout::Rect,
        fg: Color,
        bg: Color,
    ) {
        let screen = self.parser.screen();
        for row in 0..area.height.min(self.rows) {
            for col in 0..area.width.min(self.cols) {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let mut style = Style::default()
                    .fg(map_color(cell.fgcolor(), fg))
                    .bg(map_color(cell.bgcolor(), bg));
                if cell.bold() {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.italic() {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline() {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                if cell.inverse() {
                    style = style.add_modifier(Modifier::REVERSED);
                }
                let contents = cell.contents();
                let symbol = if contents.is_empty() { " " } else { &contents };
                let target = &mut buffer[(area.x + col, area.y + row)];
                target.set_symbol(symbol);
                target.set_style(style);
                if cell.is_wide() && col + 1 < area.width {
                    // Ratatui skips the continuation cell when
                    // the wide glyph is set via set_stringn;
                    // direct cell writes must mark it so the
                    // diff does not paint over the glyph tail.
                    buffer[(area.x + col + 1, area.y + row)].set_skip(true);
                }
            }
        }
    }
}

fn map_color(color: vt100::Color, default: Color) -> Color {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => Color::Indexed(i),
        vt100::Color::Rgb(r, g, b) => Color::Rgb(r, g, b),
    }
}

fn modifier_param(mods: KeyModifiers) -> u8 {
    let mut m = 1u8;
    if mods.contains(KeyModifiers::SHIFT) {
        m += 1;
    }
    if mods.contains(KeyModifiers::ALT) {
        m += 2;
    }
    if mods.contains(KeyModifiers::CONTROL) {
        m += 4;
    }
    m
}

/// Encode a key event as the bytes a real terminal would send
/// the program. `application_cursor` (DECCKM, set by vim/less)
/// switches arrows/Home/End to SS3 form. None = not a key the
/// program can receive (e.g. bare modifier, media keys).
pub fn key_to_bytes(key: &KeyEvent, application_cursor: bool) -> Option<Vec<u8>> {
    let mods = key.modifiers;
    let alt = mods.contains(KeyModifiers::ALT);
    let ctrl = mods.contains(KeyModifiers::CONTROL);
    let mut out: Vec<u8> = Vec::new();
    let csi = |final_byte: u8, out: &mut Vec<u8>| {
        out.extend_from_slice(b"\x1b[");
        let m = modifier_param(mods);
        if m > 1 {
            out.extend_from_slice(format!("1;{m}").as_bytes());
        }
        out.push(final_byte);
    };
    let tilde = |code: u8, out: &mut Vec<u8>| {
        out.extend_from_slice(b"\x1b[");
        out.extend_from_slice(code.to_string().as_bytes());
        let m = modifier_param(mods);
        if m > 1 {
            out.extend_from_slice(format!(";{m}").as_bytes());
        }
        out.push(b'~');
    };
    match key.code {
        KeyCode::Char(c) => {
            if alt {
                out.push(0x1b);
            }
            if ctrl {
                let b = match c.to_ascii_lowercase() {
                    ' ' => 0,
                    '?' => 0x7f,
                    ch @ 'a'..='z' => ch as u8 - b'a' + 1,
                    '[' => 0x1b,
                    '\\' => 0x1c,
                    ']' => 0x1d,
                    '^' => 0x1e,
                    '_' => 0x1f,
                    _ => return None,
                };
                out.push(b);
            } else {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
        KeyCode::Enter => {
            if alt {
                out.push(0x1b);
            }
            out.push(b'\r');
        }
        KeyCode::Backspace => {
            if alt {
                out.push(0x1b);
            }
            out.push(0x7f);
        }
        KeyCode::Tab => out.push(b'\t'),
        KeyCode::BackTab => out.extend_from_slice(b"\x1b[Z"),
        KeyCode::Esc => out.push(0x1b),
        KeyCode::Up => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOA");
            } else {
                csi(b'A', &mut out);
            }
        }
        KeyCode::Down => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOB");
            } else {
                csi(b'B', &mut out);
            }
        }
        KeyCode::Right => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOC");
            } else {
                csi(b'C', &mut out);
            }
        }
        KeyCode::Left => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOD");
            } else {
                csi(b'D', &mut out);
            }
        }
        KeyCode::Home => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOH");
            } else {
                csi(b'H', &mut out);
            }
        }
        KeyCode::End => {
            if application_cursor && modifier_param(mods) == 1 {
                out.extend_from_slice(b"\x1bOF");
            } else {
                csi(b'F', &mut out);
            }
        }
        KeyCode::PageUp => tilde(5, &mut out),
        KeyCode::PageDown => tilde(6, &mut out),
        KeyCode::Delete => tilde(3, &mut out),
        KeyCode::Insert => tilde(2, &mut out),
        KeyCode::F(n) => match n {
            1 => out.extend_from_slice(b"\x1bOP"),
            2 => out.extend_from_slice(b"\x1bOQ"),
            3 => out.extend_from_slice(b"\x1bOR"),
            4 => out.extend_from_slice(b"\x1bOS"),
            5 => tilde(15, &mut out),
            6 => tilde(17, &mut out),
            7 => tilde(18, &mut out),
            8 => tilde(19, &mut out),
            9 => tilde(20, &mut out),
            10 => tilde(21, &mut out),
            11 => tilde(23, &mut out),
            12 => tilde(24, &mut out),
            _ => return None,
        },
        _ => return None,
    }
    Some(out)
}

/// Encode a mouse event inside the attached pane (1-based
/// col/row within the pane interior) in the program's
/// requested mode/encoding. None when the program did not ask
/// for this event class — the caller keeps local selection.
pub fn mouse_to_bytes(
    kind: MouseEventKind,
    mods: KeyModifiers,
    col: u16,
    row: u16,
    mode: vt100::MouseProtocolMode,
    encoding: vt100::MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    use vt100::MouseProtocolMode as M;
    if mode == M::None {
        return None;
    }
    let (mut button, release) = match kind {
        MouseEventKind::Down(MouseButton::Left) => (0, false),
        MouseEventKind::Down(MouseButton::Middle) => (1, false),
        MouseEventKind::Down(MouseButton::Right) => (2, false),
        MouseEventKind::Up(MouseButton::Left) => (0, true),
        MouseEventKind::Up(MouseButton::Middle) => (1, true),
        MouseEventKind::Up(MouseButton::Right) => (2, true),
        MouseEventKind::Drag(MouseButton::Left) => (32, false),
        MouseEventKind::Drag(MouseButton::Middle) => (33, false),
        MouseEventKind::Drag(MouseButton::Right) => (34, false),
        MouseEventKind::Moved => (35, false),
        MouseEventKind::ScrollUp => (64, false),
        MouseEventKind::ScrollDown => (65, false),
        MouseEventKind::ScrollLeft => (66, false),
        MouseEventKind::ScrollRight => (67, false),
    };
    match mode {
        M::Press if release || button >= 32 => return None,
        M::PressRelease if (32..64).contains(&button) => return None,
        M::ButtonMotion if button == 35 => return None,
        _ => {}
    }
    if mods.contains(KeyModifiers::SHIFT) {
        button += 4;
    }
    if mods.contains(KeyModifiers::ALT) {
        button += 8;
    }
    if mods.contains(KeyModifiers::CONTROL) {
        button += 16;
    }
    match encoding {
        vt100::MouseProtocolEncoding::Sgr => Some(
            format!(
                "\x1b[<{};{};{}{}",
                button,
                col,
                row,
                if release { 'm' } else { 'M' }
            )
            .into_bytes(),
        ),
        _ => {
            // Default/UTF-8 single-byte form: values offset by
            // 32, coordinates clamp to the printable range.
            let b = if release { 3 } else { button };
            let clamp = |v: u16| (v.min(223) as u8).saturating_add(32);
            Some(vec![0x1b, b'[', b'M', clamp(b), clamp(col), clamp(row)])
        }
    }
}

/// Bracketed paste wrapper when the program asked for it;
/// plain bytes otherwise. Control bytes other than tab/newline
/// are stripped so a paste cannot smuggle escape sequences.
pub fn paste_to_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    let cleaned: String = text
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect();
    if bracketed {
        format!("\x1b[200~{cleaned}\x1b[201~").into_bytes()
    } else {
        cleaned.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn frame_codec_roundtrip_and_split() {
        let wire = [
            encode_frame(0, KIND_DATA, b"{}"),
            encode_frame(7, KIND_RESIZE, &[80, 0, 24, 0]),
        ]
        .concat();
        let mut dec = FrameDecoder::default();
        // Feed one byte at a time: partial frames stay buffered.
        let mut frames = Vec::new();
        for b in &wire {
            frames.extend(dec.feed(&[*b]).unwrap());
        }
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0], (0, KIND_DATA, b"{}".to_vec()));
        assert_eq!(frames[1].0, 7);
        // Oversized payload is refused, not allocated.
        let mut dec = FrameDecoder::default();
        let mut evil = encode_frame(1, KIND_DATA, b"");
        evil[5..9].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dec.feed(&evil).is_err());
    }

    #[test]
    fn key_encoding_vim_essentials() {
        let none = KeyModifiers::NONE;
        assert_eq!(key_to_bytes(&key(KeyCode::Char('q'), none), false), Some(b"q".to_vec()));
        assert_eq!(key_to_bytes(&key(KeyCode::Char(':'), none), false), Some(b":".to_vec()));
        assert_eq!(key_to_bytes(&key(KeyCode::Char('!'), none), false), Some(b"!".to_vec()));
        assert_eq!(key_to_bytes(&key(KeyCode::Esc, none), false), Some(vec![0x1b]));
        assert_eq!(key_to_bytes(&key(KeyCode::Enter, none), false), Some(b"\r".to_vec()));
        assert_eq!(key_to_bytes(&key(KeyCode::Backspace, none), false), Some(vec![0x7f]));
        assert_eq!(key_to_bytes(&key(KeyCode::Tab, none), false), Some(b"\t".to_vec()));
        assert_eq!(
            key_to_bytes(&key(KeyCode::Char('c'), KeyModifiers::CONTROL), false),
            Some(vec![3]),
            "Ctrl+C is ETX, not a letter"
        );
        assert_eq!(
            key_to_bytes(&key(KeyCode::Char('b'), KeyModifiers::ALT), false),
            Some(vec![0x1b, b'b'])
        );
        // Arrows: CSI normally, SS3 under application cursor (vim).
        assert_eq!(key_to_bytes(&key(KeyCode::Up, none), false), Some(b"\x1b[A".to_vec()));
        assert_eq!(key_to_bytes(&key(KeyCode::Up, none), true), Some(b"\x1bOA".to_vec()));
        assert_eq!(
            key_to_bytes(&key(KeyCode::Right, KeyModifiers::CONTROL), true),
            Some(b"\x1b[1;5C".to_vec())
        );
        assert_eq!(key_to_bytes(&key(KeyCode::PageDown, none), false), Some(b"\x1b[6~".to_vec()));
        // Alt direction pass-through (refs #452): exact
        // modified bytes, never the plain key.
        assert_eq!(
            key_to_bytes(&key(KeyCode::Up, KeyModifiers::ALT), false),
            Some(b"\x1b[1;3A".to_vec())
        );
        assert_eq!(
            key_to_bytes(&key(KeyCode::Left, KeyModifiers::ALT), false),
            Some(b"\x1b[1;3D".to_vec())
        );
        assert_eq!(
            key_to_bytes(&key(KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SHIFT), false),
            Some(b"\x1b[1;4B".to_vec())
        );
        assert_eq!(
            key_to_bytes(&key(KeyCode::PageUp, KeyModifiers::ALT), false),
            Some(b"\x1b[5;3~".to_vec())
        );
        assert_eq!(
            key_to_bytes(&key(KeyCode::PageDown, KeyModifiers::ALT), false),
            Some(b"\x1b[6;3~".to_vec())
        );
        assert_eq!(key_to_bytes(&key(KeyCode::Delete, none), false), Some(b"\x1b[3~".to_vec()));
    }

    #[test]
    fn vt_grid_translates_cnl_cpl() {
        // Inline redraw pattern (refs #464): up, then
        // ESC[E per line. Without translation the grid
        // overwrites the header and stacks search rows.
        let mut grid = VtGrid::new(20, 8);
        grid.process(b"header\r\nitem0\r\nsearch: \x1b[2A\x1b[1Gheader q=a\x1b[K\x1b[E\x1b[1Gitem0\x1b[K\x1b[E\x1b[1Gsearch: a\x1b[K");
        let area = ratatui::layout::Rect::new(0, 0, 20, 8);
        let mut buf = ratatui::buffer::Buffer::empty(area);
        grid.render(&mut buf, area, Color::White, Color::Black);
        let row = |buf: &ratatui::buffer::Buffer, y: u16| (0..20).map(|x| buf[(x, y)].symbol()).collect::<String>();
        assert!(row(&buf, 0).starts_with("header q=a"), "row0: {}", row(&buf, 0));
        assert!(row(&buf, 1).starts_with("item0"), "row1: {}", row(&buf, 1));
        assert!(row(&buf, 2).starts_with("search: a"), "row2: {}", row(&buf, 2));
        // CPL moves up to column 1; split chunks hold state.
        grid.process(b"\x1b[");
        grid.process(b"2Ftop");
        grid.render(&mut buf, area, Color::White, Color::Black);
        assert!(row(&buf, 0).starts_with("top"), "row0: {}", row(&buf, 0));
        // OSC payload untouched.
        let (out, rest) = translate_cnl_cpl(b"\x1b]8;;http://x\x1b\\a\x1b]8;;\x1b\\\x1b[Eb");
        assert!(rest.is_empty());
        assert!(out.windows(3).any(|w| w == b"\x1b[B"));
    }

    #[test]
    fn vt_grid_strips_screen_title_sequence() {
        // Cloud Shell PS1 under tmux (refs #729): ESC k title
        // ST after `$ ` printed as text in the pane.
        let row_of = |grid: &VtGrid| {
            let area = ratatui::layout::Rect::new(0, 0, 40, 4);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            grid.render(&mut buf, area, Color::White, Color::Black);
            (0..40).map(|x| buf[(x, 0)].symbol()).collect::<String>()
        };
        for chunks in [
            vec![&b"user@cloudshell:~$ \x1bkcloudshell\x1b\\pwd"[..]],
            // Split inside the opener, payload, and ST.
            vec![&b"user@cloudshell:~$ \x1b"[..], b"kcloud", b"shell\x1b", b"\\pwd"],
            // BEL-terminated, project-shaped payload.
            vec![&b"user@cloudshell:~$ \x1bk(project-example-0000000000)\x07pwd"[..]],
        ] {
            let mut grid = VtGrid::new(40, 4);
            for chunk in chunks {
                grid.process(chunk);
            }
            let row = row_of(&grid);
            assert!(row.starts_with("user@cloudshell:~$ pwd"), "row: {row:?}");
        }
        // Over-cap unterminated title: payload never prints,
        // text after the eventual ST does.
        let mut grid = VtGrid::new(40, 4);
        grid.process(b"$ \x1bk");
        grid.process(&[b'A'; 600]);
        grid.process(b"tail\x1b");
        grid.process(b"\\pwd");
        let row = row_of(&grid);
        assert!(row.starts_with("$ pwd"), "row: {row:?}");
    }

    #[test]
    fn vt_grid_cursor_alt_screen_and_colors() {
        let mut grid = VtGrid::new(20, 5);
        grid.process(b"hello\r\n$ ");
        let area = ratatui::layout::Rect::new(2, 3, 20, 5);
        assert_eq!(grid.cursor(area), Some((4, 4)), "cursor after prompt");
        assert!(!grid.alternate_screen());
        // vim-like: alt screen, cursor top-left, ~ lines.
        grid.process(b"\x1b[?1049h\x1b[Hline one\r\n~\r\n~\x1b[1;1H");
        assert!(grid.alternate_screen());
        assert_eq!(grid.cursor(area), Some((2, 3)), "vim buffer cursor");
        let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 30, 10));
        grid.render(&mut buf, area, Color::White, Color::Black);
        assert_eq!(buf[(2, 3)].symbol(), "l");
        assert_eq!(buf[(2, 4)].symbol(), "~");
        // Explicit color survives; default resolves to theme.
        grid.process(b"\x1b[31mR\x1b[0m");
        grid.render(&mut buf, area, Color::White, Color::Black);
        assert_eq!(buf[(2, 3)].fg, Color::Indexed(1));
        // Exit alt screen returns to the shell grid.
        grid.process(b"\x1b[?1049l");
        assert!(!grid.alternate_screen());
    }


    #[test]
    fn vt_grid_shrink_stranding_wide_char_never_panics() {
        // refs #727: 46 cols, 44 narrow + one wide char in
        // cols 45-46; split/resize shrink to 45 stranded the
        // wide char in the last column and the next erase /
        // delete / overwrite panicked inside vt100
        // (row.rs clear_wide, screen.rs overwrite).
        for tail in [&b"\x1b[2K"[..], b"\x1b[P", b"\x1b[X", b"\x1b[45GX"] {
            let mut grid = VtGrid::new(46, 4);
            let mut line = "a".repeat(44);
            line.push('\u{754c}');
            grid.process(line.as_bytes());
            grid.process(b"\x1b[2;3H");
            grid.set_size(45, 4);
            // Cursor survives the sanitize; wide glyph at
            // the new edge is cleared, not stranded.
            assert_eq!(grid.cursor_pos(), (1, 2));
            let area = ratatui::layout::Rect::new(0, 0, 45, 4);
            let mut buf = ratatui::buffer::Buffer::empty(area);
            grid.render(&mut buf, area, Color::White, Color::Black);
            let row0: String = (0..45).map(|x| buf[(x, 0)].symbol()).collect();
            assert_eq!(row0, format!("{} ", "a".repeat(44)), "tail {tail:?}");
            grid.process(b"\x1b[1;45H");
            grid.process(tail);
        }
        // Hidden grid too: strand in the normal grid while
        // the alternate grid is showing, shrink, come back.
        let mut grid = VtGrid::new(46, 4);
        let mut line = "a".repeat(44);
        line.push('\u{754c}');
        grid.process(line.as_bytes());
        grid.process(b"\x1b[?1049h\x1b[Halt");
        grid.set_size(45, 4);
        grid.process(b"\x1b[?1049l\x1b[1;45H\x1b[2K");
        // And the reverse: stranded in alt, shrink from
        // normal, re-enter alt and erase.
        let mut grid = VtGrid::new(46, 4);
        grid.process(b"\x1b[?1049h");
        grid.process(line.as_bytes());
        grid.process(b"\x1b[?1049l");
        grid.set_size(45, 4);
        grid.process(b"\x1b[?1049h\x1b[1;45H\x1b[2K");
    }

    #[test]
    fn mouse_and_paste_encoding() {
        use vt100::{MouseProtocolEncoding as E, MouseProtocolMode as M};
        assert_eq!(
            mouse_to_bytes(MouseEventKind::Down(MouseButton::Left), KeyModifiers::NONE, 5, 3, M::PressRelease, E::Sgr),
            Some(b"\x1b[<0;5;3M".to_vec())
        );
        assert_eq!(
            mouse_to_bytes(MouseEventKind::Up(MouseButton::Left), KeyModifiers::NONE, 5, 3, M::PressRelease, E::Sgr),
            Some(b"\x1b[<0;5;3m".to_vec())
        );
        // No mouse mode = local selection keeps the event.
        assert_eq!(
            mouse_to_bytes(MouseEventKind::Down(MouseButton::Left), KeyModifiers::NONE, 5, 3, M::None, E::Sgr),
            None
        );
        assert_eq!(paste_to_bytes("a\x1b[31mb", true), b"\x1b[200~a[31mb\x1b[201~".to_vec());
        assert_eq!(paste_to_bytes("hi\n", false), b"hi\n".to_vec());
    }

    #[cfg(unix)]
    #[test]
    fn attach_thread_against_mock_hc() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("hr-attach-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("hc.sock");
        let _ = std::fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            // hello line
            let mut buf = Vec::new();
            let mut byte = [0u8; 1];
            while !buf.ends_with(b"\n") {
                s.read_exact(&mut byte).unwrap();
                buf.push(byte[0]);
            }
            assert!(String::from_utf8_lossy(&buf).contains("\"framed\":true"));
            s.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"features\":[\"framed\",\"attach\"]}}\n").unwrap();
            // framed attach request
            let mut dec = FrameDecoder::default();
            let mut frames = Vec::new();
            let mut chunk = [0u8; 4096];
            while frames.is_empty() {
                let n = s.read(&mut chunk).unwrap();
                frames = dec.feed(&chunk[..n]).unwrap();
            }
            let (ch, kind, payload) = &frames[0];
            assert_eq!((*ch, *kind), (0, KIND_DATA));
            let req: serde_json::Value = serde_json::from_slice(payload).unwrap();
            assert_eq!(req["method"], "terminal.attach");
            assert_eq!(req["params"]["cols"], 80);
            // reply + first paint on channel 3
            let reply = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"channel\":3,\"automatic_input\":true}}";
            s.write_all(&encode_frame(0, KIND_DATA, reply.as_bytes())).unwrap();
            s.write_all(&encode_frame(3, KIND_DATA, b"$ ")).unwrap();
            // expect the authority RESIZE resend after the
            // reply, CREDIT for the paint, then DATA keys,
            // RESIZE, CLOSE
            let mut seen = Vec::new();
            while seen.len() < 5 {
                let n = s.read(&mut chunk).unwrap();
                if n == 0 { break; }
                seen.extend(dec.feed(&chunk[..n]).unwrap());
            }
            seen
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let mut handle = spawn(sock.clone(), "t1".into(), 80, 24, tx);
        match rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap() {
            AttachEvent::Data(addr, data) => {
                assert_eq!(addr, "t1");
                assert_eq!(data, b"$ ".to_vec());
            }
            AttachEvent::Closed(_, why) => panic!("attach closed early: {why}"),
        }
        handle.send(b"vim\r".to_vec());
        handle.resize(60, 20);
        handle.close();
        let seen = server.join().unwrap();
        let kinds: Vec<u8> = seen.iter().map(|f| f.1).collect();
        assert!(kinds.contains(&KIND_CREDIT), "credit sent: {kinds:?}");
        assert!(seen.iter().any(|f| f.1 == KIND_DATA && f.2 == b"vim\r".to_vec()), "raw keys sent");
        // Authority resend: the spawn size is resent right
        // after the attach reply, before any later resize.
        let resizes: Vec<&Vec<u8>> = seen
            .iter()
            .filter(|f| f.1 == KIND_RESIZE)
            .map(|f| &f.2)
            .collect();
        assert_eq!(
            resizes,
            vec![&vec![80, 0, 24, 0], &vec![60, 0, 20, 0]],
            "authority resend then resize: {seen:?}"
        );
        assert!(kinds.contains(&KIND_CLOSE), "close sent: {kinds:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn attach_queues_commands_until_channel_and_resends_latest_size() {
        use std::io::{Read, Write};
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("hr-attach-queue-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let sock = dir.join("hc.sock");
        let _ = std::fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut buf = Vec::new();
            let mut byte = [0u8; 1];
            while !buf.ends_with(b"\n") {
                s.read_exact(&mut byte).unwrap();
                buf.push(byte[0]);
            }
            s.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"features\":[\"framed\",\"attach\"]}}\n").unwrap();
            // Read the attach request, then hold the reply so
            // the client's Data/Resize arrive pre-channel.
            let mut dec = FrameDecoder::default();
            let mut frames = Vec::new();
            let mut chunk = [0u8; 4096];
            while frames.is_empty() {
                let n = s.read(&mut chunk).unwrap();
                frames = dec.feed(&chunk[..n]).unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(400));
            let reply = "{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"channel\":3,\"automatic_input\":true}}";
            s.write_all(&encode_frame(0, KIND_DATA, reply.as_bytes())).unwrap();
            // Queued DATA, queued RESIZE, authority RESIZE,
            // then CLOSE.
            let mut seen = Vec::new();
            while seen.len() < 4 {
                let n = s.read(&mut chunk).unwrap();
                if n == 0 { break; }
                seen.extend(dec.feed(&chunk[..n]).unwrap());
            }
            seen
        });
        let (tx, _rx) = std::sync::mpsc::channel();
        // Spawn at a wide size, then immediately shrink and
        // type before the reply: nothing may be dropped, and
        // the final size hc sees must be the shrunk one.
        let mut handle = spawn(sock.clone(), "t1".into(), 101, 17, tx);
        handle.resize(70, 16);
        handle.send(b"stty size\r".to_vec());
        std::thread::sleep(std::time::Duration::from_millis(600));
        handle.close();
        let seen = server.join().unwrap();
        let summary: Vec<(u8, Vec<u8>)> =
            seen.iter().map(|f| (f.1, f.2.clone())).collect();
        assert_eq!(
            summary,
            vec![
                (KIND_RESIZE, vec![70, 0, 16, 0]),
                (KIND_DATA, b"stty size\r".to_vec()),
                (KIND_RESIZE, vec![70, 0, 16, 0]),
                (KIND_CLOSE, Vec::new()),
            ],
            "queued in order, authority resend last"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
