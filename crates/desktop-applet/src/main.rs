//! Standalone Iced shell for the desktop applet (refs #809).
//!
//! Principle: Honesty. Class: just-us. Boundary: this shell
//! only paints the core view model and execs helper ops
//! argv-only; the helper owns the session and the gate, and
//! the applet never talks MCP to DeskDive directly. Stock
//! upstream: no equivalent in in-repo upstream docs (GUI
//! UNVERIFIED).
//!
//! Separate standard graphics binary, dynamic glibc, tiny-skia
//! only (no wgpu). It is not built into the musl rtui binary.

use desktop_applet_core::{
    update as core_update, view as core_view, Button, Effect, Event, HelperOp, HelperState,
    Phase, PlanRef, State as CoreState,
};
use iced::keyboard::{key, Event as KeyEvent, Key};
use iced::widget::{button, column, row, text};
use iced::{window, Color, Element, Subscription, Task, Theme};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn stamp() -> String {
    match option_env!("DESKTOP_APPLET_STAMP") {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("{VERSION}-pr0"),
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn rtui_home() -> PathBuf {
    home().join(".config/herdr-rtui")
}

fn config_path() -> PathBuf {
    rtui_home().join("desktop-applet.json")
}

fn default_state_path() -> PathBuf {
    rtui_home().join("mods/deskdive/state.json")
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

#[derive(Debug, Clone, Default)]
struct Config {
    helper: Option<String>,
    state: Option<String>,
    deskdive: Option<String>,
    always_on_top: bool,
    x: Option<f32>,
    y: Option<f32>,
}

fn load_config() -> Config {
    let Ok(raw) = std::fs::read_to_string(config_path()) else {
        return Config::default();
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Config::default();
    };
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
    Config {
        helper: s("helper"),
        state: s("state"),
        deskdive: s("deskdive"),
        always_on_top: v
            .get("always_on_top")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        x: v.get("x").and_then(|x| x.as_f64()).map(|x| x as f32),
        y: v.get("y").and_then(|x| x.as_f64()).map(|x| x as f32),
    }
}

fn save_position(x: f32, y: f32) {
    // Merge into the existing config; never clobber keys the
    // user set (helper/state/deskdive/always_on_top).
    let mut v = std::fs::read_to_string(config_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    v["x"] = serde_json::json!(x);
    v["y"] = serde_json::json!(y);
    if let Some(dir) = config_path().parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(config_path(), serde_json::to_string_pretty(&v).unwrap_or_default());
}

/// Helper discovery: config -> beside applet -> rtui home.
/// The existing helper is mods/deskdive/helper.py (refs #796);
/// ops that helper does not have yet are named unavailable,
/// never faked.
fn helper_candidates(cfg: &Config) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(h) = &cfg.helper {
        out.push(PathBuf::from(h));
    }
    if let Some(dir) = exe_dir() {
        out.push(dir.join("mods/deskdive/helper.py"));
        out.push(dir.join("helper.py"));
    }
    out.push(rtui_home().join("mods/deskdive/helper.py"));
    out
}

fn find_helper(cfg: &Config) -> Option<PathBuf> {
    helper_candidates(cfg).into_iter().find(|p| p.is_file())
}

fn state_path(cfg: &Config, override_path: &Option<PathBuf>) -> PathBuf {
    if let Some(p) = override_path {
        return p.clone();
    }
    cfg.state
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(default_state_path)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Parse helper state.json. Legacy state (refs #796) has no
/// schema field and is read as schema 1; an unknown major is
/// refused by the core with a named upgrade action.
fn parse_helper_state(raw: &str) -> Result<HelperState, String> {
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("helper state is not valid JSON: {e}"))?;
    let s = |k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string())
    };
    let phase_name = s("state").or_else(|| s("phase")).unwrap_or_else(|| "idle".into());
    let phase = Phase::from_label(&phase_name)
        .ok_or_else(|| format!("helper state has unknown phase {phase_name:?}"))?;
    let plan = v.get("plan").and_then(|p| {
        Some(PlanRef {
            id: p.get("id")?.as_str()?.to_string(),
            hash: p.get("hash")?.as_str()?.to_string(),
            expires_at: p.get("expires_at").and_then(|x| x.as_i64()),
        })
    });
    Ok(HelperState {
        schema: v.get("schema").and_then(|x| x.as_u64()).unwrap_or(1) as u32,
        phase,
        workspace: s("workspace"),
        target: s("target"),
        detail: s("label").filter(|l| l != phase.label()),
        plan,
        error: s("error"),
        next: s("next"),
        updated_at: v.get("updated_at").and_then(|x| x.as_i64()),
    })
}

fn fixture_state(phase: Phase) -> HelperState {
    HelperState {
        schema: 1,
        phase,
        workspace: Some("ws4".into()),
        target: Some("waveform · 你好桌面".into()),
        detail: Some("fixture (labelled) — not live".into()),
        plan: if phase == Phase::Blocked {
            Some(PlanRef {
                id: "fixture-plan".into(),
                hash: "fixture-hash".into(),
                expires_at: None,
            })
        } else {
            None
        },
        error: if phase == Phase::Error {
            Some("fixture error: helper unreachable".into())
        } else if phase == Phase::Unavailable {
            Some("fixture unavailable: deskdive binary not found".into())
        } else {
            None
        },
        next: if matches!(phase, Phase::Error | Phase::Unavailable) {
            Some("run Doctor".into())
        } else {
            None
        },
        updated_at: Some(now_secs()),
    }
}

fn run_helper(cfg: &Config, state_file: &Path, args: &[&str]) -> Result<serde_json::Value, String> {
    let helper = find_helper(cfg).ok_or_else(|| {
        format!(
            "helper unavailable (tried {}): install the deskdive mod folder or set \"helper\" in {}",
            helper_candidates(cfg)
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", "),
            config_path().display()
        )
    })?;
    // argv-only, no shell, no token in argv.
    let out = Command::new("python3")
        .arg(&helper)
        .args(args)
        .output()
        .map_err(|e| format!("helper unavailable: cannot run python3 {}: {e}", helper.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.trim().lines().last().unwrap_or("{}");
    let value: serde_json::Value = serde_json::from_str(line)
        .map_err(|_| format!("helper replied non-JSON: {}", line.chars().take(120).collect::<String>()))?;
    if let Some(err) = value.get("error").and_then(|x| x.as_str()) {
        return Err(err.to_string());
    }
    let _ = state_file;
    Ok(value)
}

fn discover_bin(cfg: &Config) -> Result<String, String> {
    if let Some(d) = &cfg.deskdive {
        return Ok(d.clone());
    }
    // State file may already name the binary the helper found.
    let sp = state_path(cfg, &None);
    if let Ok(raw) = std::fs::read_to_string(&sp) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(bin) = v.get("bin").and_then(|x| x.as_str()).filter(|x| !x.is_empty()) {
                return Ok(bin.to_string());
            }
        }
    }
    let exe = exe_dir().map(|d| d.display().to_string()).unwrap_or_default();
    let cfg_file = rtui_home().join("mods/deskdive/config.json");
    let d = run_helper(
        cfg,
        &sp,
        &[
            "discover",
            "--config",
            &cfg_file.display().to_string(),
            "--exe-dir",
            &exe,
        ],
    )?;
    if d.get("found").and_then(|x| x.as_bool()) == Some(true) {
        if let Some(path) = d.get("path").and_then(|x| x.as_str()) {
            return Ok(path.to_string());
        }
    }
    Err(d
        .get("error")
        .and_then(|x| x.as_str())
        .unwrap_or("deskdive binary not found")
        .to_string())
}

/// Execute one helper op. Observe/Stop/Doctor map onto ops
/// the existing helper has; Point/Resume/Approve/Decline are
/// named unavailable until the helper grows them — the
/// applet never actuates on its own and never talks MCP.
fn exec_op(cfg: Config, state_file: PathBuf, fixture: bool, op: HelperOp) -> Result<String, String> {
    if fixture {
        return Err(format!(
            "fixture mode (labelled): {} not sent to any helper",
            op.name()
        ));
    }
    let sp = state_file.display().to_string();
    match op {
        HelperOp::Observe => {
            let bin = discover_bin(&cfg)?;
            let r = run_helper(&cfg, &state_file, &["observe", "--bin", &bin, "--state", &sp])?;
            Ok(format!(
                "observed: {}",
                r.get("summary").and_then(|x| x.as_str()).unwrap_or("done")
            ))
        }
        HelperOp::Stop => {
            run_helper(&cfg, &state_file, &["stop", "--state", &sp])?;
            Ok("stopped".into())
        }
        HelperOp::Doctor => {
            let checks = doctor_checks(&cfg, &state_file);
            let worst = checks.iter().map(|c| c.level).max().unwrap_or(0);
            let summary = checks
                .iter()
                .map(|c| format!("{}: {}", c.name, c.detail))
                .collect::<Vec<_>>()
                .join(" · ");
            if worst >= 2 {
                Err(format!("doctor: {summary}"))
            } else {
                Ok(format!("doctor: {summary}"))
            }
        }
        HelperOp::Approve { plan } => Err(format!(
            "helper op unavailable: approve (plan {} …) — helper has no approve op yet; nothing was approved",
            &plan.id.chars().take(12).collect::<String>()
        )),
        other => Err(format!(
            "helper op unavailable: {} — helper has no {} op yet; observe-only slice",
            other.name(),
            other.name()
        )),
    }
}

#[derive(Debug, Clone)]
struct Check {
    name: &'static str,
    /// 0 ok, 1 warn, 2 fail
    level: u8,
    detail: String,
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Runtime dlopen needs measured by the RHEL 8 spike
/// (refs #807): these never appear in DT_NEEDED/ldd, so
/// doctor names each missing one instead of the window
/// failing unnamed. README runtime list must match.
const RUNTIME_LIBS: &[&str] = &[
    "libX11.so.6",
    "libX11-xcb.so.1",
    "libxcb.so.1",
    "libXcursor.so.1",
    "libXi.so.6",
    "libxkbcommon.so.0",
    "libxkbcommon-x11.so.0",
];

fn lib_present(name: &str, ldconfig: &str) -> bool {
    ldconfig.contains(name)
        || [
            "/usr/lib64",
            "/usr/lib",
            "/usr/lib/x86_64-linux-gnu",
            "/lib64",
            "/lib",
        ]
        .iter()
        .any(|d| Path::new(d).join(name).exists())
}

fn doctor_checks(cfg: &Config, state_file: &Path) -> Vec<Check> {
    let mut checks = Vec::new();
    match find_helper(cfg) {
        Some(h) => checks.push(Check {
            name: "helper",
            level: 0,
            detail: format!("found {}", h.display()),
        }),
        None => checks.push(Check {
            name: "helper",
            level: 2,
            detail: format!(
                "not found (tried {}); install the deskdive mod folder or set \"helper\" in {}",
                helper_candidates(cfg)
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                config_path().display()
            ),
        }),
    }
    let deskdive = cfg
        .deskdive
        .as_ref()
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| which("deskdive"))
        .or_else(|| exe_dir().map(|d| d.join("deskdive")).filter(|p| p.is_file()));
    match deskdive {
        Some(d) => checks.push(Check {
            name: "deskdive",
            level: 0,
            detail: format!("found {}", d.display()),
        }),
        None => checks.push(Check {
            name: "deskdive",
            level: 1,
            detail: "not found (config -> PATH -> beside applet); observe unavailable until installed".into(),
        }),
    }
    let xkb = [
        "/usr/lib64/libxkbcommon.so.0",
        "/usr/lib/libxkbcommon.so.0",
        "/usr/lib/x86_64-linux-gnu/libxkbcommon.so.0",
    ]
    .iter()
    .any(|p| Path::new(p).exists())
        || Command::new("ldconfig")
            .arg("-p")
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains("libxkbcommon.so.0"))
            .unwrap_or(false);
    checks.push(Check {
        name: "libxkbcommon",
        level: if xkb { 0 } else { 2 },
        detail: if xkb {
            "present (dlopened by winit at runtime)".into()
        } else {
            "missing: libxkbcommon.so.0 not found; window cannot open — bundle it beside the binary or install it".into()
        },
    });
    let ldconfig = Command::new("ldconfig")
        .arg("-p")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let missing: Vec<&str> = RUNTIME_LIBS
        .iter()
        .copied()
        .filter(|lib| !lib_present(lib, &ldconfig))
        .collect();
    checks.push(Check {
        name: "x11-libs",
        level: if missing.is_empty() { 0 } else { 2 },
        detail: if missing.is_empty() {
            format!("all present ({})", RUNTIME_LIBS.join(", "))
        } else {
            format!(
                "missing {} — window cannot open; install the X11/xkbcommon runtime libs or bundle them beside the binary",
                missing.join(", ")
            )
        },
    });
    let cjk = Command::new("fc-list")
        .args([":lang=zh", "family"])
        .output()
        .map(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty())
        .unwrap_or(false);
    checks.push(Check {
        name: "fonts-cjk",
        level: if cjk { 0 } else { 1 },
        detail: if cjk {
            "CJK font found via fc-list".into()
        } else {
            "no CJK font found via fc-list; CJK labels may render as tofu".into()
        },
    });
    let display = std::env::var("DISPLAY").ok().filter(|s| !s.is_empty());
    let wayland = std::env::var("WAYLAND_DISPLAY").ok().filter(|s| !s.is_empty());
    checks.push(Check {
        name: "display",
        level: if display.is_some() || wayland.is_some() { 0 } else { 2 },
        detail: match (display, wayland) {
            (Some(d), _) => format!("DISPLAY={d}"),
            (None, Some(w)) => format!("WAYLAND_DISPLAY={w} (Wayland UNVERIFIED)"),
            (None, None) => "no DISPLAY or WAYLAND_DISPLAY; window cannot open".into(),
        },
    });
    checks.push(Check {
        name: "config",
        level: 0,
        detail: format!(
            "{} ({})",
            config_path().display(),
            if config_path().is_file() { "present" } else { "absent, defaults used" }
        ),
    });
    checks.push(Check {
        name: "state",
        level: if state_file.is_file() { 0 } else { 1 },
        detail: format!(
            "{} ({})",
            state_file.display(),
            if state_file.is_file() {
                "present"
            } else {
                "absent; helper has not run yet"
            }
        ),
    });
    checks
}

fn print_doctor(cfg: &Config, state_file: &Path) -> i32 {
    let checks = doctor_checks(cfg, state_file);
    let mut worst = 0u8;
    for c in &checks {
        worst = worst.max(c.level);
        let tag = match c.level {
            0 => "ok  ",
            1 => "warn",
            _ => "FAIL",
        };
        println!("[{tag}] {}: {}", c.name, c.detail);
    }
    // Exit reflects the worst check: 0 ok, 1 warn, 2 fail.
    worst as i32
}

// Single-instance reopen: first run writes a pid file; a
// second run asks it to show itself (show-request file the
// poll tick watches) and exits. Close button hides, the
// process keeps running.
fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| rtui_home())
}

fn pid_path() -> PathBuf {
    runtime_dir().join("desktop-applet.pid")
}

fn show_path() -> PathBuf {
    runtime_dir().join("desktop-applet.show")
}

fn claim_or_reopen() -> bool {
    // Returns true if this process should run the window.
    if let Ok(raw) = std::fs::read_to_string(pid_path()) {
        if let Ok(pid) = raw.trim().parse::<u32>() {
            if pid != std::process::id() && Path::new(&format!("/proc/{pid}")).exists() {
                let _ = std::fs::write(show_path(), now_secs().to_string());
                println!("desktop-applet already running (pid {pid}); asked it to show itself");
                return false;
            }
        }
    }
    let _ = std::fs::create_dir_all(runtime_dir());
    let _ = std::fs::write(pid_path(), std::process::id().to_string());
    true
}

struct App {
    core: CoreState,
    cfg: Config,
    state_file: PathBuf,
    fixture: Option<Phase>,
    doctor_summary: String,
    last_show_mtime: Option<SystemTime>,
    position: Option<(f32, f32)>,
    position_dirty: bool,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Press(Button),
    HelperDone(Result<String, String>),
    Key(KeyEvent),
    CloseRequested(window::Id),
    WindowEvent(iced::event::Event),
}

impl App {
    fn new(cfg: Config, state_file: PathBuf, fixture: Option<Phase>) -> Self {
        let mut app = App {
            core: CoreState::default(),
            cfg,
            state_file,
            fixture,
            doctor_summary: String::new(),
            last_show_mtime: std::fs::metadata(show_path()).and_then(|m| m.modified()).ok(),
            position: None,
            position_dirty: false,
        };
        app.poll();
        app
    }

    fn poll(&mut self) {
        if let Some(phase) = self.fixture {
            let mut hs = fixture_state(phase);
            hs.updated_at = Some(now_secs());
            core_update(&mut self.core, Event::HelperState { state: hs, now: now_secs() });
            return;
        }
        match std::fs::read_to_string(&self.state_file) {
            Ok(raw) => match parse_helper_state(&raw) {
                Ok(hs) => {
                    core_update(
                        &mut self.core,
                        Event::HelperState { state: hs, now: now_secs() },
                    );
                }
                Err(e) => {
                    core_update(
                        &mut self.core,
                        Event::HelperMissing {
                            reason: e,
                            next: "run Doctor".into(),
                        },
                    );
                }
            },
            Err(_) => {
                core_update(
                    &mut self.core,
                    Event::HelperMissing {
                        reason: format!(
                            "helper state not found at {}",
                            self.state_file.display()
                        ),
                        next: "start the helper from rtui, or run Doctor".into(),
                    },
                );
            }
        }
    }

    fn dispatch(&mut self, event: Event) -> Task<Message> {
        match core_update(&mut self.core, event) {
            Effect::Helper(op) => {
                let cfg = self.cfg.clone();
                let state_file = self.state_file.clone();
                let fixture = self.fixture.is_some();
                Task::perform(
                    async move { exec_op(cfg, state_file, fixture, op) },
                    Message::HelperDone,
                )
            }
            Effect::None => Task::none(),
        }
    }
}

fn update(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Tick => {
            app.poll();
            if app.position_dirty {
                if let Some((x, y)) = app.position {
                    save_position(x, y);
                }
                app.position_dirty = false;
            }
            // Reopen request from a second run?
            let mtime = std::fs::metadata(show_path()).and_then(|m| m.modified()).ok();
            if mtime.is_some() && mtime != app.last_show_mtime {
                app.last_show_mtime = mtime;
                return window::latest().and_then(|id| window::set_mode(id, window::Mode::Windowed));
            }
            Task::none()
        }
        Message::Press(b) => {
            let event = match b {
                Button::Observe => Event::Observe,
                Button::Point => Event::Point,
                Button::Stop => Event::Stop,
                Button::Resume => Event::Resume,
                Button::Approve => Event::Approve,
                Button::Decline => Event::Decline,
                Button::Doctor => {
                    app.doctor_summary = doctor_checks(&app.cfg, &app.state_file)
                        .iter()
                        .map(|c| format!("{}: {}", c.name, c.detail))
                        .collect::<Vec<_>>()
                        .join("\n");
                    Event::Doctor
                }
                Button::Details => Event::ToggleDetails,
            };
            app.dispatch(event)
        }
        Message::HelperDone(result) => app.dispatch(Event::HelperDone(result)),
        Message::Key(KeyEvent::KeyPressed { key, .. }) => match key.as_ref() {
            Key::Named(key::Named::Escape) => window::latest()
                .and_then(|id| window::set_mode(id, window::Mode::Hidden)),
            Key::Character("o") => app.dispatch(Event::Observe),
            Key::Character("s") => app.dispatch(Event::Stop),
            Key::Character("r") => app.dispatch(Event::Resume),
            _ => Task::none(),
        },
        Message::Key(_) => Task::none(),
        // Close button hides; process keeps running, state
        // keeps updating. Reopen by running the binary again.
        Message::CloseRequested(id) => window::set_mode(id, window::Mode::Hidden),
        Message::WindowEvent(iced::event::Event::Window(window::Event::Moved(
            point,
        ))) => {
            app.position = Some((point.x, point.y));
            app.position_dirty = true;
            Task::none()
        }
        Message::WindowEvent(_) => Task::none(),
    }
}

fn subscription(_app: &App) -> Subscription<Message> {
    Subscription::batch([
        iced::time::every(Duration::from_millis(500)).map(|_| Message::Tick),
        iced::keyboard::listen().map(Message::Key),
        window::close_requests().map(Message::CloseRequested),
        iced::event::listen().map(Message::WindowEvent),
    ])
}

fn colour(c: desktop_applet_core::Colour) -> Color {
    let hex = c.hex();
    let parse = |i: usize| {
        u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(255) as f32 / 255.0
    };
    Color::from_rgb(parse(1), parse(3), parse(5))
}

fn view(app: &App) -> Element<'_, Message> {
    let vm = core_view(&app.core);
    let mut buttons = row![].spacing(8);
    for (b, enabled) in &vm.buttons {
        buttons = buttons.push(
            button(text(b.label()))
                .on_press_maybe(if *enabled { Some(Message::Press(*b)) } else { None }),
        );
    }
    let mut col = column![
        row![
            text(vm.dot).color(colour(vm.colour)).size(18),
            text(vm.title.clone()).size(16),
        ]
        .spacing(8),
        text(vm.detail.clone()).size(13),
        buttons,
    ]
    .spacing(8)
    .padding(12);
    if vm.busy {
        col = col.push(text("working… (Stop stays available)").size(12));
    }
    if vm.show_details {
        col = col.push(
            text(format!(
                "backend: helper (observe-only slice) · version {}\nstate: {}\n{}",
                stamp(),
                app.state_file.display(),
                app.doctor_summary
            ))
            .size(12),
        );
    }
    col.into()
}

fn print_help() {
    println!(
        "desktop-applet {} — standalone face for the desktop helper (refs #809)\n\
         \n\
         Usage: desktop-applet [--state <path>] [--fixture <phase>]\n\
         \x20      desktop-applet --doctor | --version | --help\n\
         \n\
         Separate dynamic binary (tiny-skia, no wgpu); not part of\n\
         the musl rtui binary. Polls helper state.json every 500 ms;\n\
         buttons exec helper ops argv-only. Observe-only slice:\n\
         Point/Resume/Approve/Decline are named unavailable until\n\
         the helper grows those ops. Close hides the window;\n\
         run the binary again to reopen. Esc hides, o observe,\n\
         s stop, r resume.\n\
         \n\
         Config: {} (helper, state, deskdive,\n\
         always_on_top, x, y). State default: {}.\n\
         --fixture <idle|watching|acting|blocked|handover|error|unavailable>\n\
         shows labelled fixture state for screenshots; no helper runs.",
        stamp(),
        config_path().display(),
        default_state_path().display()
    );
}

fn main() -> iced::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cfg = load_config();
    let mut state_override: Option<PathBuf> = None;
    let mut fixture: Option<Phase> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--version" | "-V" => {
                println!("desktop-applet {}", stamp());
                return Ok(());
            }
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--doctor" => {
                std::process::exit(print_doctor(&cfg, &state_path(&cfg, &state_override)));
            }
            "--state" => {
                i += 1;
                state_override = args.get(i).map(PathBuf::from);
            }
            "--fixture" => {
                i += 1;
                fixture = args.get(i).and_then(|s| Phase::from_label(s));
                if fixture.is_none() {
                    eprintln!("unknown fixture phase; use idle|watching|acting|blocked|handover|error|unavailable");
                    std::process::exit(2);
                }
            }
            other => {
                eprintln!("unknown argument {other:?}; see --help");
                std::process::exit(2);
            }
        }
        i += 1;
    }
    let state_file = state_path(&cfg, &state_override);
    if fixture.is_none() && !claim_or_reopen() {
        return Ok(());
    }
    let position = match (cfg.x, cfg.y) {
        (Some(x), Some(y)) => window::Position::Specific(iced::Point::new(x, y)),
        _ => window::Position::Default,
    };
    let level = if cfg.always_on_top {
        window::Level::AlwaysOnTop
    } else {
        window::Level::Normal
    };
    iced::application(
        move || App::new(cfg.clone(), state_file.clone(), fixture),
        update,
        view,
    )
    .title(|_app: &App| format!("Desktop applet {}", stamp()))
    .subscription(subscription)
    .theme(|_app: &App| Theme::Dark)
    .window_size((360.0, 150.0))
    .position(position)
    .level(level)
    .run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_state_without_schema_is_v1() {
        let hs = parse_helper_state(
            r#"{"state":"watching","workspace":"ws4","target":"waveform","updated_at":1000}"#,
        )
        .unwrap();
        assert_eq!(hs.schema, 1);
        assert_eq!(hs.phase, Phase::Watching);
        assert_eq!(hs.workspace.as_deref(), Some("ws4"));
    }

    #[test]
    fn unknown_phase_is_named_error() {
        let err = parse_helper_state(r#"{"state":"dancing"}"#).unwrap_err();
        assert!(err.contains("dancing"));
    }

    #[test]
    fn plan_parsed_from_state() {
        let hs = parse_helper_state(
            r#"{"schema":1,"state":"blocked","plan":{"id":"p1","hash":"h1","expires_at":2000}}"#,
        )
        .unwrap();
        assert_eq!(hs.plan.unwrap().hash, "h1");
    }

    #[test]
    fn fixture_is_labelled_not_live() {
        let hs = fixture_state(Phase::Watching);
        assert!(hs.detail.unwrap().contains("fixture"));
        assert!(hs.target.unwrap().contains("你好"));
    }

    #[test]
    fn version_stamp_carries_pr_slot() {
        assert!(stamp().contains("-pr"));
    }

    #[test]
    fn runtime_libs_match_spike_dlopen_list() {
        assert_eq!(
            RUNTIME_LIBS,
            [
                "libX11.so.6",
                "libX11-xcb.so.1",
                "libxcb.so.1",
                "libXcursor.so.1",
                "libXi.so.6",
                "libxkbcommon.so.0",
                "libxkbcommon-x11.so.0",
            ]
        );
        assert!(lib_present("libXcursor.so.1", "libXcursor.so.1 (libc6) => /usr/lib64/libXcursor.so.1"));
        assert!(!lib_present("libNope.so.9", ""));
    }

    #[test]
    fn unavailable_ops_are_named_not_faked() {
        let err = exec_op(
            Config::default(),
            PathBuf::from("/nonexistent/state.json"),
            false,
            HelperOp::Point,
        )
        .unwrap_err();
        assert!(err.contains("helper op unavailable: point"));
    }
}
