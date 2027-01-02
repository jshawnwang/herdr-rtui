//! Unit tests for the crate modules.
//!
//! Principle: Honesty.
//! Class: glue.
//! Boundary: evidence only — demo fixtures are labelled
//! demo and never upgrade a live claim; live behaviour
//! needs a real hc run.
//! Stock upstream: works — no upstream shape of its own.

    #[test]
    fn program_recovery_keys_and_sidebar_name_first() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let name = |c, m| hc_key_name(&KeyEvent::new(c, m));
        assert_eq!(name(KeyCode::Enter, KeyModifiers::NONE).as_deref(), Some("enter"));
        assert_eq!(name(KeyCode::Esc, KeyModifiers::NONE).as_deref(), Some("esc"));
        assert_eq!(name(KeyCode::BackTab, KeyModifiers::SHIFT).as_deref(), Some("shift+tab"));
        assert_eq!(name(KeyCode::Up, KeyModifiers::NONE).as_deref(), Some("up"));
        assert_eq!(
            name(KeyCode::Char('c'), KeyModifiers::CONTROL).as_deref(),
            Some("ctrl+c")
        );
        assert_eq!(name(KeyCode::Char('x'), KeyModifiers::NONE).as_deref(), Some("x"));
        // Sidebar: address prefix stripped, detail/@machine
        // dropped before the name truncates, hash shortened.
        let mut t = entry("t3 worker-long-name", "t3");
        t.detail = "some-detail".into();
        t.machine = Some("box".into());
        assert_eq!(terminal_row_text(&t, 16), "worker-long-name");
        assert_eq!(terminal_row_text(&t, 30), "worker-long-name some-detail");
        assert_eq!(terminal_row_text(&t, 40), "worker-long-name some-detail");
        let h = entry("t9 0123456789abcdef0123", "t9");
        assert_eq!(terminal_row_text(&h, 16), "01234567…");
    }
    #[test]
    fn refresh_redraw_chords_and_stale_marker() {
        for (spec, want) in [("prefix+r", config::Action::Refresh),
                             ("prefix+ctrl+r", config::Action::Redraw),
                             ("prefix+shift+r", config::Action::ReloadConfig)] {
            assert_eq!(config::builtin_prefix_action(
                &config::parse_chord(spec).unwrap(), true, &Default::default()),
                Some(want), "{spec}");
        }
        let cfg = config::Config::default();
        let mut snap = hc::demo_snapshot("test");
        snap.live = true; snap.stale = true;
        assert!(tab_bar_right(&snap, &cfg).contains("stale"));
        snap.stale = false;
        assert!(!tab_bar_right(&snap, &cfg).contains("stale"));
    }
    #[test]
    fn zoom_geometry_fills_frame_and_restores() {
        let cfg = config::Config::default();
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::Right,
            mod_size: 30, mod_name: Some("clock".into()) };
        for w in [60u16, 80, 100] {
            let area = ratatui::layout::Rect::new(0, 0, w, 24);
            let pane = zoomed_geometry(area, &cfg, &layout, FocusPane::Pane);
            assert_eq!(pane.output.unwrap().width, w);
            assert_eq!(pane.tab_bar.height, 0);
            assert_eq!(pane.status_bar.height, 1);
            let side = zoomed_geometry(area, &cfg, &layout, FocusPane::Sidebar);
            assert_eq!(side.sidebar.width, w);
            let md = zoomed_geometry(area, &cfg, &layout, FocusPane::Mod);
            assert_eq!(md.main.width, w);
            // Restore = normal geometry, layout untouched.
            assert_eq!(layout.mod_dock, ModDock::Right);
            assert!(pane_geometry(area, &cfg, &layout).sidebar.width < w);
        }
        assert_eq!(config::builtin_prefix_action(
            &config::parse_chord("prefix+z").unwrap(), true, &Default::default()),
            Some(config::Action::ZoomToggle));
    }

    #[test]
    fn chrome_targets_m1_clickable() {
        // #301: every visible symbol target exists, pane
        // header order is | - maximize x flush right, split
        // carries the clicked pane, compact/off/ascii hold.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        // Folded main (sidebar focus): no close x.
        let folded = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 30), &cfg,
            &App::default(), &snap, &LayoutState::from_cfg(&cfg));
        assert!(!folded.iter().any(|t| t.kind == ChromeKind::CloseTab(0)));
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let kind = |k: ChromeKind| targets.iter().find(|t| t.kind == k);
        for k in [
            ChromeKind::NewTab,
            ChromeKind::SplitBeside(0),
            ChromeKind::SplitBelow(0),
            ChromeKind::ZoomPane(0),
            ChromeKind::ClosePane(0),
            ChromeKind::Menu,
            ChromeKind::ToggleSidebar,
            ChromeKind::Cm,
        ] {
            assert!(kind(k).is_some(), "missing {k:?}");
        }
        // Merged top row (refs #627): no standalone
        // center pane-id; the t-id inside the main
        // identity `t1·local·claude` left of the fixed
        // cluster copies full host·pane-id. Main has
        // no close-tab × on the identity.
        assert!(kind(ChromeKind::CloseTab(0)).is_none());
        let pid = kind(ChromeKind::CopyPaneId(0)).unwrap();
        assert_eq!(pid.y, 0);
        assert_eq!(pid.glyph, "");
        assert_eq!(pid.w, 2);
        assert_eq!(pid.label, "copy local\u{b7}t1");
        assert_eq!(pid.hint, "click copies");
        assert_eq!(kind(ChromeKind::NewTab).unwrap().x, 3, "+ after brand");
        assert_eq!(pane_short_id("box/t3"), "t3");
        assert_eq!(pane_short_id("t7"), "t7");
        // Quit + report issue are menu-only (#398).
        assert!(kind(ChromeKind::Quit).is_none());
        assert!(kind(ChromeKind::ReportIssue).is_none());
        let (sb, sbl, zm, cp) = (
            kind(ChromeKind::SplitBeside(0)).unwrap(),
            kind(ChromeKind::SplitBelow(0)).unwrap(),
            kind(ChromeKind::ZoomPane(0)).unwrap(),
            kind(ChromeKind::ClosePane(0)).unwrap(),
        );
        assert_eq!(
            (sb.glyph.as_str(), sbl.glyph.as_str(),
             zm.glyph.as_str(), cp.glyph.as_str()),
            ("|", "-", "\u{2197}", "\u{00d7}")
        );
        assert!(sb.x < sbl.x && sbl.x < zm.x && zm.x < cp.x, "order | - max x");
        assert_eq!(cp.y, 0, "merged icons in tab row (#487)");
        assert_eq!(cp.x, 91, "close-pane x fixed at right edge (demo marker): {}", cp.x);
        assert!(sb.enabled && sbl.enabled, "split enabled: {}", sb.hint);
        assert!(sb.hint.contains("^B"), "shortcut hint: {}", sb.hint);
        // Last tab: close pane dim with honest hint.
        assert!(!cp.enabled && cp.hint.contains("last"), "{}", cp.hint);
        // Hit test round-trips.
        assert_eq!(
            chrome_at(frame, &cfg, &app, &snap, &layout, sb.x, sb.y).unwrap().kind,
            ChromeKind::SplitBeside(0)
        );
        // Two panes: split still enabled on BOTH panes,
        // each target addressed to its own pane.
        let app2 = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        let t2 = chrome_targets(frame, &cfg, &app2, &snap, &layout);
        for i in [1usize, 2] {
            for k in [ChromeKind::SplitBeside(i), ChromeKind::SplitBelow(i)] {
                let t = t2.iter().find(|t| t.kind == k)
                    .unwrap_or_else(|| panic!("missing {k:?}"));
                assert!(t.enabled, "{k:?} dimmed at 2 panes: {}", t.hint);
            }
            assert!(t2.iter().any(|t| t.kind == ChromeKind::ClosePane(i) && t.enabled));
            // Split headers keep the tiny pane-id (#446).
            let pid = t2.iter()
                .find(|t| t.kind == ChromeKind::CopyPaneId(i))
                .unwrap_or_else(|| panic!("missing copy id {i}"));
            assert_eq!(pid.y, 1);
            assert_eq!(pid.label, format!("copy local\u{b7}t{}", i + 1));
        }
        // 60 cols: merged row fits all five icons incl.
        // maximize (refs #487); refresh stays menu-only.
        let f60 = ratatui::layout::Rect::new(0, 0, 60, 24);
        let t60 = chrome_targets(f60, &cfg, &app, &snap, &layout);
        assert!(!t60.iter().any(|t| t.kind == ChromeKind::Refresh));
        assert!(t60.iter().any(|t| matches!(t.kind, ChromeKind::ZoomPane(_))), "zoom fits at 60 merged");
        assert!(t60.iter().any(|t| matches!(t.kind, ChromeKind::SplitBeside(_))));
        assert!(t60.iter().any(|t| t.kind == ChromeKind::Menu));
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(_, _, k, e)| *k == ChromeKind::Refresh && *e));
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::ZoomPane(_))));
        assert!(items.iter().any(|(_, _, k, e)| *k == ChromeKind::Quit && *e),
            "quit in menu");
        // Desktop HUD switch row (refs #849): present in
        // the menu, enabled while the daemon has not
        // named it disabled.
        assert!(items.iter().any(|(label, _, k, e)|
            *k == ChromeKind::DesktopSwitch && *e
                && label.contains("desktop HUD")),
            "desktop HUD switch in menu");
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::SplitBeside(_))));
        assert!(items.iter().any(|(_, _, k, _)| matches!(k, ChromeKind::SplitBelow(_))));
        // click_bar off: no targets at all.
        let off = config::Config { click_bar: config::ClickBar::Off, ..cfg.clone() };
        assert!(chrome_targets(frame, &off, &app, &snap, &layout).is_empty());
        // Compact config at 100: same drops as 60 cols.
        let compact = config::Config { click_bar: config::ClickBar::Compact, ..cfg.clone() };
        let tc = chrome_targets(frame, &compact, &app, &snap, &layout);
        assert!(!tc.iter().any(|t| t.kind == ChromeKind::Refresh));
        assert!(tc.iter().any(|t| t.kind == ChromeKind::Menu));
        // ASCII escape hatch covers every glyph.
        let ascii = config::Config { icons: config::IconSet::Ascii, ..cfg.clone()
        };
        let ta = chrome_targets(frame, &ascii, &app, &snap, &layout);
        let glyph = |k: ChromeKind| ta.iter().find(|t| t.kind == k).unwrap().glyph.clone();
        assert_eq!(glyph(ChromeKind::ClosePane(0)), "x");
        assert_eq!(glyph(ChromeKind::ZoomPane(0)), "^");
        assert_eq!(glyph(ChromeKind::Menu), " = ");
        assert_eq!(glyph(ChromeKind::ToggleSidebar), " < ");
        assert!(ta.iter().all(|t| t.glyph.is_ascii()), "ascii glyphs");
        // Mod docked: picker + close mod on its header.
        let docked = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 40,
            mod_name: Some("test".into()),
        };
        let tm = chrome_targets(frame, &cfg, &app, &snap, &docked);
        assert!(tm.iter().any(|t| t.kind == ChromeKind::CloseMod && t.enabled));
        assert_eq!(tm.iter().filter(|t| t.kind == ChromeKind::ModPicker).count(), 1,
            "mod header picker only; status picker in menu");
    }
    #[test]
    fn hover_x_style_glyphs_and_tooltip_delay() {
        // #486: heavier glyphs unicode-only, ascii keeps
        // rest glyph; tooltip waits out the delay, sweep
        // (kind change) restarts it, press/menu/modal
        // suppress, click-dismiss (hover_since None) holds
        // until re-hover.
        let cfg = config::Config::default();
        let ascii = config::Config {
            icons: config::IconSet::Ascii, ..cfg.clone()
        };
        assert_eq!(chrome_hover_glyph(
            ChromeKind::ClosePane(0), &cfg, "\u{00d7}"), "\u{2715}");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::SplitBeside(0), &cfg, "|"), "\u{2503}");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::SplitBelow(0), &cfg, "-"), "\u{2501}");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::NewTab, &cfg, "+"), "\u{271a}");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::Menu, &cfg, " \u{2261} "), " \u{2630} ");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::ClosePane(0), &ascii, "x"), "x");
        assert_eq!(chrome_hover_glyph(
            ChromeKind::Menu, &ascii, " = "), " = ");
        // Every tooltip icon name has an SVG document.
        for kind in [
            ChromeKind::ClosePane(0), ChromeKind::NewTab,
            ChromeKind::SplitBeside(0), ChromeKind::SplitBelow(0),
            ChromeKind::ZoomPane(0), ChromeKind::StackPane(0),
            ChromeKind::PinPane(0), ChromeKind::ToggleSidebar,
            ChromeKind::ModPicker, ChromeKind::Menu,
            ChromeKind::Help, ChromeKind::Refresh,
            ChromeKind::CopyPaneId(0), ChromeKind::Cm,
        ] {
            let svg = hover_tooltip_svg(hover_tooltip_icon_name(kind));
            assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"),
                    "{kind:?}: {svg}");
        }
        let snap = hc::demo_snapshot("demo data (--demo)");
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        let t0 = std::time::Instant::now();
        app.set_hover_chrome(Some(ChromeKind::SplitBeside(0)));
        app.hover_since = Some((
            ChromeKind::SplitBeside(0),
            t0,
        ));
        let due = |app: &App, at: std::time::Instant| {
            hover_tooltip_target(frame, &cfg, app, &snap, &layout, at, false)
        };
        assert!(due(&app, t0).is_none(), "no tooltip instantly");
        assert!(due(&app, t0 + Duration::from_millis(
            HOVER_TOOLTIP_DELAY_MS - 1)).is_none(), "delay holds");
        let target = due(&app, t0 + Duration::from_millis(
            HOVER_TOOLTIP_DELAY_MS)).expect("tooltip due");
        assert_eq!(target.label, "split beside");
        assert!(hover_tooltip_text(&target).contains("split beside \u{b7}"),
                "{}", hover_tooltip_text(&target));
        // Sweep to another icon restarts the delay.
        app.set_hover_chrome(Some(ChromeKind::ClosePane(0)));
        assert!(due(&app, std::time::Instant::now()).is_none(),
                "sweep restarts delay");
        // Press / menu / modal suppress even when due.
        app.hover_since = Some((ChromeKind::ClosePane(0), t0));
        app.pressed_chrome = Some(ChromeKind::ClosePane(0));
        assert!(due(&app, t0 + Duration::from_secs(2)).is_none(), "pressed");
        app.pressed_chrome = None;
        app.menu = Some(0);
        assert!(due(&app, t0 + Duration::from_secs(2)).is_none(), "menu");
        app.menu = None;
        assert!(hover_tooltip_target(
            frame, &cfg, &app, &snap, &layout,
            t0 + Duration::from_secs(2), true).is_none(), "modal");
        // Click-dismissed: hover stays, tooltip does not return.
        app.hover_since = None;
        assert!(due(&app, t0 + Duration::from_secs(2)).is_none(), "clicked");
        // A+C phases: touch -> lift at 120 ms, motion
        // off = lifted immediately, ripple steps + ends.
        let mut anim = App::default();
        anim.set_hover_chrome(Some(ChromeKind::SplitBeside(0)));
        anim.hover_since =
            Some((ChromeKind::SplitBeside(0), t0));
        assert_eq!(hover_phase(&anim, ChromeKind::SplitBeside(0),
                               &cfg, t0), HoverPhase::Touch);
        assert_eq!(hover_phase(&anim, ChromeKind::SplitBeside(0),
                               &cfg, t0 + Duration::from_millis(120)),
                   HoverPhase::Lift);
        let still = config::Config { motion: false, ..cfg.clone() };
        assert_eq!(hover_phase(&anim, ChromeKind::SplitBeside(0),
                               &still, t0), HoverPhase::Lift,
                   "motion off: no animation steps");
        anim.chrome_ripple =
            Some((ChromeKind::SplitBeside(0), 93, 1, t0));
        assert_eq!(ripple_step(&anim, &cfg, t0).map(|r| r.3), Some(0));
        assert_eq!(ripple_step(&anim, &cfg,
                               t0 + Duration::from_millis(130))
                       .map(|r| r.3), Some(1));
        assert_eq!(ripple_step(&anim, &cfg,
                               t0 + Duration::from_millis(250))
                       .map(|r| r.3), Some(2));
        assert!(ripple_step(&anim, &cfg,
                            t0 + Duration::from_millis(350)).is_none(),
                "ripple ends, no bounce loop");
        assert!(ripple_step(&anim, &still, t0).is_none(),
                "motion off: no ripple");
        assert!(hover_wake_in(&anim, &cfg, t0).is_some(),
                "animation wake scheduled");
        // click_bar=off: no target, no tooltip.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        app.hover_since = Some((ChromeKind::ClosePane(0), t0));
        assert!(hover_tooltip_target(
            frame, &off, &app, &snap, &layout,
            t0 + Duration::from_secs(2), false).is_none(), "off");
    }

    #[test]
    fn hover_tooltip_rect_clamps_edges() {
        // #486: right-edge close x and bottom status icon
        // clamp inside; top-row icon opens below; 60 cols fits.
        let mk = |x: u16, y: u16| ChromeTarget {
            kind: ChromeKind::ClosePane(0),
            x, y, w: 1,
            glyph: "\u{00d7}".into(),
            label: "close pane".into(),
            hint: "^B x (terminal keeps running)".into(),
            enabled: true,
        };
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let text = hover_tooltip_text(&mk(99, 1));
        let r = hover_tooltip_rect(frame, &mk(99, 1), &text).unwrap();
        assert!(r.x + r.width <= 100 && r.y == 2, "right/top: {r:?}");
        assert_eq!(r.height, 6, "3 icon rows + label + border");
        let r = hover_tooltip_rect(frame, &mk(95, 29), &text).unwrap();
        assert!(r.y + r.height <= 29, "status icon opens above: {r:?}");
        assert!(r.x + r.width <= 100, "clamped: {r:?}");
        let f60 = ratatui::layout::Rect::new(0, 0, 60, 24);
        let r = hover_tooltip_rect(f60, &mk(59, 1), &text).unwrap();
        assert!(r.x + r.width <= 60 && r.y + r.height <= 24, "60: {r:?}");
        assert!(hover_tooltip_rect(
            ratatui::layout::Rect::new(0, 0, 40, 6), &mk(39, 1), &text)
            .is_none(), "too short: no tooltip, no overflow");
    }

    #[test]
    fn hover_stable_zone_box_grace_label() {
        // #486 follow-up: wider hover zone (click stays
        // 1 cell), tooltip box hoverable, 300 ms grace,
        // shorter tooltip label. Sweep/click-dismiss/
        // modal suppression unchanged.
        let cfg = config::Config::default();
        let snap = hc::demo_snapshot("demo data (--demo)");
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let close = targets.iter()
            .find(|t| t.kind == ChromeKind::ClosePane(0))
            .unwrap().clone();
        let zoom = targets.iter()
            .find(|t| t.kind == ChromeKind::ZoomPane(0))
            .unwrap().clone();
        assert_eq!(close.x, zoom.x + 2, "slots 2 cells apart");
        let gap = close.x - 1;
        // Click/press stays exactly 1 cell: the gap
        // between zoom and close clicks neither.
        let clicked = chrome_at(
            frame, &cfg, &app, &snap, &layout, gap, close.y);
        assert!(clicked.is_none()
            || !matches!(clicked.unwrap().kind,
                ChromeKind::ClosePane(_) | ChromeKind::ZoomPane(_)),
            "gap click must not mis-click a neighbour");
        assert_eq!(chrome_at(frame, &cfg, &app, &snap, &layout,
            close.x, close.y).unwrap().kind,
            ChromeKind::ClosePane(0), "icon cell still clicks");
        // Hover zone: gap + 1-cell drift hover, nearest
        // wins, tie keeps the current icon, else the
        // left one deterministically.
        let hover = |app: &App, x: u16, y: u16| {
            chrome_hover_at(frame, &cfg, app, &snap, &layout, x, y)
                .map(|t| t.kind)
        };
        assert_eq!(hover(&app, gap, close.y),
            Some(ChromeKind::ZoomPane(0)), "gap tie: left icon");
        app.hover_chrome = Some(ChromeKind::ClosePane(0));
        assert_eq!(hover(&app, gap, close.y),
            Some(ChromeKind::ClosePane(0)),
            "gap tie: current icon keeps hover");
        assert_eq!(hover(&app, close.x, close.y + 1),
            Some(ChromeKind::ClosePane(0)), "drift 1 down hovers");
        assert_eq!(hover(&app, close.x + 1, close.y),
            Some(ChromeKind::ClosePane(0)),
            "drift 1 right hovers"
        );
        assert_ne!(
            hover(&app, close.x, close.y + 2),
            Some(ChromeKind::ClosePane(0)),            "2 rows away is not the close hover zone");
        // Wide targets hover exact only (status menu is
        // a 3-cell touch slot; the row above is pane).
        let menu = targets.iter()
            .find(|t| t.kind == ChromeKind::Menu).unwrap().clone();
        assert_eq!(hover(&app, menu.x + 1, menu.y),
            Some(ChromeKind::Menu), "menu slot hovers");
        assert_ne!(hover(&app, menu.x + 1, menu.y - 1),
            Some(ChromeKind::Menu), "wide target does not spill");
        // Shorter tooltip label: parenthetical dropped
        // in the tooltip only; hint/status keep it, and
        // honest reasons without one stay whole.
        let mk = |label: &str, hint: &str| ChromeTarget {
            kind: ChromeKind::ClosePane(0),
            x: 90, y: 0, w: 1,
            glyph: "\u{00d7}".into(),
            label: label.into(), hint: hint.into(),
            enabled: true,
        };
        assert_eq!(hover_tooltip_text(
            &mk("close pane", "^B x (terminal keeps running)")),
            "close pane \u{b7} ^B x");
        assert_eq!(hover_tooltip_text(
            &mk("close pane",
                "last pane of last tab \u{2014} cannot close")),
            "close pane \u{b7} last pane of last tab \u{2014} cannot close");
        assert_eq!(hover_tooltip_text(&mk("split beside", "^B v")),
            "split beside \u{b7} ^B v");
        // Grace state machine.
        let t0 = std::time::Instant::now();
        let ms = Duration::from_millis;
        let due = |app: &App, at: std::time::Instant| {
            hover_tooltip_target(
                frame, &cfg, app, &snap, &layout, at, false)
                .map(|t| t.kind)
        };
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        app.hover_pointer(Some(ChromeKind::ClosePane(0)), t0);
        assert_eq!(due(&app, t0 + ms(HOVER_TOOLTIP_DELAY_MS)),
            Some(ChromeKind::ClosePane(0)), "dwell shows tooltip");
        // Leave: tooltip/hover survive the grace, then go.
        app.hover_pointer(None, t0 + ms(400));
        assert_eq!(app.hover_chrome, Some(ChromeKind::ClosePane(0)),
            "leaving starts grace, not an instant clear");
        assert_eq!(due(&app, t0 + ms(400 + HOVER_GRACE_MS - 1)),
            Some(ChromeKind::ClosePane(0)), "tooltip in grace");
        assert_eq!(due(&app, t0 + ms(400 + HOVER_GRACE_MS)), None,
            "tooltip gone after grace");
        // Moving around outside never extends the grace.
        app.hover_pointer(None, t0 + ms(600));
        app.expire_hover_grace(t0 + ms(400 + HOVER_GRACE_MS));
        assert_eq!(app.hover_chrome, None, "grace expiry clears");
        // Re-enter same icon inside grace: tooltip back
        // immediately, no new dwell (since untouched).
        app.hover_pointer(Some(ChromeKind::ClosePane(0)), t0);
        app.hover_pointer(None, t0 + ms(400));
        app.hover_pointer(
            Some(ChromeKind::ClosePane(0)), t0 + ms(600));
        assert_eq!(app.hover_left_at, None);
        assert_eq!(due(&app, t0 + ms(600)),
            Some(ChromeKind::ClosePane(0)),
            "re-entry in grace: no new dwell");
        // Leaving to a different icon switches normally
        // with its own dwell; sweeping shows nothing.
        app.hover_pointer(Some(ChromeKind::ZoomPane(0)), t0 + ms(700));
        assert_eq!(due(&app, t0 + ms(700)), None,
            "different icon: own dwell");
        assert_eq!(due(&app, t0 + ms(700 + HOVER_TOOLTIP_DELAY_MS)),
            Some(ChromeKind::ZoomPane(0)));
        let mut sweep = App::default();
        sweep.focus_pane = FocusPane::Pane;
        sweep.hover_pointer(Some(ChromeKind::ZoomPane(0)), t0);
        sweep.hover_pointer(
            Some(ChromeKind::SplitBelow(0)), t0 + ms(100));
        sweep.hover_pointer(Some(ChromeKind::ClosePane(0)), t0 + ms(200));
        assert_eq!(due(&sweep, t0 + ms(300)), None,
            "sweep across icons shows no tooltip");
        // Click-dismissed: no grace; leaving clears, so
        // returning is a fresh re-hover with a dwell.
        let mut clicked = App::default();
        clicked.focus_pane = FocusPane::Pane;
        clicked.hover_pointer(Some(ChromeKind::ClosePane(0)), t0);
        clicked.hover_since = None;
        clicked.hover_pointer(None, t0 + ms(400));
        assert_eq!(clicked.hover_chrome, None,
            "click-dismissed hover clears on leave");
        clicked.hover_pointer(
            Some(ChromeKind::ClosePane(0)), t0 + ms(500));
        assert_eq!(due(&clicked, t0 + ms(500)), None,
            "re-hover dwells again");
        // Grace wake exists even with motion off.
        let still = config::Config { motion: false, ..cfg.clone() };
        let mut grace = App::default();
        grace.hover_pointer(Some(ChromeKind::ClosePane(0)), t0);
        grace.hover_pointer(None, t0 + ms(400));
        let wake = hover_wake_in(&grace, &still, t0 + ms(400))
            .expect("grace wake scheduled");
        assert!(wake <= ms(HOVER_GRACE_MS), "wake {wake:?}");
        // Tooltip box is hoverable only while shown:
        // inside the box bridges, before dwell / modal /
        // menu there is no box.
        let mut boxed = App::default();
        boxed.focus_pane = FocusPane::Pane;
        boxed.hover_pointer(Some(ChromeKind::ClosePane(0)), t0);
        let text = hover_tooltip_text(&close);
        let rect = hover_tooltip_rect(frame, &close, &text).unwrap();
        let box_at = |app: &App, x: u16, y: u16,
                      at: std::time::Instant, modal: bool| {
            hover_tooltip_box_at(frame, &cfg, app, &snap, &layout,
                x, y, at, modal)
        };
        let shown = t0 + ms(HOVER_TOOLTIP_DELAY_MS);
        assert_eq!(box_at(&boxed, rect.x + 1,
            rect.y + rect.height - 1, shown, false),
            Some(ChromeKind::ClosePane(0)),
            "box interior bridges"
        );
        assert_eq!(
            box_at(&boxed, close.x, close.y + 1, shown, false),
            Some(ChromeKind::ClosePane(0)),            "drift 1 down onto the box keeps the tooltip");
        assert_eq!(box_at(&boxed, rect.x + 1, rect.y + 1, t0, false),
            None, "no box before the dwell");
        assert_eq!(box_at(&boxed, rect.x + 1, rect.y + 1, shown, true),
            None, "modal suppresses the box");
        boxed.menu = Some(0);
        assert_eq!(box_at(&boxed, rect.x + 1, rect.y + 1, shown, false),
            None, "menu suppresses the box");
        boxed.menu = None;
        assert_eq!(box_at(&boxed, 0, rect.y + 1, shown, false), None,
            "outside the box is not the box");
        // Max/zoom view (Shawn's primary repro): close
        // x flush at the top-right frame edge. The hover
        // zone clamps at the edge (no wrap, neighbour
        // slot not stolen), the box clamps inside, and
        // drifting down onto it still bridges.
        let mut zoomed = App::default();
        zoomed.focus_pane = FocusPane::Pane;
        zoomed.zoom = Some(FocusPane::Pane);
        let zt = chrome_targets(frame, &cfg, &zoomed, &snap, &layout);
        let zclose = zt.iter()
            .filter(|t| matches!(t.kind, ChromeKind::ClosePane(_)))
            .max_by_key(|t| t.x).unwrap().clone();
        assert_eq!(zclose.x, frame.width - 1,
            "zoom close flush at right edge: {zclose:?}");
        zoomed.hover_chrome = Some(zclose.kind);
        assert_eq!(hover(&zoomed, zclose.x, zclose.y + 1),
            Some(zclose.kind),
            "zoom drift 1 down hovers"
        );
        assert_eq!(
            hover(&zoomed, zclose.x - 1, zclose.y),
            Some(zclose.kind),            "zoom gap tie keeps current, neighbour not stolen");
        let zclicked = chrome_at(frame, &cfg, &zoomed, &snap,
            &layout, zclose.x - 1, zclose.y);
        assert!(zclicked.is_none()
            || zclicked.unwrap().kind != zclose.kind,
            "zoom gap click does not mis-click close");
        let ztext = hover_tooltip_text(&zclose);
        let zrect = hover_tooltip_rect(frame, &zclose, &ztext)
            .unwrap();
        assert!(zrect.x + zrect.width <= frame.width,
            "zoom tooltip box clamped inside: {zrect:?}");
        zoomed.hover_chrome = None;
        zoomed.hover_pointer(Some(zclose.kind), t0);
        assert_eq!(hover_tooltip_box_at(frame, &cfg, &zoomed,
            &snap, &layout, frame.width - 1, zrect.y,
            shown, false), Some(zclose.kind),
            "zoom box top-right corner bridges");
        // Split view: per-pane headers, rightmost close
        // also flush; same drift/gap rules.
        let mut split = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair(
                "t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        split.stack = false;
        let st = chrome_targets(frame, &cfg, &split, &snap, &layout);
        let sclose = st.iter()
            .filter(|t| matches!(t.kind, ChromeKind::ClosePane(_)))
            .max_by_key(|t| t.x).unwrap().clone();
        split.hover_chrome = Some(sclose.kind);
        assert_eq!(hover(&split, sclose.x, sclose.y + 1),
            Some(sclose.kind), "split drift 1 down hovers");
        let sclicked = chrome_at(frame, &cfg, &split, &snap,
            &layout, sclose.x - 1, sclose.y);
        assert!(sclicked.is_none()
            || sclicked.unwrap().kind != sclose.kind,
            "split gap click does not mis-click close");
    }

    #[test]
    fn hover_x_style_frame_rest_hover_tooltip() {
        // #486 drawn frame at 60/80/100: rest dim, hover
        // vivid + halo in padding + heavier glyph, tooltip
        // box with label/shortcut after delay, status hint
        // replaced (not duplicated), ascii fallback glyph,
        // compact keeps tooltip, no row overflows.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-hover-frame-test-{}.js", std::process::id()));
        std::fs::write(&mod_path,
            r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher =
            ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let render = |cfg: &config::Config, width: u16,
                      hover: Option<ChromeKind>, due: bool| {
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(width, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let mut app = App::default();
            app.focus_pane = FocusPane::Pane;
            if let Some(kind) = hover {
                app.set_hover_chrome(Some(kind));
                if due {
                    app.hover_since = Some((kind,
                        std::time::Instant::now()
                            - Duration::from_secs(2)));
                }
            }
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                draw(f, &snap, &watcher, &mut hitboxes, None, &app,
                     "events: demo", cfg, None, &layout,
                     &mut overlay::OverlayStack::default(), None,
                     &mod_graphics::FrameImages::default(),
                     ratatui_shell::FALLBACK_CELL_PX);
            }).unwrap();
            term.backend().buffer().clone()
        };
        let text = |buf: &ratatui::buffer::Buffer| -> String {
            (0..buf.area.height).map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol()).collect::<String>()
            }).collect::<Vec<_>>().join("\n")
        };
        let cfg = config::Config::default();
        for width in [60u16, 80, 100] {
            // Rest: split glyph plain, no tooltip.
            let buf = render(&cfg, width, None, false);
            let body = text(&buf);
            assert!(!body.contains("split beside \u{b7}"),
                    "{width} rest no tooltip");
            for row in body.lines() {
                assert!(display_width(row) <= width as usize,
                        "{width} overflow: {row}");
            }
            // Hover due: heavier glyph + tooltip label.
            let buf = render(&cfg, width,
                             Some(ChromeKind::SplitBeside(0)), true);
            let body = text(&buf);
            assert!(body.contains('\u{2503}'),
                    "{width} heavier glyph:\n{body}");
            assert!(body.contains("split beside \u{b7} ^B v"),
                    "{width} tooltip text:\n{body}");
            // One hint source: status bar (last row) does
            // not repeat the hover hint while tooltip shows.
            let status: String = (0..width)
                .map(|x| buf[(x, 23)].symbol()).collect();
            assert!(!status.contains("split beside"),
                    "{width} status duplicated hint: {status}");
            for row in body.lines() {
                assert!(display_width(row) <= width as usize,
                        "{width} hover overflow: {row}");
            }
        }
        // Hover not yet due: status hint is the source,
        // no tooltip box yet.
        let buf = render(&cfg, 100,
                         Some(ChromeKind::SplitBeside(0)), false);
        let body = text(&buf);
        // Touch stage: vivid+halo, rest glyph; the
        // heavier glyph arrives at lift (A+C).
        assert!(!body.contains("split beside \u{b7} ^B v"),
                "no tooltip before dwell");
        let status: String = (0..100)
            .map(|x| buf[(x, 23)].symbol()).collect();
        assert!(status.contains("split beside"),
                "pre-delay status hint: {status}");
        // Ascii: rest glyph kept on hover, tooltip text
        // still shows, no unicode heavy glyph.
        let ascii = config::Config {
            icons: config::IconSet::Ascii, ..cfg.clone()
        };
        let buf = render(&ascii, 100,
                         Some(ChromeKind::SplitBeside(0)), true);
        let body = text(&buf);
        // Focused-divider glow uses the heavy bar even in
        // ascii; the chrome icon cell itself stays "|".
        let layout_a = LayoutState::from_cfg(&ascii);
        let mut app_a = App::default();
        app_a.focus_pane = FocusPane::Pane;
        let t_a = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24),
            &ascii, &app_a, &snap, &layout_a)
            .into_iter()
            .find(|t| t.kind == ChromeKind::SplitBeside(0)).unwrap();
        assert_eq!(buf[(t_a.x, t_a.y)].symbol(), "|",
                   "ascii hover keeps rest glyph");
        assert!(body.contains("split beside \u{b7} ^B v"),
                "ascii tooltip:\n{body}");
        // Compact click_bar: tooltip still works.
        let compact = config::Config {
            click_bar: config::ClickBar::Compact, ..cfg.clone()
        };
        let buf = render(&compact, 100,
                         Some(ChromeKind::SplitBeside(0)), true);
        assert!(text(&buf).contains("split beside \u{b7} ^B v"),
                "compact tooltip");
        // Rest dim vs hover vivid + halo: split icon cell.
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        let target = chrome_targets(frame, &cfg, &app, &snap, &layout)
            .into_iter()
            .find(|t| t.kind == ChromeKind::SplitBeside(0)).unwrap();
        let rest = render(&cfg, 100, None, false);
        let hover = render(&cfg, 100,
                           Some(ChromeKind::SplitBeside(0)), false);
        assert_ne!(rest[(target.x, target.y)].fg,
                   hover[(target.x, target.y)].fg,
                   "rest dim -> hover vivid");
        assert_eq!(hover[(target.x, target.y)].fg,
                   color(&cfg.palette.accent), "hover accent");
        assert_eq!(hover[(target.x - 1, target.y)].bg,
                   chrome_halo(ChromeKind::SplitBeside(0), &cfg),
                   "halo into left padding");
        assert_eq!(hover[(target.x + 1, target.y)].bg,
                   chrome_halo(ChromeKind::SplitBeside(0), &cfg),
                   "halo into right padding");
        // Close x red on hover only.
        let close = chrome_targets(frame, &cfg, &app, &snap, &layout)
            .into_iter()
            .find(|t| t.kind == ChromeKind::ClosePane(0)).unwrap();
        let hover_close = render(&cfg, 100,
                                 Some(ChromeKind::ClosePane(0)), false);
        // This close is disabled (last pane of last tab):
        // hover stays dim with the rest glyph, never red;
        // the honest reason is in its tooltip hint. The
        // enabled close red/heavy path is covered by the
        // glyph-map + vivid unit checks above.
        assert!(!close.enabled, "demo close disabled: {}", close.hint);
        assert_eq!(hover_close[(close.x, close.y)].symbol(), "\u{00d7}");
        assert_eq!(hover_close[(close.x, close.y)].fg,
                   color(&cfg.palette.dim), "disabled dim on hover");
        assert_ne!(rest[(close.x, close.y)].fg,
                   status_style(StatusKind::Error, &cfg).fg.unwrap(),
                   "close not red at rest");
        // Max/zoom view (refs #486): no tab bar, pane
        // header is row 0, close x flush at the right
        // edge must actually stamp (hover target alone
        // is not enough — the icon has to be visible).
        let mut zterm = Terminal::new(
            ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let mut zhit = Vec::new();
        let mut zapp = App::default();
        zapp.focus_pane = FocusPane::Pane;
        zapp.zoom = Some(FocusPane::Pane);
        let zlayout = LayoutState::from_cfg(&cfg);
        zterm.draw(|f| {
            draw(f, &snap, &watcher, &mut zhit, None, &zapp,
                 "events: demo", &cfg, None, &zlayout,
                 &mut overlay::OverlayStack::default(), None,
                 &mod_graphics::FrameImages::default(),
                 ratatui_shell::FALLBACK_CELL_PX);
        }).unwrap();
        let zbuf = zterm.backend().buffer().clone();
        assert_eq!(zbuf[(99, 0)].symbol(), "\u{00d7}",
            "zoom close x stamped flush top-right:\n{}",
            text(&zbuf));
    }

    #[test]
    fn merged_top_row_487() {
        // Single/stack: header row reclaimed, icons in
        // the tab row in fixed slots, main unmoved,
        // close-pane × clear of tab close ×. Split:
        // per-pane headers stay. 60 cols: all five fit.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.focus_pane = FocusPane::Pane;
        for width in [60u16, 80, 100, 123] {
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let geo = pane_geometry(frame, &cfg, &layout);
            assert!(merged_top_row(&geo, &cfg, &app, &snap), "{width} merged");
            let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
            // Flag is beside the active tab label now
            // (refs #631), not a cluster slot.
            assert!(targets.iter().any(|t| {
                t.kind == ChromeKind::FlagTab(app.active_tab)
                    && t.label == "pin pane as tab"
            }), "{width} tab flag: {targets:?}");
            assert!(!targets.iter().any(|t| matches!(t.kind, ChromeKind::PinPane(_))));
            let kinds = [
                ChromeKind::StackPane(0),
                ChromeKind::SplitBeside(0),
                ChromeKind::SplitBelow(0),
                ChromeKind::ZoomPane(0),
                ChromeKind::ClosePane(0),
            ];
            let xs: Vec<u16> = kinds
                .iter()
                .map(|k| {
                    let t = targets.iter().find(|t| t.kind == *k)
                        .unwrap_or_else(|| panic!("{width} missing {k:?}"));
                    assert_eq!(t.y, 0, "{width} {k:?} in tab row");
                    t.x
                })
                .collect();
            assert!(
                xs.windows(2).all(|w| w[1] == w[0] + 2),
                "{width} fixed slots: {xs:?}"
            );
            // Main identity (refs #627) immediately left
            // of the fixed cluster, one clear cell; its
            // t-id is the copy target, no standalone
            // center id. Icons fixed at the right edge.
            let regions = tab_regions_snap(
                width, &app, tab_bar_right_len(&snap, &cfg),
                Some(&snap), merged_cluster_x(&geo, &cfg, &app, &snap), true,
                cfg.icons,
            );
            let main = regions.iter().find(|(_, _, i)| is_main_tab(&app, *i)).unwrap();
            assert_eq!(main.1 + 1, xs[0], "{width} identity left of cluster: {regions:?} {xs:?}");
            assert_eq!(
                xs[4] as usize,
                width as usize - tab_bar_right_len(&snap, &cfg) - 2,
                "{width} close-pane x fixed beside marker"
            );
            let pid = targets.iter()
                .find(|t| t.kind == ChromeKind::CopyPaneId(0))
                .unwrap_or_else(|| panic!("{width} missing copy pane-id"));
            assert_eq!(pid.y, 0, "{width} pane-id in tab row");
            assert_eq!(pid.glyph, "");
            assert_eq!(pid.x, main.0 + 2, "{width} t-id after flag in identity");
            assert_eq!(pid.label, "copy local\u{b7}t1");
            assert_eq!(pid.hint, "click copies");
            // Interior gains the header row. Compare in
            // the same strip geometry selected_pane_inner
            // uses (demo snapshot reserves a needs-you row).
            let geo_strips = pane_geometry_strips(
                frame, &cfg, &layout,
                strip_lines(&snap, &app, &cfg).len() as u16,
            );
            let inner = selected_pane_inner(frame, &cfg, &layout, &app, &snap).unwrap();
            assert_eq!(inner.y, geo_strips.pane_area.y, "{width} content at top");
            assert_eq!(inner.height, geo_strips.pane_area.height, "{width} +1 row");
            // Sidebar tree starts at the top too.
            assert_eq!(
                sidebar_inner_height(&geo_strips, &app),
                geo_strips.sidebar.height as usize
            );
        }
        // Stack 2 panes: expanded header gone, collapsed
        // strip stays, icons act on the expanded pane.
        let mut stack = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        stack.stack = true;
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert!(merged_top_row(&geo, &cfg, &stack, &snap), "stack merged");
        let geo_strips = pane_geometry_strips(
            frame, &cfg, &layout,
            strip_rows_len(&snap, &stack, &cfg),
        );
        let sl = stack_layout(&stack, &snap, geo_strips.output.unwrap()).unwrap();
        assert_eq!(sl.titles.len(), 1, "collapsed strip stays");
        let inner = selected_pane_inner(frame, &cfg, &layout, &stack, &snap).unwrap();
        assert_eq!(inner.y, sl.expanded.1.y, "expanded content at its top");
        assert_eq!(inner.height, sl.expanded.1.height, "expanded +1 row");
        let targets = chrome_targets(frame, &cfg, &stack, &snap, &layout);
        assert!(targets.iter().any(|t| {
            t.kind == ChromeKind::ClosePane(1) && t.y == 0
        }), "stack icons act on expanded pane");
        let pid = targets.iter()
            .find(|t| t.kind == ChromeKind::CopyPaneId(1))
            .expect("stack copy pane-id");
        assert_eq!((pid.y, pid.glyph.as_str()), (0, ""));
        assert_eq!(pid.label, "copy local\u{b7}t2");
        // Split view: headers stay, icons on pane rows.
        let split = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        assert!(!merged_top_row(&geo, &cfg, &split, &snap), "split not merged");
        let targets = chrome_targets(frame, &cfg, &split, &snap, &layout);
        assert!(targets.iter().any(|t| {
            t.kind == ChromeKind::ClosePane(1) && t.y == 1
        }), "split header icons stay");
        // Zoom / hidden tab bar keep the header.
        let mut zoomed = App::default();
        zoomed.focus_pane = FocusPane::Pane;
        zoomed.zoom = Some(FocusPane::Pane);
        assert!(!merged_top_row(&geo, &cfg, &zoomed, &snap), "zoom keeps header");
        let no_bar = config::Config { show_tab_bar: false, ..cfg.clone() };
        let geo2 = pane_geometry(frame, &no_bar, &layout);
        assert!(!merged_top_row(&geo2, &no_bar, &app, &snap), "no tab bar keeps header");
    }

    #[test]
    fn main_identity_627() {
        // Full `t81·local·shell` left of fixed icons,
        // focused or unfocused; no folded `ls`, no
        // standalone center id, pins unchanged.
        let mut shell = entry("t81 shell", "t81");
        shell.cwd = Some("/work/alpha".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![shell], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        // Same label text/width across focus.
        let mut app = App::default();
        app.focus_pane = FocusPane::Sidebar;
        let unfocused = tab_labels_snap(&app, Some(&snap), cfg.icons);
        app.focus_pane = FocusPane::Pane;
        let focused = tab_labels_snap(&app, Some(&snap), cfg.icons);
        assert_eq!(unfocused, focused);
        assert_eq!(unfocused[0], "\u{2691} t81\u{b7}local\u{b7}shell");
        // Icons fixed at 60/80/100; identity ends one
        // clear cell left of the cluster; copy target
        // is the t-id and wins the hit-test there.
        for width in [60u16, 80, 100] {
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let geo = pane_geometry(frame, &cfg, &layout);
            let cx = merged_cluster_x(&geo, &cfg, &app, &snap).unwrap();
            assert_eq!(cx, width as usize - 2 - 1 - MERGED_CLUSTER_W);
            let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
            let close = targets.iter()
                .find(|t| t.kind == ChromeKind::ClosePane(0)).unwrap();
            assert_eq!(close.x as usize, width as usize - 4);
            let copies: Vec<_> = targets.iter()
                .filter(|t| matches!(t.kind, ChromeKind::CopyPaneId(_)))
                .collect();
            assert_eq!(copies.len(), 1, "{width} one copy id, no center standalone");
            assert_eq!(copies[0].label, "copy local\u{b7}t81");
            assert_eq!(
                chrome_at(frame, &cfg, &app, &snap, &layout, copies[0].x, 0)
                    .unwrap().kind,
                ChromeKind::CopyPaneId(0),
                "{width} t-id click copies, not tab switch"
            );
            let regions = tab_regions_snap(
                width, &app, tab_bar_right_len(&snap, &cfg),
                Some(&snap), Some(cx), true, cfg.icons,
            );
            assert_eq!(regions[0].1 as usize + 1, cx, "{width} identity left of icons");
            assert!(regions[0].1 <= width, "{width} no overflow");
        }
        // Long host/pane: grows left, icons unmoved,
        // pane ellipsizes first (t-id + host whole).
        assert_eq!(
            main_identity_label("t81", "local", "a-very-long-pane-name-here", ""),
            "t81\u{b7}local\u{b7}a-very-long-pane-\u{2026}"
        );
        let long = main_identity_label(
            "t81", "a-very-long-host-name-here", "shell", "");
        assert!(long.starts_with("t81\u{b7}a-very-long-host"), "{long}");
        assert!(display_width(&long) <= 28, "{long}");
        // Narrow with a pin: pin stays folded `1lc`,
        // identity still full at 60, no overlap.
        let cfg_pin = config::Config {
            pinned_tabs: vec![config::PinnedTab {
                machine: "local".into(), space: "alpha".into(),
                address: "t81".into(), name: "claude".into(),
            }],
            ..Default::default()
        };
        let mut app = App::default();
        app.restore_pins(&cfg_pin);
        // Main active after restore; identity from the
        // selected pane, pin folded unchanged.
        let labels = tab_labels_snap(&app, Some(&snap), cfg.icons);
        assert_eq!(labels[0], "1lc", "{labels:?}");
        assert!(labels[1].contains("t81\u{b7}local\u{b7}shell"), "{labels:?}");
        let frame = ratatui::layout::Rect::new(0, 0, 60, 24);
        let geo = pane_geometry(frame, &cfg, &layout);
        let cx = merged_cluster_x(&geo, &cfg, &app, &snap).unwrap();
        let regions = tab_regions_snap(
            60, &app, tab_bar_right_len(&snap, &cfg),
            Some(&snap), Some(cx), true, cfg.icons,
        );
        assert!(regions[0].1 < regions[1].0, "pin clear of identity: {regions:?}");
        assert_eq!(regions[1].1 as usize + 1, cx);
    }

    #[test]
    fn mod_badge_sanitize_display_kind() {
        // #355 validation: control/newline stripped, cap 4
        // cells width-aware, empty = clear, never crash.
        assert_eq!(sanitize_badge("!").as_deref(), Some("!"));
        assert_eq!(sanitize_badge(" 3 ").as_deref(), Some("3"));
        assert_eq!(sanitize_badge("").as_deref(), None);
        assert_eq!(sanitize_badge("   ").as_deref(), None);
        assert_eq!(sanitize_badge("\n\r\t\u{7}").as_deref(), None);
        assert_eq!(sanitize_badge("a\nb").as_deref(), Some("ab"));
        assert_eq!(sanitize_badge("abcdef").as_deref(), Some("abcd"));
        // CJK double-width: two chars fill the 4-cell cap.
        assert_eq!(sanitize_badge("你好世界").as_deref(), Some("你好"));
        assert_eq!(sanitize_badge("a你b").as_deref(), Some("a你b"));
        // A wide char that would overflow is dropped, not
        // split: "abc" + wide = 5 cells, wide dropped.
        assert_eq!(sanitize_badge("abc你").as_deref(), Some("abc"));
        // Ascii mapping: known glyphs map, arbitrary passes.
        use config::IconSet::{Ascii, Unicode};
        assert_eq!(badge_display("●", Ascii), "*");
        assert_eq!(badge_display("○", Ascii), "o");
        assert_eq!(badge_display("✓", Ascii), "+");
        assert_eq!(badge_display("×", Ascii), "x");
        assert_eq!(badge_display("⇅", Ascii), "v");
        assert_eq!(badge_display("●3", Ascii), "*3");
        assert_eq!(badge_display("你好", Ascii), "你好");
        assert_eq!(badge_display("●", Unicode), "●");
        // Semantic kinds; counts/letters get pill styling.
        assert_eq!(badge_kind("!"), Some(StatusKind::Blocked));
        assert_eq!(badge_kind("×"), Some(StatusKind::Error));
        assert_eq!(badge_kind("●"), Some(StatusKind::Live));
        assert_eq!(badge_kind("✓"), Some(StatusKind::Done));
        assert_eq!(badge_kind("○"), Some(StatusKind::Idle));
        assert_eq!(badge_kind("3"), None);
        assert_eq!(badge_kind("●3"), None);
        let cfg = config::Config::default();
        assert_eq!(badge_style("!", &cfg).fg,
                   status_style(StatusKind::Blocked, &cfg).fg);
        assert_eq!(badge_style("3", &cfg).bg,
                   Some(color(&cfg.palette.accent)));
    }

    #[test]
    fn mod_badge_slot_targets_and_owner() {
        // #355: slot left of the cluster at 60/80/100,
        // compact keeps it, off = visible but no target,
        // hover names mod + badge + hotkey, menu row is
        // the keyboard route, owner lifecycle clears.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let badge = ModBadge {
            text: "!".into(),
            owner: BadgeOwner::Dock,
            mod_name: "example-badge".into(),
            hotkey: Some("Ctrl+B .".into()),
        };
        let app = App { badge: Some(badge.clone()), ..Default::default() };
        for width in [60u16, 80, 100] {
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
            let t = targets.iter()
                .find(|t| t.kind == ChromeKind::ModBadge)
                .unwrap_or_else(|| panic!("{width}: badge target"));
            let cm = targets.iter()
                .find(|t| t.kind == ChromeKind::Cm).unwrap();
            let menu = targets.iter()
                .filter(|t| t.kind == ChromeKind::Menu)
                .max_by_key(|t| t.x).unwrap();
            assert!(t.x + t.w < menu.x, "{width}: badge left of cluster");
            assert_eq!(cm.x + cm.w, width, "{width}: CM flush right");
            assert_eq!(t.glyph, "!");
            assert_eq!(t.label, "example-badge badge !");
            assert!(t.hint.contains("click opens")
                    && t.hint.contains("Ctrl+B ."), "{width}: {}", t.hint);
            assert_eq!(
                chrome_at(frame, &cfg, &app, &snap, &layout, t.x, t.y)
                    .unwrap().kind,
                ChromeKind::ModBadge,
                "{width}: hit test"
            );
            // Reserve grows by badge + gap; segments yield.
            let plain = App::default();
            assert_eq!(
                status_chrome_reserve(&cfg, &app, &snap, &layout, width),
                status_chrome_reserve(&cfg, &plain, &snap, &layout, width) + 2,
                "{width}: reserve"
            );
        }
        // Compact config at 100 keeps the badge.
        let compact = config::Config {
            click_bar: config::ClickBar::Compact, ..cfg.clone()
        };
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        assert!(chrome_targets(frame, &compact, &app, &snap, &layout)
            .iter().any(|t| t.kind == ChromeKind::ModBadge));
        // Off: no targets at all, but the slot still
        // renders (layout exists) left of CM.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        assert!(chrome_targets(frame, &off, &app, &snap, &layout).is_empty());
        let (x, cells, display) = badge_layout(&off, &app, &snap, &layout, 100).unwrap();
        assert_eq!((cells, display.as_str()), (1, "!"));
        assert_eq!(x, 100 - 3 - 1 - 1, "off: badge left of CM");
        // Too narrow: no slot (menu row still names it).
        assert!(badge_layout(&cfg, &app, &snap, &layout, 19).is_none());
        // Menu row: keyboard route, names mod + badge.
        let items = menu_items(&cfg, &app, &snap, &layout);
        let row = items.iter()
            .find(|(_, _, k, _)| *k == ChromeKind::ModBadge)
            .expect("badge menu row");
        assert!(row.0.contains("example-badge") && row.0.contains('!'),
                "{}", row.0);
        assert!(row.3, "badge row enabled");
        // No badge: no row, no target.
        let plain = App::default();
        assert!(!menu_items(&cfg, &plain, &snap, &layout)
            .iter().any(|(_, _, k, _)| *k == ChromeKind::ModBadge));
        // Owner lifecycle: dock close/switch/error clears;
        // another overlay closing does not.
        assert!(badge_owner_alive(&badge, false,
                Some("example-badge"), false, &[]));
        assert!(!badge_owner_alive(&badge, true,
                Some("example-badge"), false, &[]), "dock closed");
        assert!(!badge_owner_alive(&badge, false,
                Some("other-mod"), false, &[]), "dock switched");
        assert!(!badge_owner_alive(&badge, false,
                Some("example-badge"), true, &[]), "owner error");
        let overlay_badge = ModBadge {
            owner: BadgeOwner::Overlay("overlay-1".into()),
            ..badge.clone()
        };
        assert!(badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), false),
                  ("overlay-2".into(), false)]));
        assert!(badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), false)]),
            "other overlay closing keeps badge");
        assert!(!badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-2".into(), false)]), "owner overlay closed");
        assert!(!badge_owner_alive(&overlay_badge, true, None, false,
                &[("overlay-1".into(), true)]), "owner overlay error");
        // Click decision: focus dock / raise overlay /
        // honest feedback for place=none and gone owner.
        assert_eq!(badge_click(&badge, false, true, false, "Ctrl+B"),
                   BadgeClick::FocusDock);
        assert_eq!(badge_click(&overlay_badge, true, false, true, "Ctrl+B"),
                   BadgeClick::RaiseOverlay("overlay-1".into()));
        assert!(matches!(
            badge_click(&badge, false, false, false, "Ctrl+B"),
            BadgeClick::Feedback(m) if m.contains("place none")));
        assert!(matches!(
            badge_click(&badge, true, false, false, "Ctrl+B"),
            BadgeClick::Feedback(m) if m.contains("mod closed")));
        // Hotkey pretty-print names the configured prefix.
        assert_eq!(pretty_mod_hotkey("prefix+.", &cfg), "Ctrl+B .");
        assert_eq!(pretty_mod_hotkey("ctrl+.", &cfg), "ctrl+.");
    }

    fn pinned_cfg() -> config::Config {
        let mk = |name: &str, icon: &str, ascii: &str| config::PinnedMod {
            name: name.into(),
            mod_ref: name.into(),
            path: None,
            icon: Some(icon.into()),
            ascii: Some(ascii.into()),
            label: Some(name.into()),
            show: true,
        };
        config::Config {
            pinned_mods: vec![mk("clock", "C", "clk"), mk("files", "F", "fil")],
            ..Default::default()
        }
    }

    #[test]
    fn pinned_layout_widths_ascii_and_overflow() {
        // Refs #557: buttons left of the menu cluster at
        // 60/80/100, icon+badge, ascii labels, +N overflow
        // naming the rest, click_bar=off still laid out.
        let cfg = pinned_cfg();
        let mut app = App::default();
        app.pinned_active = Some("clock".into());
        app.pinned_visible = false;
        app.pinned_badges.insert("clock".into(), "3".into());
        app.pinned_badges.insert("files".into(), "!2".into());
        for width in [60u16, 80, 100] {
            let buttons = pinned_layout(&cfg, &app, width);
            assert_eq!(buttons.len(), 2, "{width}: {buttons:?}");
            assert_eq!(buttons[0].text, "C3");
            assert_eq!(buttons[1].text, "!".replace('!', "F") + "!2");
            let last = buttons.last().unwrap();
            assert!(
                last.x + last.cells < width as usize - 3,
                "{width}: left of cluster/CM"
            );
            assert!(buttons[0].x >= 14, "{width}: pill room");
        }
        let ascii = config::Config {
            icons: config::IconSet::Ascii,
            ..cfg.clone()
        };
        let buttons = pinned_layout(&ascii, &app, 80);
        assert_eq!(buttons[0].text, "clk3");
        assert_eq!(buttons[1].text, "fil!2");
        // Clear badge = icon only; error = warning suffix.
        app.pinned_badges.remove("clock");
        assert_eq!(pinned_layout(&cfg, &app, 80)[0].text, "C");
        app.pinned_errors.insert("clock".into(), "not found".into());
        assert_eq!(pinned_layout(&cfg, &app, 80)[0].text, "C!");
        assert!(pinned_warning(&app, &cfg.pinned_mods[0]));
        app.pinned_errors.clear();
        // Over-cap entries collapse into +N, named.
        let mut cfg2 = cfg.clone();
        cfg2.pinned_overflow = vec!["extra-one".into()];
        let buttons = pinned_layout(&cfg2, &app, 80);
        assert_eq!(buttons.last().unwrap().text, "+1");
        assert_eq!(
            pinned_overflow_names(&cfg2, &app, 80),
            ["extra-one".to_string()]
        );
        // click_bar=off: buttons render (layout exists),
        // no chrome targets.
        let off = config::Config {
            click_bar: config::ClickBar::Off,
            ..cfg.clone()
        };
        assert_eq!(pinned_layout(&off, &app, 80).len(), 2);
        let snap = hc::demo_snapshot("demo");
        let layout = LayoutState::from_cfg(&off);
        assert!(chrome_targets(
            ratatui::layout::Rect::new(0, 0, 80, 24),
            &off,
            &app,
            &snap,
            &layout
        )
        .is_empty());
        // Menu rows name every pinned mod + overflow.
        let items = menu_items(&cfg2, &app, &snap, &layout);
        assert!(items
            .iter()
            .any(|(l, _, k, _)| { l.contains("pinned: clock") && *k == ChromeKind::PinnedMod(0) }));
        assert!(items.iter().any(|(l, _, k, e)| {
            l.contains("extra-one") && *k == ChromeKind::PinnedOverflow && !e
        }));
        // Hint: first pinned names the actual shortcut.
        assert!(pinned_hint(&cfg, &app, 0).contains("m toggles"));
        assert!(pinned_hint(&cfg, &app, 0).contains("hidden"));
    }

    #[test]
    fn pinned_badge_retention_and_routing() {
        // Refs #557: pinned setBadge lands on its button
        // and survives hide/switch/off (only its own clear
        // removes it); non-pinned keeps the single slot.
        let cfg = pinned_cfg();
        let mut app = App::default();
        apply_set_badge(
            &mut app,
            &cfg,
            BadgeOwner::Dock,
            "clock".into(),
            None,
            Some("3"),
        );
        apply_set_badge(
            &mut app,
            &cfg,
            BadgeOwner::Dock,
            "files".into(),
            None,
            Some("!2"),
        );
        assert_eq!(app.pinned_badges.get("clock").unwrap(), "3");
        assert_eq!(app.pinned_badges.get("files").unwrap(), "!2");
        assert!(app.badge.is_none());
        // Non-pinned badge + clear never touches pinned.
        apply_set_badge(
            &mut app,
            &cfg,
            BadgeOwner::Dock,
            "other".into(),
            None,
            Some("●"),
        );
        assert_eq!(app.badge.as_ref().unwrap().mod_name, "other");
        apply_set_badge(&mut app, &cfg, BadgeOwner::Dock, "other".into(), None, None);
        assert!(app.badge.is_none());
        assert_eq!(app.pinned_badges.len(), 2);
        // Own clear (empty / ○) = icon only for that one.
        apply_set_badge(
            &mut app,
            &cfg,
            BadgeOwner::Dock,
            "clock".into(),
            None,
            Some("○"),
        );
        assert!(!app.pinned_badges.contains_key("clock"));
        assert_eq!(app.pinned_badges.get("files").unwrap(), "!2");
        // Seed: first-run first shown; remembered off;
        // remembered hidden.
        let mut app = App::default();
        app.seed_pinned(&cfg, false);
        assert_eq!(app.pinned_active.as_deref(), Some("clock"));
        assert!(app.pinned_visible);
        let off = config::Config {
            pinned_state: Some(config::PinnedModState {
                active: None,
                visible: false,
            }),
            ..cfg.clone()
        };
        app.seed_pinned(&off, false);
        assert_eq!(app.pinned_active, None);
        let hidden = config::Config {
            pinned_state: Some(config::PinnedModState {
                active: Some("files".into()),
                visible: false,
            }),
            ..cfg.clone()
        };
        app.seed_pinned(&hidden, false);
        assert_eq!(app.pinned_active.as_deref(), Some("files"));
        assert!(!app.pinned_visible);
    }

    #[test]
    fn dir_mod_badge_winner_layout_and_menu_576() {
        // Refs #576: focused pane dir/subdir -> one badge
        // (longest wins, others menu rows), background cd
        // and remote panes never badge, shown dock / pinned
        // winner suppresses the badge, missing warns,
        // 60/80/100 + ascii honest, hover names dir + key.
        let mk = |dir: &str, name: &str, icon: &str, ascii: &str| {
            config::DirMod {
                dir: dir.into(),
                dir_path: std::path::PathBuf::from(dir),
                name: name.into(),
                mod_ref: name.into(),
                path: Some(std::env::current_exe().unwrap()),
                icon: Some(icon.into()),
                ascii: Some(ascii.into()),
                label: Some(name.into()),
            }
        };
        let cfg = config::Config {
            dir_mods: vec![
                mk("/work", "files", "F", "fil"),
                mk("/work/chip", "causal", "G", "cau"),
                mk("/elsewhere", "clock", "C", "clk"),
            ],
            ..Default::default()
        };
        let layout = LayoutState::from_cfg(&cfg);
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals[0].root_cwd = Some("/work/chip/src".into());
        snap.terminals[0].cwd = Some("/work/chip/src".into());
        snap.terminals[1].root_cwd = Some("/elsewhere".into());
        let mut app = App::default();
        app.selected = 0;
        // Longest wins; both matches named, winner first.
        assert_eq!(dir_mod_matches(&cfg, &app, &snap), vec![1, 0]);
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &layout), Some(1));
        for width in [60u16, 80, 100] {
            let (x, cells, text) =
                dir_badge_layout(&cfg, &app, &snap, &layout, width)
                    .unwrap_or_else(|| panic!("{width}: dir badge"));
            assert_eq!(text, "G", "{width}");
            assert!(x + cells < width as usize, "{width}: left of cluster");
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let t = chrome_targets(frame, &cfg, &app, &snap, &layout)
                .into_iter()
                .find(|t| t.kind == ChromeKind::DirMod(1))
                .unwrap_or_else(|| panic!("{width}: dir target"));
            assert_eq!(t.glyph, "G");
            assert!(t.label.contains("causal"), "{}", t.label);
            assert!(t.hint.contains("/work/chip")
                && t.hint.contains("d opens"), "{}", t.hint);
            assert_eq!(
                chrome_at(frame, &cfg, &app, &snap, &layout, t.x, t.y)
                    .unwrap().kind,
                ChromeKind::DirMod(1),
                "{width}: hit test"
            );
        }
        // Menu rows name winner + the other match.
        let items = menu_items(&cfg, &app, &snap, &layout);
        let rows: Vec<_> = items.iter()
            .filter(|(_, _, k, _)| matches!(k, ChromeKind::DirMod(_)))
            .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].0.contains("causal") && rows[1].0.contains("files"));
        // Ascii label.
        let ascii = config::Config {
            icons: config::IconSet::Ascii, ..cfg.clone()
        };
        assert_eq!(
            dir_badge_layout(&ascii, &app, &snap, &layout, 80)
                .unwrap().2,
            "cau"
        );
        // Background pane in a dir does not badge: focus
        // a pane outside every configured dir.
        snap.terminals[0].root_cwd = Some("/tmp".into());
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &layout), None);
        assert!(menu_items(&cfg, &app, &snap, &layout).iter()
            .all(|(_, _, k, _)| !matches!(k, ChromeKind::DirMod(_))));
        // Focus switch into the dir counts as entering.
        app.selected = 1;
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &layout), Some(2));
        // Remote pane: local dirs never match a remote cwd.
        snap.terminals[1].machine = Some("box".into());
        snap.terminals[1].address = "box/t2".into();
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &layout), None);
        snap.terminals[1].machine = None;
        snap.terminals[1].address = "t2".into();
        // Shown dock with the winner: badge gone (closing
        // it in-dir brings it back — same derivation).
        let mut shown = LayoutState::from_cfg(&cfg);
        shown.mod_dock = ModDock::Right;
        shown.mod_name = Some("clock".into());
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &shown), None);
        assert_eq!(dir_badge_winner(&cfg, &app, &snap, &layout), Some(2));
        // Pinned winner: permanent button is the door.
        let pinned = config::Config {
            pinned_mods: vec![config::PinnedMod {
                name: "clock".into(),
                mod_ref: "clock".into(),
                path: None,
                icon: Some("C".into()),
                ascii: Some("clk".into()),
                label: Some("clock".into()),
                show: true,
            }],
            ..cfg.clone()
        };
        assert_eq!(dir_badge_winner(&pinned, &app, &snap, &layout), None);
        // Missing mod: badge warns with !, hint says so.
        let mut missing = cfg.clone();
        missing.dir_mods[2].path = None;
        assert_eq!(
            dir_badge_layout(&missing, &app, &snap, &layout, 80)
                .unwrap().2,
            "C!"
        );
        assert!(dir_hint(&missing, 2).contains("not found"));
        // click_bar=off: no target, layout still renders.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        assert!(chrome_targets(frame, &off, &app, &snap, &layout).is_empty());
        assert!(dir_badge_layout(&off, &app, &snap, &layout, 100).is_some());
    }

    #[test]
    fn project_mod_badge_door_menu_and_trust_582() {
        // Refs #582: subdir inherits the project badge
        // (lock while untrusted), settings dir_mods wins
        // the badge but project stays in the menu, denied
        // is quiet with a revoke row, remote never badges,
        // trust prompt buttons are the only chrome.
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-project582-main-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let project = base.join("work/app");
        let rtui = base.join("rtui");
        for (path, text) in [
            (
                project.join(".herdr-mods/wave/mod.json"),
                r#"{"place":"right","icon":"W","ascii":"wav","label":"Wave"}"#,
            ),
            (
                project.join(".herdr-mods/wave/mod.js"),
                "export default v_flex([])",
            ),
            (
                project.join(".herdr-mods/alpha/mod.js"),
                "export default v_flex([])",
            ),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(project.join("src")).unwrap();
        let cfg = config::Config {
            rtui_home: rtui.clone(),
            ..Default::default()
        };
        let layout = LayoutState::from_cfg(&cfg);
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals[0].root_cwd =
            Some(project.join("src").display().to_string());
        snap.terminals[0].cwd = snap.terminals[0].root_cwd.clone();
        let mut app = App::default();
        app.selected = 0;
        // First by name (alpha) badges, lock marker shown.
        assert_eq!(
            badge_door(&cfg, &app, &snap, &layout),
            Some(BadgeDoor::Project(0))
        );
        for width in [60u16, 80, 100] {
            let (_, _, text, door) =
                door_layout(&cfg, &app, &snap, &layout, width).unwrap();
            assert_eq!(door, BadgeDoor::Project(0), "{width}");
            assert!(text.contains('\u{1f512}'), "{width}: {text}");
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let t = chrome_targets(frame, &cfg, &app, &snap, &layout)
                .into_iter()
                .find(|t| t.kind == ChromeKind::ProjectMod(0))
                .unwrap_or_else(|| panic!("{width}: project target"));
            assert!(t.label.contains("alpha"), "{}", t.label);
            assert!(t.hint.contains("untrusted"), "{}", t.hint);
        }
        let ascii = config::Config {
            icons: config::IconSet::Ascii,
            ..cfg.clone()
        };
        let (_, _, text, _) =
            door_layout(&ascii, &app, &snap, &layout, 80).unwrap();
        assert!(text.ends_with('L'), "ascii lock: {text}");
        // Menu names both project mods, no revoke yet.
        let items = menu_items(&cfg, &app, &snap, &layout);
        let rows: Vec<_> = items
            .iter()
            .filter(|(_, _, k, _)| {
                matches!(
                    k,
                    ChromeKind::ProjectMod(_) | ChromeKind::ProjectRevoke(_)
                )
            })
            .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].0.contains("alpha") && rows[1].0.contains("Wave"));
        // Settings dir_mods wins the badge; project rows stay.
        let mut settings = cfg.clone();
        settings.dir_mods = vec![config::DirMod {
            dir: project.display().to_string(),
            dir_path: std::fs::canonicalize(&project).unwrap(),
            name: "files".into(),
            mod_ref: "files".into(),
            path: Some(std::env::current_exe().unwrap()),
            icon: Some("F".into()),
            ascii: Some("fil".into()),
            label: Some("files".into()),
        }];
        assert_eq!(
            badge_door(&settings, &app, &snap, &layout),
            Some(BadgeDoor::Dir(0))
        );
        assert!(menu_items(&settings, &app, &snap, &layout)
            .iter()
            .any(|(label, _, k, _)| {
                label.contains("project mod:")
                    && matches!(k, ChromeKind::ProjectMod(_))
            }));
        // Denied alpha: badge stays (quiet), revoke row appears.
        let found = project_mods_here(&cfg, &app, &snap);
        let alpha = &found.mods[0];
        config::record_project_trust(
            &rtui,
            &alpha.project_dir,
            &alpha.name,
            alpha.hash.as_deref().unwrap(),
            false,
        )
        .unwrap();
        *app.project_cache.borrow_mut() = None;
        assert_eq!(
            badge_door(&cfg, &app, &snap, &layout),
            Some(BadgeDoor::Project(0))
        );
        assert!(menu_items(&cfg, &app, &snap, &layout).iter().any(
            |(label, _, k, _)| {
                label.contains("revoke trust:")
                    && matches!(k, ChromeKind::ProjectRevoke(0))
            }
        ));
        // Remote pane never badges a local project.
        snap.terminals[0].machine = Some("box".into());
        snap.terminals[0].address = "box/t1".into();
        assert_eq!(badge_door(&cfg, &app, &snap, &layout), None);
        snap.terminals[0].machine = None;
        snap.terminals[0].address = "t1".into();
        // Trust prompt: only allow/deny chrome targets.
        app.trust_prompt =
            Some(project_mods_here(&cfg, &app, &snap).mods[1].clone());
        let frame = ratatui::layout::Rect::new(0, 0, 80, 24);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        assert_eq!(targets.len(), 2, "{targets:?}");
        assert_eq!(targets[0].kind, ChromeKind::TrustAllow);
        assert_eq!(targets[1].kind, ChromeKind::TrustDeny);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn project_mod_primary_badge_door_598() {
        // Refs #598: the primary mod badges over name
        // order at 60/80/100 + ascii, menu follows the
        // same order, settings dir_mods still wins, and
        // a denied primary keeps the door (no
        // fall-through to alpha).
        let base = std::env::temp_dir().join(format!(
            "herdr-rtui-project598-main-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let project = base.join("work/app");
        let rtui = base.join("rtui");
        for (path, text) in [
            (
                project.join(".herdr-mods/wave/mod.json"),
                r#"{"place":"right","icon":"W","ascii":"wav","label":"Wave","primary":true}"#,
            ),
            (
                project.join(".herdr-mods/wave/mod.js"),
                "export default v_flex([])",
            ),
            (
                project.join(".herdr-mods/alpha/mod.json"),
                r#"{"place":"right","icon":"A","ascii":"alp","label":"Alpha"}"#,
            ),
            (
                project.join(".herdr-mods/alpha/mod.js"),
                "export default v_flex([])",
            ),
        ] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let cfg = config::Config {
            rtui_home: rtui.clone(),
            ..Default::default()
        };
        let layout = LayoutState::from_cfg(&cfg);
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals[0].root_cwd =
            Some(project.display().to_string());
        snap.terminals[0].cwd = snap.terminals[0].root_cwd.clone();
        let mut app = App::default();
        app.selected = 0;
        for width in [60u16, 80, 100] {
            let (_, _, text, door) =
                door_layout(&cfg, &app, &snap, &layout, width).unwrap();
            assert_eq!(door, BadgeDoor::Project(0), "{width}");
            assert!(text.starts_with('W'), "{width}: {text}");
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let t = chrome_targets(frame, &cfg, &app, &snap, &layout)
                .into_iter()
                .find(|t| t.kind == ChromeKind::ProjectMod(0))
                .unwrap_or_else(|| panic!("{width}: primary target"));
            assert!(t.label.contains("Wave"), "{width}: {}", t.label);
        }
        let ascii = config::Config {
            icons: config::IconSet::Ascii,
            ..cfg.clone()
        };
        let (_, _, text, _) =
            door_layout(&ascii, &app, &snap, &layout, 80).unwrap();
        assert_eq!(text, "wavL", "ascii primary badge");
        // Menu order follows badge order: wave, then alpha.
        let rows: Vec<String> = menu_items(&cfg, &app, &snap, &layout)
            .into_iter()
            .filter(|(_, _, k, _)| {
                matches!(k, ChromeKind::ProjectMod(_))
            })
            .map(|(label, _, _, _)| label)
            .collect();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(rows[0].contains("Wave") && rows[1].contains("Alpha"),
                "{rows:?}");
        // Settings dir_mods still wins the badge.
        let mut settings = cfg.clone();
        settings.dir_mods = vec![config::DirMod {
            dir: project.display().to_string(),
            dir_path: std::fs::canonicalize(&project).unwrap(),
            name: "files".into(),
            mod_ref: "files".into(),
            path: Some(std::env::current_exe().unwrap()),
            icon: Some("F".into()),
            ascii: Some("fil".into()),
            label: Some("files".into()),
        }];
        assert_eq!(
            badge_door(&settings, &app, &snap, &layout),
            Some(BadgeDoor::Dir(0))
        );
        // Denied primary keeps the door; alpha never badges.
        let found = project_mods_here(&cfg, &app, &snap);
        let wave = &found.mods[0];
        assert_eq!(wave.name, "wave");
        config::record_project_trust(
            &rtui,
            &wave.project_dir,
            &wave.name,
            wave.hash.as_deref().unwrap(),
            false,
        )
        .unwrap();
        *app.project_cache.borrow_mut() = None;
        assert_eq!(
            badge_door(&cfg, &app, &snap, &layout),
            Some(BadgeDoor::Project(0))
        );
        let found = project_mods_here(&cfg, &app, &snap);
        assert_eq!(found.mods[0].name, "wave");
        assert_eq!(
            found.mods[0].trust,
            config::ProjectTrust::Denied
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn mod_badge_frame_widths_and_modes() {
        // #355 drawn frame: badge visible at 60/80/100 in
        // full/compact/off, ascii maps the glyph, CM and
        // cluster never shift, nothing overflows the bar.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-badge-frame-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#)
            .unwrap();
        let watcher =
            ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config, width: u16| -> String {
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(width, 24),
            )
            .unwrap();
            let mut hitboxes = Vec::new();
            let app = App {
                badge: Some(ModBadge {
                    text: "●".into(),
                    owner: BadgeOwner::Dock,
                    mod_name: "example-badge".into(),
                    hotkey: Some("Ctrl+B .".into()),
                }),
                ..Default::default()
            };
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                draw(f, &snap, &watcher, &mut hitboxes, None, &app,
                     "events: demo", cfg, None, &layout,
                     &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.width)
                .map(|x| buf[(x, buf.area.height - 1)].symbol())
                .collect()
        };
        let cfg = config::Config::default();
        // Badge left of the ≡/◀ touch cluster.
        for width in [80u16, 100] {
            let status = frame(&cfg, width);
            assert!(status.contains("●  ≡   ◀  CM"),
                    "{width} badge + touch cluster: {status}");
            assert_eq!(display_width(status.trim_end()), width as usize,
                       "{width} no overflow");
        }
        // Same cluster at 60.
        let status = frame(&cfg, 60);
        assert!(status.contains("●  ≡   ◀  CM"), "60 badge: {status}");
        assert_eq!(display_width(status.trim_end()), 60);
        // Compact config at 100: same compact cluster.
        let compact = config::Config {
            click_bar: config::ClickBar::Compact, ..cfg.clone()
        };
        assert!(frame(&compact, 100).contains("●  ≡   ◀  CM"),
                "compact cfg badge");
        // Off: badge visible as status, no cluster, CM last.
        let off = config::Config {
            click_bar: config::ClickBar::Off, ..cfg.clone()
        };
        let status = frame(&off, 100);
        assert!(status.trim_end().ends_with("● CM○"),
                "off badge visible: {status}");
        assert!(!status.contains('≡'), "off: no cluster: {status}");
        // Ascii: ● maps to *, cluster glyphs ascii too.
        let ascii = config::Config {
            icons: config::IconSet::Ascii, ..cfg.clone()
        };
        let status = frame(&ascii, 100);
        assert!(status.contains("*  =   <  CM"),
                "ascii badge: {status}");
        assert!(!status.contains('●'), "ascii no unicode badge");
        // Normal state earns no cells: no reload:0, and
        // demo source stays (reason) without events: demo.
        assert!(!status.contains("reload:0") && !status.contains('\u{21bb}'),
                "ascii reload 0 hidden: {status}");
        assert!(status.contains("demo data")
                    && !status.contains("events: demo"),
                "demo reason kept, events restatement dropped: {status}");
    }

    #[test]
    fn typing_target_always_visible_and_zoom_single_pane() {
        // Tree shows t2/t3; selecting t1 (sidebar/tab) must
        // not leave typing aimed at an invisible terminal:
        // visible_panes yields None so t1 renders alone,
        // tree kept. Zooming Pane also yields None (focused
        // terminal only, not the whole tree).
        let snap = hc::demo_snapshot("test");
        let area = ratatui::layout::Rect::new(0, 0, 97, 36);
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t2", SplitDir::Vertical, "t3")),
            ..Default::default()
        };
        let panes = visible_panes(&app, &snap, area, true).unwrap();
        assert_eq!(
            panes.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![1, 2]
        );
        app.selected = 0;
        assert_eq!(visible_panes(&app, &snap, area, true), None);
        assert!(app.split.is_some(), "tree kept for return");
        app.selected = 2;
        app.zoom = Some(FocusPane::Pane);
        assert_eq!(visible_panes(&app, &snap, area, true), None);
        app.zoom = Some(FocusPane::Sidebar);
        assert!(visible_panes(&app, &snap, area, true).is_some());
    }
    // Upstream layout tests imported/adapted from
    // herdrdev/herdr-app src/layout.rs @ 3b155aa (Apache-2.0,
    // same as rtui); mapping in docs/upstream-alignment.md.
    #[test]
    fn splits_reuse_a_same_axis_parent_and_wrap_otherwise() {
        // a -row-> b, b -row-> c: parent gains a third
        // child (no nesting); c -column-> d nests.
        let mut tree = PaneTree::leaf("a");
        assert!(tree.split("a", SplitDir::Vertical, "b"));
        assert!(tree.split("b", SplitDir::Vertical, "c"));
        match &tree {
            PaneTree::Row(children) => assert_eq!(children.len(), 3),
            other => panic!("expected row of 3, got {other:?}"),
        }
        assert!(tree.split("c", SplitDir::Horizontal, "d"));
        assert_eq!(tree.terminals(), vec!["a", "b", "c", "d"]);
        match &tree {
            PaneTree::Row(children) => {
                assert_eq!(children.len(), 3);
                assert!(matches!(&children[2].1, PaneTree::Column(c) if c.len() == 2));
                // Shares: a 1/2, b 1/4, column 1/4.
                assert!((children[0].0 - 0.5).abs() < 1e-6);
                assert!((children[1].0 - 0.25).abs() < 1e-6);
                assert!((children[2].0 - 0.25).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
        // No limit: keep splitting any pane, incl. a
        // non-focused target (click-ready API).
        assert!(tree.split("a", SplitDir::Horizontal, "e"));
        assert_eq!(tree.terminals(), vec!["a", "e", "b", "c", "d"]);
        assert!(!tree.split("a", SplitDir::Vertical, "e"), "duplicate refused");
        assert!(!tree.split("gone", SplitDir::Vertical, "f"));
    }
    #[test]
    fn closing_a_split_gives_its_share_back_to_the_pane_it_came_from() {
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Vertical, "c");
        // Close c: share returns to b (previous neighbor),
        // focus lands on b, a/b back to halves.
        assert_eq!(tree.remove("c").as_deref(), Some("b"));
        assert_eq!(tree.terminals(), vec!["a", "b"]);
        match &tree {
            PaneTree::Row(children) => {
                assert!((children[0].0 - 0.5).abs() < 1e-6);
                assert!((children[1].0 - 0.5).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
        // Close the first pane: share goes to the next.
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Vertical, "c");
        assert_eq!(tree.remove("a").as_deref(), Some("b"));
        match &tree {
            PaneTree::Row(children) => {
                assert!((children[0].0 - 0.75).abs() < 1e-6, "{children:?}");
                assert!((children[1].0 - 0.25).abs() < 1e-6);
            }
            other => panic!("expected row, got {other:?}"),
        }
    }
    #[test]
    fn removing_collapses_single_children_but_keeps_stacks_and_the_root() {
        // Adapted: the per-tab root may collapse to a
        // leaf (single pane).
        let mut tree = PaneTree::leaf("a");
        tree.split("a", SplitDir::Vertical, "b");
        tree.split("b", SplitDir::Horizontal, "c");
        // Close c: column collapses back to leaf b.
        assert_eq!(tree.remove("c").as_deref(), Some("b"));
        assert_eq!(
            tree,
            PaneTree::Row(vec![
                (0.5, PaneTree::leaf("a")),
                (0.5, PaneTree::leaf("b")),
            ])
        );
        // Close b: root collapses to leaf a.
        assert_eq!(tree.remove("b").as_deref(), Some("a"));
        assert_eq!(tree, PaneTree::leaf("a"));
        assert_eq!(tree.remove("a"), None, "only pane stays");
    }
    #[test]
    fn partial_stack_model_persistence_migration_723() {
        // Multi-stack tree: Stack[1-5] | Stack[6,7],
        // each with its own active pane.
        let mut tree = PaneTree::stack(
            vec!["t1".into(), "t2".into(), "t3".into(), "t4".into(), "t5".into()],
            "t5",
        )
        .unwrap();
        assert_eq!(tree.stack_state(), StackState::All);
        // Split beside the whole stack: stack intact.
        assert!(tree.split("t5", SplitDir::Vertical, "t6"));
        assert_eq!(tree.stack_state(), StackState::Partial);
        assert_eq!(tree.visible_terminals(), vec!["t5", "t6"]);
        // prefix+c focused on the plain pane: its slot
        // becomes a second stack, split stays.
        assert!(tree.stack_new("t6", "t7"));
        assert_eq!(tree.terminals(), vec!["t1", "t2", "t3", "t4", "t5", "t6", "t7"]);
        assert_eq!(tree.visible_terminals(), vec!["t5", "t7"]);
        assert_eq!(tree.stack_for("t6").unwrap().1, "t7");
        // prefix+c focused inside the left stack joins
        // that stack only.
        assert!(tree.stack_new("t5", "t8"));
        assert_eq!(tree.stack_for("t8").unwrap().0.len(), 6);
        assert_eq!(tree.stack_for("t6").unwrap().0.len(), 2);
        // JSON round-trip keeps stacks + actives exact;
        // malformed stacks reject.
        assert_eq!(PaneTree::from_json(&tree.to_json()).unwrap(), tree);
        for bad in [
            serde_json::json!({"stack": {"panes": ["t1"], "active": "t1"}}),
            serde_json::json!({"stack": {"panes": ["t1", "t1"], "active": "t1"}}),
            serde_json::json!({"stack": {"panes": ["t1", "t2"], "active": "t9"}}),
        ] {
            assert_eq!(PaneTree::from_json(&bad), None, "{bad}");
        }
        // Rects: one per visible pane; divider between
        // the two stack slots.
        let area = ratatui::layout::Rect::new(0, 0, 80, 24);
        let rects = tree.rects(area, true);
        assert_eq!(
            rects.iter().map(|(a, _)| a.as_str()).collect::<Vec<_>>(),
            vec!["t8", "t7"],
            "visible = each stack active only"
        );
        assert_eq!(tree.dividers(area, true).len(), 1);
        // Stack-all keeps the partial tree exact;
        // unstack restores it (weights included).
        let partial = tree.clone();
        let prev = tree.stack_all("t7").unwrap();
        assert_eq!(prev, partial);
        assert_eq!(tree.stack_state(), StackState::All);
        assert_eq!(tree.unstack(Some(&prev)), Some(UnstackKind::Exact));
        assert_eq!(tree, partial, "unstack restores multi-stack exact");
        // Born-stacked unstack: split column.
        let mut born = PaneTree::stack(vec!["a".into(), "b".into()], "b").unwrap();
        assert_eq!(born.unstack(None), Some(UnstackKind::Column));
        assert!(matches!(born, PaneTree::Column(c) if c.len() == 2));
        // Add/close while all-stacked: unstack reconciles
        // (prune closed, added below restored tree).
        let mut tree = partial.clone();
        let prev = tree.stack_all("t7").unwrap();
        assert!(tree.stack_new("t7", "t9"));
        assert_eq!(tree.remove("t1").as_deref(), Some("t9"));
        assert_eq!(tree.unstack(Some(&prev)), Some(UnstackKind::Reconciled));
        assert!(tree.contains("t9") && !tree.contains("t1"));
        assert_eq!(tree.stack_for("t6").unwrap().0, vec!["t6", "t7"]);
        // Close plain beside stack -> root Stack, flag syncs.
        let mut tab = TabState::new("x");
        tab.split = Some(PaneTree::Row(vec![
            (0.5, PaneTree::stack(vec!["t1".into(), "t2".into()], "t2").unwrap()),
            (0.5, PaneTree::leaf("t3")),
        ]));
        tab.split.as_mut().unwrap().remove("t3");
        tab.sync_stack_flag();
        assert!(tab.stack, "root stack after plain close");
        assert_eq!(tab.split.unwrap().stack_state(), StackState::All);
        // Close expanded stack pane: neighbour expands,
        // focus stays in stack. Close collapsed: active
        // keeps focus. Two-pane stack -> plain leaf slot.
        let mut tree = partial.clone();
        assert_eq!(tree.remove("t7").as_deref(), Some("t6"));
        assert_eq!(tree.visible_terminals(), vec!["t8", "t6"]);
        assert_eq!(tree.remove("t1").as_deref(), Some("t8"));
        assert_eq!(tree.stack_for("t8").unwrap().0.len(), 5);
        // Legacy migration: stacked flag + split tree ->
        // root Stack (active = selected), old tree kept;
        // split stays split; single keeps flag only.
        let legacy = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let (root, restore, stack) =
            migrate_stack_tree(Some(legacy.clone()), true, Some("t2"), None);
        assert!(stack);
        assert_eq!(
            root.unwrap(),
            PaneTree::Stack(vec!["t1".into(), "t2".into()], "t2".into())
        );
        assert_eq!(restore.unwrap(), legacy);
        let (same, none, stack) =
            migrate_stack_tree(Some(legacy.clone()), false, Some("t1"), None);
        assert_eq!(same.unwrap(), legacy);
        assert!(none.is_none() && !stack);
        let (none, _, stack) = migrate_stack_tree(None, true, Some("t1"), None);
        assert!(none.is_none() && stack, "born-stacked single pane");
    }
    #[test]
    fn four_pane_tree_visible_clickable_spatial_at_common_widths() {
        // Upstream shape row,row,column at 60/80/100/120
        // cols: all four panes render >= 8x4, click selects
        // each, spatial focus walks the nesting.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                entry("t1 shell", "t1"),
                entry("t2 shell", "t2"),
                entry("t3 shell", "t3"),
                entry("t4 shell", "t4"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Vertical, "t3");
        tree.split("t3", SplitDir::Horizontal, "t4");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        for width in [60u16, 80, 100, 120] {
            let geo = pane_geometry(
                ratatui::layout::Rect::new(0, 0, width, 24),
                &cfg,
                &layout,
            );
            let output = geo.output.unwrap();
            let app = App {
                selected: 0,
                focus_pane: FocusPane::Pane,
                split: Some(tree.clone()),
                ..Default::default()
            };
            let panes = visible_panes(&app, &snap, output, true)
                .unwrap_or_else(|| panic!("4 panes visible at {width} cols"));
            assert_eq!(panes.len(), 4, "{width} cols");
            for (_, rect) in &panes {
                assert!(
                    rect.width >= 8 && rect.height >= 4,
                    "{width} cols: {rect:?}"
                );
            }
            // Click each pane center selects that terminal.
            for (idx, rect) in &panes {
                assert_eq!(
                    split_click_index(
                        &geo,
                        &cfg,
                        &app,
                        &snap,
                        rect.x + rect.width / 2,
                        rect.y + rect.height / 2,
                    ),
                    Some(*idx),
                    "{width} cols click {idx}"
                );
            }
            // Spatial: t1 -l-> t2 -l-> t3 -j-> t4 -k-> t3,
            // t4 -h-> t2, t2 -h-> t1; t1 -h-> edge (sidebar).
            let neighbor = |selected: usize, dir: FocusDir| {
                let app = App {
                    selected,
                    focus_pane: FocusPane::Pane,
                    split: Some(tree.clone()),
                    ..Default::default()
                };
                pane_neighbor(&app, &snap, output, true, dir)
            };
            assert_eq!(neighbor(0, FocusDir::Right), Some(1), "{width}");
            assert_eq!(neighbor(1, FocusDir::Right), Some(2), "{width}");
            assert_eq!(neighbor(2, FocusDir::Down), Some(3), "{width}");
            assert_eq!(neighbor(3, FocusDir::Up), Some(2), "{width}");
            assert_eq!(neighbor(3, FocusDir::Left), Some(1), "{width}");
            assert_eq!(neighbor(1, FocusDir::Left), Some(0), "{width}");
            assert_eq!(neighbor(0, FocusDir::Left), None, "{width} edge");
            // Drawn frame: tab label reads main·4p and each
            // pane's own top border carries its terminal
            // title (not just the sidebar listing).
            let mod_path = std::env::temp_dir().join(format!(
                "herdr-rtui-split-tree-test-{width}-{}.js",
                std::process::id()
            ));
            std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#)
                .unwrap();
            let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
            let mut term = Terminal::new(ratatui::backend::TestBackend::new(width, 24))
                .unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(
                    f,
                    &snap,
                    &watcher,
                    &mut hitboxes,
                    None,
                    &app,
                    "events: live",
                    &cfg,
                    None,
                    &layout,
                    &mut overlay::OverlayStack::default(),
                    None,
                    &mod_graphics::FrameImages::default(),
                    ratatui_shell::FALLBACK_CELL_PX,
                );
            })
            .unwrap();
            let buf = term.backend().buffer();
            let top: String =
                (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect();
            assert!(top.contains("\u{b7}4p") && !top.contains("main"), "{width} tab bar: {top:?}");
            for (idx, rect) in &panes {
                let title: String = (rect.x..rect.x + rect.width)
                    .map(|x| buf[(x, rect.y)].symbol())
                    .collect();
                assert!(
                    title.contains(&format!("t{}", idx + 1)),
                    "{width} pane {idx} title {title:?}"
                );
            }
        }
    }
    #[test]
    fn attach_backoff_is_bounded() {
        // refs #464: retry a dead attach while selected,
        // capped so a refused attach is no storm.
        assert_eq!(attach_backoff(0), Duration::from_secs(1));
        assert_eq!(attach_backoff(1), Duration::from_secs(2));
        assert_eq!(attach_backoff(2), Duration::from_secs(5));
        assert_eq!(attach_backoff(3), Duration::from_secs(10));
        assert_eq!(attach_backoff(99), Duration::from_secs(10));
    }
    #[test]
    fn attach_inner_matches_tree_pane_rect() {
        // #287 attach claims selected_pane_inner in hc; after
        // the #293 tree it must be the selected leaf's drawn
        // interior, and the whole output interior when
        // zoomed or selection is outside the tree.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                entry("t1 shell", "t1"),
                entry("t2 shell", "t2"),
                entry("t3 shell", "t3"),
                entry("t4 shell", "t4"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t3");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let output = pane_geometry(frame, &cfg, &layout).output.unwrap();
        // Drawn interior (#351): insets only where a
        // border line is drawn; bottom row reclaimed.
        let pane_area = pane_geometry(frame, &cfg, &layout).pane_area;
        let inset = |r: ratatui::layout::Rect| pane_inner(r, pane_area, true);
        let app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        let leaf = visible_panes(&app, &snap, output, true)
            .unwrap()
            .into_iter()
            .find(|(idx, _)| *idx == 2)
            .unwrap()
            .1;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &app, &snap),
            Some(inset(leaf)),
            "nested leaf interior"
        );
        let outside = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &outside, &snap),
            // Selected alone merges the header (refs #487):
            // top row is interior, +1 row vs inset(output).
            Some(pane_inner_merged(output, pane_area, true, true)),
            "outside tree: whole output, merged header"
        );
        let zoomed = App {
            zoom: Some(FocusPane::Pane),
            ..app
        };
        let zoom_output = zoomed_geometry(frame, &cfg, &layout, FocusPane::Pane)
            .output
            .unwrap();
        let zoom_area =
            zoomed_geometry(frame, &cfg, &layout, FocusPane::Pane).pane_area;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &zoomed, &snap),
            Some(pane_inner(zoom_output, zoom_area, true)),
            "zoomed: zoom output, bottom row reclaimed"
        );
    }
    #[test]
    fn partial_stack_render_focus_icon_723() {
        // Commit 2 (refs #723): each Stack node renders
        // its own title rows + expanded pane inside its
        // split slot; visible panes are plain leaves +
        // each stack's active; j/k cycles only the
        // focused stack; icon filled/half/outline with
        // next-action label; divider beside a stack drags.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: (1..=7)
                .map(|i| entry(&format!("t{i} shell"), &format!("t{i}")))
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let tree = PaneTree::Row(vec![
            (1.0, PaneTree::stack(
                ["t1", "t2", "t3", "t4", "t5"].iter().map(|s| s.to_string()).collect(),
                "t2",
            ).unwrap()),
            (1.0, PaneTree::stack(
                ["t6", "t7"].iter().map(|s| s.to_string()).collect(),
                "t7",
            ).unwrap()),
        ]);
        for width in [60u16, 80, 100] {
            let output = ratatui::layout::Rect::new(0, 0, width, 24);
            let app = App {
                selected: 1,
                focus_pane: FocusPane::Pane,
                split: Some(tree.clone()),
                ..Default::default()
            };
            let stacks = stack_layouts(&app, &snap, output, true);
            assert_eq!(stacks.len(), 2, "multi-stack blocks at {width}");
            assert_eq!(stacks[0].expanded.0, 1);
            assert_eq!(stacks[1].expanded.0, 6, "second stack keeps its active");
            assert_eq!(stacks[0].titles.len(), 4);
            assert_eq!(stacks[1].titles.len(), 1);
            for stack in &stacks {
                assert!(stack.node.x + stack.node.width <= width);
                assert!(stack.expanded.1.height >= 12, "expanded keeps half+");
                for (_, r) in &stack.titles {
                    assert!(r.x >= stack.node.x && r.x + r.width <= stack.node.x + stack.node.width);
                }
            }
            let visible = visible_panes(&app, &snap, output, true).unwrap();
            assert_eq!(
                visible.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                vec![1, 6],
                "only stack actives are pane rects at {width}"
            );
            // Title click resolves in either stack.
            let (idx, r) = stacks[1].titles[0];
            let geo = Geometry {
                output: Some(output),
                ..pane_geometry(
                    ratatui::layout::Rect::new(0, 0, width, 24),
                    &config::Config::default(),
                    &LayoutState::from_cfg(&config::Config::default()),
                )
            };
            assert_eq!(
                split_click_index(&geo, &config::Config::default(), &app, &snap, r.x + 2, r.y),
                Some(idx)
            );
            // Divider between the two stacks is grabbable.
            let cfg = config::Config::default();
            let layout = LayoutState::from_cfg(&cfg);
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let geo = pane_geometry(frame, &cfg, &layout);
            let out = geo.output.unwrap();
            let hit = (out.x..out.x + out.width)
                .find_map(|x| divider_at(&app, &snap, &geo, &cfg, x, out.y + 5));
            assert!(hit.is_some(), "stack|stack divider at {width}");
            // hjkl: right from left stack active lands on
            // right stack active, never a collapsed title.
            assert_eq!(
                pane_neighbor(&app, &snap, output, true, FocusDir::Right),
                Some(6), "hjkl partial at {width}");
            // Divider drag-apply beside a stack changes
            // neighbour weights and persists in tree JSON.
            let mut dragged = tree.clone();
            let hit = dragged.dividers(output, true).remove(0);
            let mut drag = dragged.start_split_resize(hit.clone(), true, hit.line).unwrap();
            let before = dragged.to_json();
            dragged.apply_split_resize(&mut drag, hit.line + 6).unwrap();
            assert_ne!(dragged.to_json(), before, "weights move at {width}");
            assert_eq!(PaneTree::from_json(&dragged.to_json()).unwrap(), dragged);
        }
        // Focused-stack cycle only; other stack untouched.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        assert!(stack_active(&app, &snap));
        cycle_stack(&mut app, &snap, true).unwrap();
        assert_eq!(app.selected, 2);
        let t = app.split.as_ref().unwrap();
        assert_eq!(t.stack_for("t1").unwrap().1, "t3");
        assert_eq!(t.stack_for("t6").unwrap().1, "t7", "other stack unchanged");
        // Plain pane beside a stack: not stack-active.
        let partial = PaneTree::Row(vec![
            (1.0, PaneTree::stack(
                ["t1", "t2"].iter().map(|s| s.to_string()).collect(), "t1",
            ).unwrap()),
            (1.0, PaneTree::leaf("t6")),
        ]);
        let plain = App {
            selected: 5,
            focus_pane: FocusPane::Pane,
            split: Some(partial),
            ..Default::default()
        };
        assert!(!stack_active(&plain, &snap));
        assert_eq!(tab_stack_state(&plain), StackState::Partial);
        assert_eq!(stack_toggle_label(&plain), "Stack all");
        assert_eq!(stack_icon_glyph(StackState::Partial, false), "\u{25a4}");
        assert_eq!(stack_icon_glyph(StackState::All, false), "\u{25a6}");
        assert_eq!(stack_icon_glyph(StackState::None, false), "\u{25a1}");
        assert_eq!(stack_icon_glyph(StackState::Partial, true), "s");
        let all = App {
            selected: 0,
            split: PaneTree::stack(
                ["t1", "t2"].iter().map(|s| s.to_string()).collect(), "t1",
            ),
            stack: true,
            ..Default::default()
        };
        assert_eq!(tab_stack_state(&all), StackState::All);
        assert_eq!(stack_toggle_label(&all), "Unstack");
        // +N more caps at half the node height.
        let many = PaneTree::stack(
            (1..=7).map(|i| format!("t{i}")).collect(), "t1",
        ).unwrap();
        let app = App {
            selected: 0,
            split: Some(many),
            stack: true,
            ..Default::default()
        };
        let stacks = stack_layouts(
            &app, &snap, ratatui::layout::Rect::new(0, 0, 80, 10), true,
        );
        assert_eq!(stacks[0].titles.len() + 1, 5, "half of 10 incl +N row");
        assert!(stacks[0].more.is_some());
        assert!(stacks[0].expanded.1.height >= 5);
    }
    #[test]
    fn stack_view_toggle_cycle_geometry_351() {
        // #351 option A: view-only stack over the existing
        // split tree. Chord: prefix+shift+s, never prefix+s.
        let none = std::collections::BTreeMap::new();
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &none
            ),
            Some(config::Action::StackToggle)
        );
        assert_eq!(
            config::builtin_prefix_action(&config::parse_chord("prefix+s").unwrap(), true, &none),
            None,
            "prefix+s stays legacy settings"
        );
        assert_eq!(config::Action::StackToggle.name(), "stack_toggle");
        assert_eq!(
            config::action_for_command("stack_toggle"),
            config::Action::StackToggle
        );
        // Remappable/disableable like other core actions.
        let mut remap = std::collections::BTreeMap::new();
        remap.insert("prefix+shift+s".to_string(), String::new());
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &remap
            ),
            None,
            "disabled in keys.json"
        );
        remap.insert("prefix+shift+s".to_string(), "refresh".to_string());
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+shift+s").unwrap(),
                true,
                &remap
            ),
            Some(config::Action::Refresh)
        );

        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: (1..=10)
                .map(|i| {
                    let mut e = entry(&format!("t{i} shell"), &format!("t{i}"));
                    e.status = Some("idle".into());
                    e
                })
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        // Single pane (#427): toggle flips the flag only,
        // naming what prefix+c does next; no title row.
        let mut single = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        let msg = toggle_stack(&mut single, &snap, "Ctrl+B");
        assert!(single.stack && msg.contains("stack on"), "{msg}");
        let msg = toggle_stack(&mut single, &snap, "Ctrl+B");
        assert!(!single.stack && msg.contains("stack off"), "{msg}");
        toggle_stack(&mut single, &snap, "Ctrl+B");

        // Three panes, unequal weights: toggle on/off must
        // restore the exact tree and rects.
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t3");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let output = pane_geometry(frame, &cfg, &layout).output.unwrap();
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            ..Default::default()
        };
        let split_rects = visible_panes(&app, &snap, output, true).unwrap();
        let msg = toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(app.stack && msg.contains("all stacked"), "{msg}");
        assert_eq!(
            app.split.as_ref().unwrap(),
            &PaneTree::Stack(
                vec!["t1".into(), "t2".into(), "t3".into()],
                "t2".into()
            ),
            "stack-all: root Stack, selected expanded (refs #723)"
        );
        assert_eq!(
            app.stack_restore.as_ref().unwrap(),
            &tree,
            "previous tree kept exact for unstack"
        );
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert_eq!(
            stack.titles.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 2],
            "collapsed titles in tree order; expanded header is its title row"
        );
        assert!(stack.more.is_none());
        assert_eq!(stack.expanded.0, 1);
        assert_eq!(stack.expanded.1.width, output.width, "full width");
        assert_eq!(stack.expanded.1.y, output.y + 2, "below 2 collapsed titles");
        assert_eq!(
            visible_panes(&app, &snap, output, true).unwrap(),
            vec![stack.expanded],
            "only expanded is a pane rect"
        );
        // Attach claims exactly the expanded interior.
        let e = stack.expanded.1;
        assert_eq!(
            selected_pane_inner(frame, &cfg, &layout, &app, &snap),
            Some(ratatui::layout::Rect {
                x: e.x + 1,
                // Merged header (refs #487): expanded top
                // row is interior; left divider only,
                // right/bottom flush (#351).
                y: e.y,
                width: e.width - 1,
                height: e.height,
            })
        );
        // Title click hit + selection clamp to the title row.
        let (tidx, trect) = stack.titles[1];
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(
            split_click_index(&geo, &cfg, &app, &snap, trect.x + 3, trect.y),
            Some(tidx)
        );
        assert_eq!(
            selection_bounds(&geo, &cfg, &app, &snap, trect.x + 3, trect.y, false),
            (trect, false),
            "selection never leaks from a title row"
        );
        // Cycle wraps both ways, naming the typing target.
        let msg = cycle_stack(&mut app, &snap, true).unwrap();
        assert_eq!(app.selected, 2);
        assert!(msg.contains("stack 3/3") && msg.contains("t3"), "{msg}");
        cycle_stack(&mut app, &snap, true);
        assert_eq!(app.selected, 0, "wraps to first");
        cycle_stack(&mut app, &snap, false);
        assert_eq!(app.selected, 2, "wraps back to last");
        app.selected = 1;
        // Zoom from stack: full-screen, back to stack.
        app.zoom = Some(FocusPane::Pane);
        assert!(stack_layout(&app, &snap, output).is_none());
        assert_eq!(visible_panes(&app, &snap, output, true), None);
        app.zoom = None;
        assert!(stack_active(&app, &snap), "z again returns to stack");
        // Toggle while zoomed (refs #723): unzoom first,
        // then toggle the tree underneath — all-stack
        // unstacks to the exact split.
        app.zoom = Some(FocusPane::Pane);
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack && app.zoom.is_none(), "zoomed toggle unzooms + unstacks");
        assert_eq!(app.split.as_ref().unwrap(), &tree);
        // Stack all again, then toggle off restores exact
        // split rects/weights.
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(app.stack);
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack);
        assert_eq!(app.split.as_ref().unwrap(), &tree);
        assert_eq!(
            visible_panes(&app, &snap, output, true).unwrap(),
            split_rects,
            "exact split restored"
        );
        // Selection outside the tree: honest refusal.
        app.selected = 5;
        let msg = toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack && msg.contains("outside"), "{msg}");
        app.selected = 1;

        // Many panes: title block capped at half height,
        // windowed around selected, honest +N more.
        let big = PaneTree::stack(
            (1..=10).map(|i| format!("t{i}")).collect(),
            "t8",
        )
        .unwrap();
        let mut app = App {
            selected: 7,
            focus_pane: FocusPane::Pane,
            split: Some(big),
            stack: true,
            ..Default::default()
        };
        let small = ratatui::layout::Rect::new(0, 0, 80, 12);
        let stack = stack_layout(&app, &snap, small).unwrap();
        assert_eq!(stack.titles.len(), 5, "cap 6 = 5 collapsed titles + more row");
        assert_eq!(stack.more.map(|(_, n)| n), Some(4), "9 collapsed - 5 visible");
        assert!(
            stack.titles.iter().all(|(i, _)| *i != 7),
            "expanded pane has no title row; its header names it"
        );
        assert_eq!(stack.expanded.1.height, 6, "expanded keeps half");
        // Split while stacked: refusal uses stack geometry.
        let narrow = ratatui::layout::Rect::new(0, 0, 30, 24);
        assert!(
            split_refusal(&app, "t8", SplitDir::Vertical, Some(narrow), true, "Ctrl+B").is_none(),
            "split beside root stack renders stack slot + new pane"
        );
        app.stack = false;
        app.split = Some(PaneTree::Column(
            (1..=10).map(|i| (1.0, PaneTree::leaf(&format!("t{i}")))).collect(),
        ));
        assert!(
            split_refusal(&app, "t8", SplitDir::Vertical, Some(narrow), true, "Ctrl+B").is_some(),
            "same split refused in split view at 30 cols"
        );

        // Closing the expanded pane expands a neighbor;
        // stack follows the tab across tab switches.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree.clone()),
            stack: true,
            ..Default::default()
        };
        let mut t = app.split.take().unwrap();
        let neighbor = t.remove("t2").unwrap();
        app.split = Some(t);
        app.selected = snap
            .terminals
            .iter()
            .position(|x| x.address == neighbor)
            .unwrap();
        assert_eq!(
            stack_layout(&app, &snap, output).unwrap().expanded.0,
            app.selected,
            "neighbor expanded after close"
        );
        app.tabs.push(TabState::new("two"));
        assert!(app.switch_tab(1, &snap));
        assert!(!app.stack, "other tab not stacked");
        assert!(app.switch_tab(0, &snap));
        assert!(app.stack, "stack follows its tab");

        // Chrome: stack icon + menu entry, dim when single.
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let st = targets
            .iter()
            .find(|t| t.kind == ChromeKind::StackPane(app.selected))
            .expect("stack header icon");
        assert!(st.enabled && st.glyph == "\u{25a6}" && st.label == "Unstack", "{st:?}");
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(
            items.iter().any(|(label, _, k, e)| label == "Unstack"
                && matches!(k, ChromeKind::StackPane(_))
                && *e),
            "menu offers Unstack while stacked"
        );
        let single_targets = chrome_targets(frame, &cfg, &single, &snap, &layout);
        let st = single_targets
            .iter()
            .find(|t| matches!(t.kind, ChromeKind::StackPane(_)))
            .expect("stack icon on single pane");
        assert!(st.enabled && st.hint.contains("Shift+s"), "{st:?}");
        // Help names the chord + action.
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(
            help.contains("Shift+s") && help.contains("Stack all / Unstack"),
            "{help}"
        );
        assert!(
            help.contains("new stacked pane lands TYPE / close lands COMMAND"),
            "{help}"
        );

        // Drawn frame at 60 cols: titles, pill, compact
        // header icons, borderless outer edges.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            stack: true,
            ..Default::default()
        };
        app.tabs[0].split = app.split.clone();
        let mod_path =
            std::env::temp_dir().join(format!("herdr-rtui-stack-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(60, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            draw(
                f,
                &snap,
                &watcher,
                &mut hitboxes,
                None,
                &app,
                "events: live",
                &cfg,
                None,
                &layout,
                &mut overlay::OverlayStack::default(),
                None,
                &mod_graphics::FrameImages::default(),
                ratatui_shell::FALLBACK_CELL_PX,
            );
        })
        .unwrap();
        let buf = term.backend().buffer();
        let rows: Vec<String> = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let all = rows.join("\n");
        assert!(
            all.contains("\u{25b8}") && all.contains("\u{25be}"),
            "title markers:\n{all}"
        );
        assert!(all.contains("COMMAND \u{b7}"), "stack pill:\n{all}");
        assert!(all.contains("\u{25a6}"), "stack header icon:\n{all}");
        let bottom = &rows[rows.len() - 2];
        assert!(
            !bottom.contains("\u{2500}\u{2500}\u{2500}")
                && !bottom.contains("\u{2570}"),
            "bottom row reclaimed, no border line above status: {bottom:?}"
        );
        for row in &rows[1..rows.len() - 1] {
            let first = row.chars().next().unwrap_or(' ');
            let last = row.chars().last().unwrap_or(' ');
            assert!(
                !"\u{2502}\u{256d}\u{2570}\u{251c}".contains(first),
                "left outer edge borderless: {row:?}"
            );
            assert!(
                !"\u{2502}\u{256e}\u{256f}\u{2524}".contains(last),
                "right outer edge borderless: {row:?}"
            );
        }
    }
    #[test]
    fn floatable_pane_toggle_geometry_667() {
        // Chord: prefix+f (was unclaimed), bindable name.
        let none = std::collections::BTreeMap::new();
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+f").unwrap(), true, &none),
            Some(config::Action::FloatToggle));
        assert_eq!(config::Action::FloatToggle.name(), "float_toggle");
        assert_eq!(config::action_for_command("pane.float"),
                   config::Action::FloatToggle);
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(), live: true,
            terminals: (1..=3).map(|i| {
                let mut e = entry(&format!("t{i} shell"), &format!("t{i}"));
                e.status = Some("idle".into()); e
            }).collect(),
            machines: Vec::new(), socket: None, diagnostic: Vec::new(),
            hc_missing: false, stale: false,
        };
        // Single pane: honest refusal, nothing floats.
        let mut single = App { selected: 0, focus_pane: FocusPane::Pane,
            ..Default::default() };
        let msg = toggle_float(&mut single, &snap, "Ctrl+B", None);
        assert!(single.float.is_none() && msg.contains("split first"), "{msg}");
        // Two panes: float t2, t1 fills the whole output,
        // float paints last; unfloat restores exact rects.
        let tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let output = pane_geometry(frame, &cfg, &layout).output.unwrap();
        let mut app = App { selected: 1, focus_pane: FocusPane::Pane,
            split: Some(tree.clone()), ..Default::default() };
        let tiled = visible_panes(&app, &snap, output, true).unwrap();
        let msg = toggle_float(&mut app, &snap, "Ctrl+B", None);
        assert!(msg.contains("floating"), "{msg}");
        assert_eq!(app.selected, 1, "focus/selection preserved");
        assert_eq!(app.split.as_ref().unwrap(), &tree, "tree untouched");
        let panes = visible_panes(&app, &snap, output, true).unwrap();
        assert_eq!(panes.len(), 2);
        assert_eq!(panes[0], (0, output), "sibling fills the slot");
        assert_eq!(panes[1].0, 1, "float last (paints/clicks on top)");
        let fr = panes[1].1;
        assert!(fr.x > output.x && fr.y > output.y
            && fr.x + fr.width < output.x + output.width
            && fr.y + fr.height < output.y + output.height,
            "float inset over tiled area: {fr:?}");
        // Second float refused while one is up.
        app.selected = 0;
        let msg = toggle_float(&mut app, &snap, "Ctrl+B", None);
        assert!(msg.contains("already floating"), "{msg}");
        // Stack refused while floating.
        let msg = toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack && msg.contains("land the floating"), "{msg}");
        // Land it: exact tiled rects return.
        app.selected = 1;
        let msg = toggle_float(&mut app, &snap, "Ctrl+B", None);
        assert!(app.float.is_none() && msg.contains("tiled"), "{msg}");
        assert_eq!(visible_panes(&app, &snap, output, true).unwrap(), tiled);
        // Remembered rect seeds + clamps inside a narrow output.
        let msg = toggle_float(&mut app, &snap, "Ctrl+B",
                               Some((90, 20, 40, 12)));
        assert!(msg.contains("floating"), "{msg}");
        let narrow = ratatui::layout::Rect::new(0, 0, 50, 14);
        let fr = float_rect(narrow, app.float.as_ref().unwrap());
        assert!(fr.x + fr.width <= 50 && fr.y + fr.height <= 14
            && fr.width >= 20 && fr.height >= 6, "{fr:?}");
        // Help names the key from the configured prefix.
        let help = help_lines(&cfg, &Default::default()).join("\n");
        assert!(help.contains("float/unfloat"), "{help}");
    }
    #[test]
    fn stack_default_on_prefix_c_427() {
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: (1..=4)
                .map(|i| {
                    let mut e = entry(&format!("t{i} shell"), &format!("t{i}"));
                    e.status = Some("idle".into());
                    e
                })
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let cfg = config::Config::default();
        assert!(cfg.stack_default, "stack on by default");
        // Launch: default on, 1 pane = no title row/layout.
        let mut app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.apply_stack_cfg(&cfg);
        assert!(app.stack);
        let output = ratatui::layout::Rect::new(0, 0, 100, 24);
        assert!(
            stack_layout(&app, &snap, output).is_none(),
            "1 pane while stack on: no title row"
        );
        // Routing (refs #723): prefix+c always adds a
        // stacked pane in this tab, never a new tab.
        use config::Action as A;
        assert_eq!(stack_pane_route(&A::NewTabOrStackPane), (true, false));
        assert_eq!(stack_pane_route(&A::NewTab), (false, true), "menu/mod tab.new always a tab");
        assert_eq!(stack_pane_route(&A::NewStackPane), (true, false));
        assert_eq!(config::action_for_command("tab.new"), A::NewTab);
        // herdr.run (#424) dispatch: tab.new is a real tab
        // even while stacked — it never goes through the
        // prefix+c routing above.
        assert!(run_spawn_opens_new_tab("tab.new", false));
        assert!(run_spawn_opens_new_tab("space.new", false));
        assert!(run_spawn_opens_new_tab("terminal.open", false));
        assert!(!run_spawn_opens_new_tab("terminal.open", true));
        assert!(!run_spawn_opens_new_tab("pane.split", true));
        // Toggle off is per-tab; new tab starts stacked.
        toggle_stack(&mut app, &snap, "Ctrl+B");
        assert!(!app.stack);
        app.new_tab("shell", &snap);
        assert!(app.stack, "new tab starts stacked");
        // Main anchors right, so indices move; switch to
        // whichever tab is not active.
        let other = 1 - app.active_tab;
        assert!(app.switch_tab(other, &snap));
        assert!(!app.stack, "toggle-off kept on its tab");
        assert!(app.switch_tab(1 - other, &snap));
        assert!(app.stack, "other tab still default on");
        // Opt-out: launch + new tabs unstacked.
        let off_cfg = config::Config {
            stack_default: false,
            ..Default::default()
        };
        let mut app = App::default();
        app.apply_stack_cfg(&off_cfg);
        assert!(!app.stack);
        app.new_tab("shell", &snap);
        assert!(!app.stack, "opt-out new tab unstacked");
        // Insertion: new pane after expanded in stack
        // order; toggle-off geometry puts it below origin.
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Horizontal, "t4");
        assert_eq!(tree.terminals(), vec!["t1", "t2", "t4"]);
        let rects: std::collections::BTreeMap<String, ratatui::layout::Rect> =
            tree.rects(output, true).into_iter().collect();
        assert!(
            rects["t4"].y > rects["t2"].y && rects["t4"].x == rects["t2"].x,
            "new pane split below origin: {rects:?}"
        );
        let mut app = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            stack: true,
            ..Default::default()
        };
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert_eq!(stack.expanded.0, 3, "new pane expanded");
        assert_eq!(
            stack.titles.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 1],
            "previous panes collapsed in stack order"
        );
        // Menu (refs #723): new tab is menu-only;
        // new stacked pane always enabled, prefix c.
        let layout = LayoutState::from_cfg(&cfg);
        let items = menu_items(&cfg, &app, &snap, &layout);
        let row = |label: &str| {
            items
                .iter()
                .find(|(l, _, _, _)| l == label)
                .unwrap_or_else(|| panic!("menu row {label}: {items:?}"))
                .clone()
        };
        assert!(row("new tab").3 && row("new tab").1 == "menu");
        assert!(row("new stacked pane").3);
        assert!(row("new stacked pane").1.contains(" c"));
        app.stack = false;
        let items = menu_items(&cfg, &app, &snap, &layout);
        let off_row = items
            .iter()
            .find(|(l, _, _, _)| l == "new stacked pane")
            .unwrap();
        assert!(off_row.3 && off_row.1.contains(" c"), "{off_row:?}");
        let tab_row = items.iter().find(|(l, _, _, _)| l == "new tab").unwrap();
        assert!(tab_row.3 && tab_row.1 == "menu", "{tab_row:?}");
    }
    #[test]
    fn debug_overlay_rows_widths_ascii_and_masking() {
        // #470: rows fit 60/80/100 inner widths, fps/ver
        // drop first at 60, ascii has no unicode glyphs,
        // socket home-masks + middle-ellipsizes.
        assert_eq!(
            mask_home(
                Path::new("/home/u/.local/state/herdr-core/default/default.sock"),
                Some(Path::new("/home/u"))
            ),
            "~/.local/state/herdr-core/default/default.sock"
        );
        assert_eq!(
            mask_home(Path::new("/home/other/x.sock"), Some(Path::new("/home/o"))),
            "/home/other/x.sock",
            "component match only"
        );
        assert_eq!(mask_home(Path::new("/run/x.sock"), None), "/run/x.sock");
        let fields = DebugFields {
            hc: "live \u{b7} local".into(),
            sock: "~/.local/state/herdr-core/default/default.sock".into(),
            ev: "live \u{b7} reconnects 0".into(),
            last: "status \u{b7} 2s ago".into(),
            reloads: 0,
            timers: 3,
            act: "split_vertical".into(),
            fps: "12 draws/s \u{b7} frame 4.2ms".into(),
            ver: "0.2.11-pr470".into(),
            size: "term 100\u{d7}24 \u{b7} pane 80\u{d7}20".into(),
            size_compact: "60\u{d7}24 \u{b7} pane 40\u{d7}20".into(),
            gfx: "cell 10x20 live 1 2.5MiB".into(),
        };
        for (term_w, inner) in [(100u16, 36usize), (80, 32), (60, 28)] {
            assert_eq!(debug_panel_width(term_w) as usize - 2, inner);
            let rows = debug_rows(&fields, inner, config::IconSet::Unicode);
            for r in &rows {
                assert!(
                    display_width(r) <= inner,
                    "{term_w}: row overflow {r:?} > {inner}"
                );
            }
            let text = rows.join("\n");
            assert!(text.contains("hc") && text.contains("live"), "{text}");
            assert!(text.contains("default.sock"), "sock tail kept: {text}");
            assert!(!text.contains("/home/"), "home masked: {text}");
            if term_w >= 80 {
                assert!(text.contains("\n fps") && text.contains("\n ver"), "{text}");
            } else {
                assert!(!text.contains("fps"), "60 drops fps: {text}");
                assert!(!text.contains("\n ver"), "60 drops ver: {text}");
                assert!(text.contains("size"), "{text}");
            }
        }
        // Ascii: no unicode separators/glyphs in rows.
        let ascii_fields = DebugFields {
            hc: "live | local".into(),
            ev: "live | reconnects 0".into(),
            last: "none yet".into(),
            fps: "12 draws/s | frame 4.2ms".into(),
            size: "term 100x24 | pane 80x20".into(),
            size_compact: "60x24 | pane 40x20".into(),
            ..DebugFields {
                hc: String::new(),
                sock: fields.sock.clone(),
                ev: String::new(),
                last: String::new(),
                reloads: 0,
                timers: 3,
                act: "split_vertical".into(),
                fps: String::new(),
                ver: "0.2.11".into(),
                size: String::new(),
                size_compact: String::new(),
                gfx: String::new(),
            }
        };
        let rows = debug_rows(&ascii_fields, 36, config::IconSet::Ascii);
        let text = rows.join("\n");
        assert!(text.is_ascii(), "ascii rows pure ascii: {text}");
        assert!(text.contains("reload:0") && text.contains("timers 3"), "{text}");
        // Long act wraps whole words, never truncates.
        let mut long = DebugFields {
            act: "debug overlay on and then some more words here".into(),
            ..fields
        };
        long.sock = "none: start hc".into();
        let rows = debug_rows(&long, 28, config::IconSet::Unicode);
        assert!(rows.iter().all(|r| display_width(r) <= 28), "{rows:?}");
        assert!(rows.join(" ").contains("more words") && rows.join(" ").contains("here"), "{rows:?}");
        // Frame stats: measured EMA + draws in last second.
        let mut st = DebugState::default();
        let t0 = std::time::Instant::now();
        st.note_draw(t0, Duration::from_millis(4));
        st.note_draw(t0, Duration::from_millis(6));
        assert!(st.frame_ms.unwrap() > 4.0 && st.frame_ms.unwrap() < 6.0);
        assert_eq!(st.draws_per_sec(t0), 2);
        assert_eq!(st.draws_per_sec(t0 + Duration::from_secs(2)), 0);
    }

    #[test]
    fn debug_overlay_frame_menu_help() {
        // #470 drawn frame at 60/80/100: panel present
        // only while open, zero cells closed; menu row +
        // help/which-key name the toggle.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-debug-frame-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#)
            .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = |open: bool, width: u16, cfg: &config::Config| -> String {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let mut app = App::default();
            app.debug.open = open;
            term.draw(|f| {
                draw(f, &snap, &watcher, &mut hitboxes, Some("split_vertical"),
                     &app, "events: demo", cfg, None, &layout,
                     &mut overlay::OverlayStack::default(), None,
                     &mod_graphics::FrameImages::default(),
                     ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| {
                    (0..buf.area.width)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        for width in [60u16, 80, 100] {
            let closed = frame(false, width, &cfg);
            assert!(!closed.contains("DBG"), "{width} closed zero cells");
            let open = frame(true, width, &cfg);
            assert!(open.contains("DBG"), "{width} panel: {open}");
            assert!(open.contains("demo"), "{width} honest demo: {open}");
            assert!(open.contains("none (--demo)"), "{width} sock: {open}");
            assert!(open.contains("Esc"), "{width} close hint: {open}");
            assert!(open.contains("Shift+d"), "{width} toggle hint: {open}");
            if width >= 80 {
                assert!(open.contains("draws/s") || open.contains("no frame yet"),
                        "{width} fps measured: {open}");
                assert!(open.contains(VERSION), "{width} ver: {open}");
            } else {
                assert!(!open.contains("draws/s"), "60 drops fps: {open}");
            }
        }
        // Ascii frame: plain border, no rounded corners in panel.
        let ascii = config::Config {
            icons: config::IconSet::Ascii,
            ..cfg.clone()
        };
        let open = frame(true, 100, &ascii);
        assert!(open.contains("DBG") && open.contains("reload:"),
                "ascii panel: {open}");
        // Menu row + help/which-key discoverable.
        let app = App::default();
        let items = menu_items(&cfg, &app, &snap, &layout);
        let row = items
            .iter()
            .find(|(_, _, k, _)| *k == ChromeKind::DebugOverlay)
            .expect("debug menu row");
        assert_eq!(row.0, "debug overlay");
        assert!(row.1.contains("Shift+d") && row.3, "{row:?}");
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("Shift+d") && help.contains("debug overlay"),
                "help names toggle");
        let wk = which_key_entries(&cfg, &std::collections::BTreeMap::new());
        assert!(wk.iter().any(|r| r[0] == "Shift+d"),
                "which-key names toggle: {wk:?}");
        // Panel rect: click-outside geometry is inside frame.
        let rect = debug_panel_rect(ratatui::layout::Rect::new(0, 0, 60, 24), 8);
        assert!(rect.x + rect.width <= 60 && rect.y + rect.height <= 24);
    }

    #[test]
    fn compact_status_and_glyph_brand() {
        // Brand: glyph-only while tabs exist (3 cells, tabs
        // start right after), wordmark only with no tabs.
        assert_eq!(brand_text(true), ">_ ");
        assert_eq!(brand_width(true), 3);
        assert_eq!(brand_text(false), ">_ herdr-rtui ");
        assert_eq!(brand_width(false), 14);
        let app = App::default();
        // Main anchors right beside the marker (refs
        // #409): width 100, right 10, label 10 with the
        // flag beside it (refs #631) -> x 79, right edge
        // unmoved.
        assert_eq!(tab_regions(100, &app, 10)[0], (79, 89, 0), "main anchored right");
        assert_eq!(tab_at(100, &app, 10, 2), None, "brand not a tab");
        assert_eq!(tab_at(100, &app, 10, 79), Some(0));
        // Reload label: unicode glyph, ascii word.
        assert_eq!(reload_label(0, config::IconSet::Unicode), "\u{21bb}0");
        assert_eq!(reload_label(2, config::IconSet::Ascii), "reload:2");
        // Detail: connected/live/↻0 normal = no segment at
        // all (no socket path in the bar); abnormal states
        // stay with their next action.
        let u = config::IconSet::Unicode;
        let sock = "hc connected (/run/user/1000/herdr-core/default.sock)";
        assert_eq!(
            status_detail(true, false, sock, "events: live", 0, u, None, None, 0),
            ""
        );
        assert_eq!(
            status_detail(true, false, sock, "events: reconnecting (down)",
                          2, u, Some("refreshed"), None, 3),
            "\u{2502}refreshed\u{00b7}events: reconnecting (down)\u{00b7}\u{21bb}2\u{00b7}timers 3"
        );
        assert_eq!(
            status_detail(false, true, "demo data (no hc socket found)",
                          "events: demo", 0, u, None, None, 0),
            "\u{2502}demo, no shell: install hc / set hc_path\u{00b7}demo data (no hc socket found)"
        );
        assert_eq!(
            status_detail(false, false, "demo data (--demo)",
                          "events: demo", 0, u, None,
                          Some("mod error: boom".into()), 0),
            "\u{2502}mod error: boom\u{00b7}demo data (--demo)"
        );
        // Icon span: two 3-cell touch + gaps = 8, off 0.
        let cfg = config::Config::default();
        assert_eq!(status_icon_span(&cfg, 100), 8);
        assert_eq!(status_icon_span(&cfg, 60), 8);
        let off = config::Config { click_bar: config::ClickBar::Off, ..cfg.clone() };
        assert_eq!(status_icon_span(&off, 100), 0);
        // Touch targets: 3-cell menu, gap, 3-cell toggle,
        // gap, CM. Help/refresh/mod-picker not visible on
        // the bar; they live in the menu (keyboard same).
        let snap = hc::demo_snapshot("demo data (--demo)");
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let t = |k: ChromeKind| targets.iter().find(|t| t.kind == k).unwrap();
        assert_eq!(t(ChromeKind::Menu).w, 3);
        assert_eq!(t(ChromeKind::ToggleSidebar).w, 3);
        assert_eq!(t(ChromeKind::ToggleSidebar).x, t(ChromeKind::Menu).x + 4);
        assert_eq!(t(ChromeKind::Cm).x, t(ChromeKind::ToggleSidebar).x + 4);
        for k in [ChromeKind::Help, ChromeKind::Refresh, ChromeKind::ModPicker] {
            assert!(!targets.iter().any(|t| t.kind == k), "{k:?} off bar");
            assert!(menu_items(&cfg, &app, &snap, &layout)
                .iter().any(|(_, _, mk, e)| *mk == k && *e), "{k:?} in menu");
        }
    }

    #[test]
    fn pill_names_target_and_zoom_focus_never_invisible() {
        // Modal pill (refs #525): mode + focused thing,
        // exact first-run hint, fit at 60 cols.
        assert_eq!(mode_pill(InputMode::Type, "build"), "TYPE \u{b7} build");
        assert_eq!(
            mode_pill(InputMode::Command, "sidebar"),
            "COMMAND \u{b7} sidebar"
        );
        assert_eq!(
            mode_pill(InputMode::Command, "i or click pane to type"),
            "COMMAND \u{b7} i or click pane to type"
        );
        let demo = hc::demo_snapshot("demo");
        assert!(!pane_thing_label(&demo, 0, false, 100).is_empty());
        assert_eq!(pane_thing_label(&demo, 0, true, 100), "unavailable");
        // 60-col budget: pill + hints + count fit whole.
        let segs = fit_status_segments(
            status_line_segments(
                mode_pill(InputMode::Command, "sidebar"),
                " i type\u{b7}j/k\u{b7}^B?".into(),
                "\u{2502}3 terms".into(),
                "\u{2502} detail".into(),
                None,
                false,
            ),
            52,
        );
        assert_eq!(segs[0].0, "COMMAND \u{b7} sidebar");
        assert!(segs.iter().any(|(t, _)| t.contains("3 terms")), "{segs:?}");
        // Zoom Pane + prefix+Tab cycle: focus lands on the
        // (previously invisible) Sidebar and zoom exits.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert_eq!(app.zoom, None);
        // Spatial focus off a zoomed Pane likewise exits zoom.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Hidden));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert_eq!(app.zoom, None);
        // Unfocus from zoomed Mod; focus() into zoomed Sidebar.
        let mut app = App {
            focus_pane: FocusPane::Mod,
            zoom: Some(FocusPane::Mod),
            ..Default::default()
        };
        let was_zoomed = app.zoom.is_some();
        assert!(app.unfocus_to(true, true));
        assert_eq!(app.zoom, None);
        assert_eq!(
            unfocus_feedback(was_zoomed, app.zoom.is_none()),
            "unfocus \u{00b7} zoom off"
        );
        assert_eq!(unfocus_feedback(false, true), "unfocus");
        let mut app = App {
            focus_pane: FocusPane::Sidebar,
            zoom: Some(FocusPane::Sidebar),
            ..Default::default()
        };
        assert!(app.focus(3));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert_eq!(app.zoom, None);
        // Focus staying on the zoomed surface keeps zoom.
        let mut app = App {
            focus_pane: FocusPane::Pane,
            zoom: Some(FocusPane::Pane),
            ..Default::default()
        };
        assert!(!app.focus(3));
        assert_eq!(app.zoom, Some(FocusPane::Pane));
    }
    #[test]
    fn modal_slice1_state_help_and_hint_525() {
        let snap = hc::demo_snapshot("demo");
        assert!(snap.terminals.len() >= 2, "demo panes");
        // Start COMMAND + first-run hint; start_mode type
        // and locked are the escape hatches.
        let mut app = App::default();
        app.start_focus_pref(
            true,
            snap.terminals.len(),
            config::StartFocus::Pane,
            false,
            true,
            config::StartMode::Command,
            Some(snap.terminals[0].address.clone()),
        );
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert_eq!(app.mode(&snap), InputMode::Command);
        assert!(!app.typing(&snap));
        assert!(app.first_run_hint);
        let mut app = App::default();
        app.start_focus_pref(
            true,
            snap.terminals.len(),
            config::StartFocus::Pane,
            false,
            true,
            config::StartMode::Type,
            Some(snap.terminals[0].address.clone()),
        );
        assert!(app.typing(&snap) && !app.first_run_hint);
        // Per-pane memory: TYPE pane 0, COMMAND pane 1;
        // sidebar excursion keeps pane memory, navigation
        // landing overrides to COMMAND.
        let mut app = App::default();
        app.selected = 0;
        assert!(app.enter_type(&snap));
        app.focus_pane = FocusPane::Sidebar;
        assert_eq!(app.mode(&snap), InputMode::Command);
        app.focus_pane = FocusPane::Pane;
        assert!(app.typing(&snap), "pane remembers TYPE");
        app.selected = 1;
        assert_eq!(app.mode(&snap), InputMode::Command);
        app.land_command(&snap);
        app.selected = 0;
        app.land_command(&snap);
        assert_eq!(app.mode(&snap), InputMode::Command);
        // Rename return: previous TYPE restored.
        assert!(app.enter_type(&snap));
        app.mode_before_prefix = Some(InputMode::Type);
        app.enter_command(&snap);
        app.capture_rename_return(&snap);
        app.focus_pane = FocusPane::Sidebar;
        app.restore_rename_return(&snap);
        assert!(app.typing(&snap));
        // Unknown COMMAND hint names TYPE route + help.
        let key = crossterm::event::KeyEvent::new(
            KeyCode::Char('x'),
            KeyModifiers::NONE,
        );
        let hint = unknown_command_hint(&key, &config::Config::default());
        assert!(hint.contains("COMMAND") && hint.contains("i type"), "{hint}");
        // Help/which-key/menu teach slice 1; prefix bound
        // mode actions appear in which-key.
        let cfg = config::Config::default();
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        for needle in [
            "Mode / move (COMMAND)",
            "TYPE: type in selected pane",
            "click inside TYPE",
            "unknown key",
            "never sent to pane",
            "TYPE (program keys)",
            "prefix/click out",
        ] {
            assert!(help.contains(needle), "help missing {needle}:\n{help}");
        }
        let layout = LayoutState::from_cfg(&cfg);
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(l, _, k, e)| {
            l == "TYPE in pane" && *k == ChromeKind::ModeType && *e
        }));
        assert!(items.iter().any(|(l, _, k, e)| {
            l == "COMMAND" && *k == ChromeKind::ModeCommand && *e
        }));
        // mode_after_action: navigation/close COMMAND,
        // spawn/rename keep handler landing.
        let mut app = App::default();
        assert!(app.enter_type(&snap));
        mode_after_action(&config::Action::SelectNext, &mut app, &snap);
        assert_eq!(app.mode(&snap), InputMode::Command);
        assert!(app.enter_type(&snap));
        mode_after_action(&config::Action::NewTab, &mut app, &snap);
        assert!(app.typing(&snap), "spawn landing kept");
        mode_after_action(&config::Action::CloseTab, &mut app, &snap);
        assert_eq!(app.mode(&snap), InputMode::Command);
    }


    #[test]
    fn smart_esc_rule_525() {
        let mut t = entry("t1 shell", "t1");
        t.foreground_name = Some("sh".into());
        t.foreground_is_root = true;
        t.output = vec!["$ ".into()];
        assert_eq!(smart_esc_rule(Some(&t), false), ("shell".into(), true));
        assert_eq!(smart_esc_thing(Some(&t), false), "shell \u{b7} Esc=COMMAND");
        assert_eq!(smart_esc_rule(Some(&t), true).1, false, "alt screen never steals");
        t.foreground_name = Some("vim".into());
        t.foreground_is_root = false;
        assert_eq!(smart_esc_thing(Some(&t), true), "vim \u{b7} Esc=vim");
        t.foreground_name = Some("ssh".into());
        assert_eq!(smart_esc_rule(Some(&t), false), ("ssh".into(), false));
        t.foreground_name = Some("claude".into());
        assert_eq!(smart_esc_rule(Some(&t), false), ("program".into(), false));
        t.foreground_name = None;
        assert_eq!(smart_esc_rule(Some(&t), false).1, false);
        assert_eq!(smart_esc_rule(None, false).1, false);
        // Nested shell with prompt, not root: still shell.
        t.foreground_name = Some("-bash".into());
        t.output = vec!["user@host:~$".into()];
        assert_eq!(smart_esc_rule(Some(&t), false).1, true);
        // Shell foreground but no prompt/root evidence: unsure passes.
        t.output = vec!["running...".into()];
        assert_eq!(smart_esc_rule(Some(&t), false).1, false);
        let help = help_lines(&config::Config::default(), &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("shell prompt COMMAND"), "{help}");
        assert_eq!(config::action_for_command("smart_esc"), config::Action::SmartEsc);
    }

    #[test]
    fn handover_writer_525() {
        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        app.selected = 0;
        assert!(app.enter_type(&snap));
        let msg = app.toggle_handover(&snap);
        assert!(msg.contains("HANDOVER"), "{msg}");
        assert_eq!(app.mode(&snap), InputMode::Handover);
        assert!(!app.typing(&snap), "typing held");
        assert_eq!(mode_pill(InputMode::Handover, &handover_writer_label(&app, &snap)), "HANDOVER \u{b7} claude");
        // Click/i watch-only, navigation preserves writer.
        assert!(!app.enter_type(&snap));
        app.enter_command(&snap);
        assert!(app.handover(&snap));
        app.land_command(&snap);
        assert!(app.handover(&snap));
        // Per-pane remembered.
        app.selected = 1;
        assert!(!app.handover(&snap));
        app.selected = 0;
        assert!(app.handover(&snap));
        // Hand back TYPE human writer.
        let msg = app.toggle_handover(&snap);
        assert!(msg.contains("human writer"), "{msg}");
        assert!(app.typing(&snap));
        assert_eq!(config::action_for_command("handover"), config::Action::Handover);
        assert_eq!(config::builtin_prefix_action(&config::parse_chord("prefix+o").unwrap(), true, &Default::default()), Some(config::Action::Handover));
        let help = help_lines(&config::Config::default(), &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("HANDOVER agent writer"), "{help}");
        let items = menu_items(&config::Config::default(), &app, &snap, &LayoutState::from_cfg(&config::Config::default()));
        assert!(items.iter().any(|(l,_,k,e)| l.contains("HANDOVER") && matches!(k, ChromeKind::Handover) && *e));
    }

#[test]
    fn wrapper_agent_detection_533() {
        // Cmdline shapes: direct, interpreter script, env
        // prefix, runner; plain argument never matches.
        let known = vec!["myhelper".to_string()];
        let argv = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(agent_from_cmdline(&argv(&["/usr/bin/claude"]), &known).as_deref(), Some("claude"));
        assert_eq!(agent_from_cmdline(&argv(&["node", "/opt/x/codex.js"]), &known).as_deref(), Some("codex"));
        assert_eq!(agent_from_cmdline(&argv(&["python3", "-u", "myhelper.py"]), &known).as_deref(), Some("myhelper"));
        assert_eq!(agent_from_cmdline(&argv(&["env", "A=1", "claude"]), &known).as_deref(), Some("claude"));
        assert_eq!(agent_from_cmdline(&argv(&["npx", "opencode@1"]), &known).as_deref(), Some("opencode"));
        assert_eq!(agent_from_cmdline(&argv(&["grep", "claude"]), &known), None);
        assert_eq!(agent_from_cmdline(&argv(&["sh", "wrapper.sh"]), &known), None);
        assert_eq!(agent_from_cmdline(&argv(&["node", "server.js"]), &known), None);
        // Subtree: root shell -> wrapper -> agent child.
        let mut table = std::collections::HashMap::new();
        let mut add = |pid, ppid, comm: &str| {
            table.insert(pid, ProcInfo { ppid, comm: comm.into() });
        };
        add(10, 1, "sh"); add(11, 10, "sh"); add(12, 11, "sh");
        add(20, 1, "sh"); add(21, 20, "sleep");
        add(30, 1, "sh");
        let cmdline = |pid: u64| match pid {
            11 => argv(&["sh", "wrapper.sh"]),
            12 => argv(&["sh", "/tmp/bin/claude"]),
            21 => argv(&["sleep", "600"]),
            _ => argv(&["sh"]),
        };
        assert_eq!(agent_in_subtree(&table, &[10], &known, &cmdline).as_deref(), Some("claude"));
        assert_eq!(agent_in_subtree(&table, &[20], &known, &cmdline), None, "unknown child");
        assert_eq!(agent_in_subtree(&table, &[30], &known, &cmdline), None, "plain shell");
        // Detected agent drives is_agent + label even when
        // the pane title is the wrapper shell.
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals[2].agent_name = Some("claude".into());
        assert!(ask_is_agent(&snap.terminals[2]));
        assert_eq!(ask_agent_label(&snap.terminals[2]), "claude");
        assert!(ask_agent_identity(&snap, &snap.terminals[2]).contains("claude \u{b7} agent"));
    }

    #[test]
    fn ask_command_picker_526() {
        let snap = hc::demo_snapshot("demo");
        // Agent heuristic + master: claude/codex agents,
        // shell not; master = first agent in shown space.
        assert!(ask_is_agent(&snap.terminals[0]));
        assert!(ask_is_agent(&snap.terminals[1]));
        assert!(!ask_is_agent(&snap.terminals[2]));
        let mut app = App::default();
        app.selected = 2;
        // Shown space follows selected (scratch, shell
        // only): no master there.
        assert!(ask_master(&app, &snap).is_none());
        app.selected = 1;
        assert_eq!(
            ask_master(&app, &snap).map(|t| t.address.as_str()),
            Some("t2"),
            "selected agent is master"
        );
        app.selected = 2;
        app.active_space = Some(terminal_space_id(&snap, &snap.terminals[0]));
        assert_eq!(
            ask_master(&app, &snap).map(|t| t.address.as_str()),
            Some("t1"),
            "first agent in space is master"
        );
        // Fuzzy + tokens + resolve/unknown/ambiguous.
        assert!(ask_fuzzy("cld", "claude").is_some());
        assert!(ask_fuzzy("zzz", "claude").is_none());
        assert_eq!(
            ask_at_tokens("@claude see @src/main.rs:10-20, ok?"),
            vec!["@claude".to_string(), "@src/main.rs:10-20".to_string()]
        );
        let chip = ask_resolve_token(&app, &snap, "@codex").unwrap();
        assert_eq!(chip.kind, AskChipKind::Agent);
        assert!(chip.identity.contains("codex \u{b7} agent"), "{}", chip.identity);
        assert!(ask_resolve_token(&app, &snap, "@nope-xyz").is_err());
        // Picker groups, cap 8, chip insert replaces token.
        app.selected = 0;
        app.active_space = None;
        let entries = ask_picker_entries(&app, &snap, "cl");
        assert!(entries.len() <= 8);
        assert!(entries.iter().any(|c| c.token == "@claude"));
        let mut line = AskLine::new(
            AskKind::Ask,
            FocusPane::Sidebar,
            0,
            InputMode::Command,
        );
        for c in "@cl".chars() {
            line.insert(c);
        }
        assert_eq!(line.at_token().unwrap().1, "@cl");
        line.replace_at_token(entries[0].clone());
        assert!(line.text.starts_with('@') && line.text.ends_with(' '));
        assert_eq!(line.chips.len(), 1);
        // Path expansion forms.
        let base = std::path::Path::new("/tmp/base");
        assert_eq!(ask_expand_path(".", base), base);
        assert_eq!(
            ask_expand_path("../x", base),
            std::path::PathBuf::from("/tmp/base/../x")
        );
        assert_eq!(
            ask_expand_path("/abs/x", base),
            std::path::PathBuf::from("/abs/x")
        );
        // Open/close returns previous mode; pill thing.
        let mut app = App::default();
        assert!(app.enter_type(&snap));
        ask_open(&mut app, &snap, AskKind::Ask);
        assert_eq!(app.mode(&snap), InputMode::Command);
        assert_eq!(app.ask_line.as_ref().unwrap().kind.thing(), "ask");
        ask_close_return(&mut app, &snap);
        assert!(app.typing(&snap), "returns to TYPE");
        // Help teaches ?ask /commands; : free, plain ?
        // is ask not help (help: /help, prefix+?, menu).
        let cfg = config::Config::default();
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("?ask"), "{help}");
        assert!(help.contains("/commands"), "{help}");
        // No space after sigil anywhere (refs #526).
        assert!(!help.contains("? ask"), "{help}");
        assert!(!help.contains("/ commands"), "{help}");
        assert!(!help.contains(": ask"), "{help}");
        assert_eq!(AskKind::Ask.sigil(), '?');
        assert_eq!(ASK_VERBS.len(), 6);
        // / picker: Agent group first (handover + helper
        // real), rtui second, fuzzy filter, no /space.
        let verbs = command_picker_entries("");
        assert_eq!(verbs[0].token, "/handover");
        assert_eq!(verbs[0].kind, AskChipKind::VerbAgent);
        assert_eq!(verbs[1].token, "/helper");
        assert_eq!(verbs[1].kind, AskChipKind::VerbAgent);
        assert!(verbs[2..]
            .iter()
            .all(|c| c.kind == AskChipKind::VerbRtui));
        assert_eq!(command_picker_entries("han")[0].token, "/handover");
        assert_eq!(command_picker_entries("hel")[0].token, "/helper");
        assert_eq!(command_picker_entries("help")[0].token, "/help");
        assert_eq!(verbs[5].token, "/config");
        assert_eq!(command_picker_entries("config")[0].token, "/config");
        assert_eq!(command_picker_entries("con")[0].token, "/config");
        assert!(command_picker_entries("space").is_empty());
        assert!(command_picker_entries("delegate").is_empty());
        assert!(verbs.len() <= 8);
    }

    #[test]
    fn config_verb_636() {
        // /config panel + direct form (refs #636 D+K1).
        let snap = hc::demo_snapshot("demo");
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-config636-main-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("rtui")).unwrap();
        std::fs::write(
            dir.join("rtui/settings.json"),
            r#"{"theme":"ink","unknown_keep":7}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("rtui/keys.json"),
            r#"{"global":{"ctrl-alt-c":"help","ctrl-alt-d":""}}"#,
        )
        .unwrap();
        let cfg = config::Config::load(&config::Overrides {
            app_home: Some(dir.join("app")),
            rtui_home: Some(dir.join("rtui")),
            ..Default::default()
        });
        let bindings = std::collections::BTreeMap::new();
        let line = |text: &str| {
            let mut l = AskLine::new(
                AskKind::Command,
                FocusPane::Pane,
                0,
                InputMode::Command,
            );
            l.text = text.to_string();
            l.cursor = l.text.chars().count();
            l
        };
        // Panel opens, Keys lines carry user + disabled.
        let mut app = App::default();
        let (close, keep, action) =
            run_command_verb(&mut app, &snap, &cfg, &bindings, &line("config"), "config");
        assert!(close.is_some() && keep.is_none() && action.is_none());
        let panel = app.config_panel.as_ref().unwrap();
        assert_eq!(panel.page, ConfigPage::Settings);
        assert!(panel
            .keys_lines
            .iter()
            .any(|l| l.contains("ctrl-alt-c") && l.contains("help")));
        assert!(panel
            .keys_lines
            .iter()
            .any(|l| l.contains("ctrl-alt-d") && l.contains("disabled")));
        assert!(panel
            .filtered_settings(&cfg)
            .iter()
            .any(|r| r.key == "theme" && r.value == "ink"));
        // Filter + cycle helpers.
        let mut panel = panel.clone();
        panel.filter = "icon".into();
        let rows = panel.filtered_settings(&cfg);
        assert_eq!(rows.len(), 1);
        assert_eq!(config_cycle_value(&rows[0], 1).as_deref(), Some("ascii"));
        assert_eq!(config_cycle_value(&rows[0], -1).as_deref(), Some("ascii"));
        // /config <key> lands filtered at the row.
        let mut app = App::default();
        run_command_verb(
            &mut app,
            &snap,
            &cfg,
            &bindings,
            &line("config theme"),
            "config",
        );
        let panel = app.config_panel.as_ref().unwrap();
        assert_eq!(panel.filter, "theme");
        assert_eq!(
            panel.filtered_settings(&cfg)[panel.sel].key,
            "theme"
        );
        // Direct set saves, preserves unknown, queues reload.
        let mut app = App::default();
        let (close, keep, action) = run_command_verb(
            &mut app,
            &snap,
            &cfg,
            &bindings,
            &line("config theme paper"),
            "config",
        );
        assert_eq!(close.as_deref(), Some("theme=paper · saved"));
        assert!(keep.is_none());
        assert_eq!(action, Some(config::Action::ReloadConfig));
        let text =
            std::fs::read_to_string(dir.join("rtui/settings.json")).unwrap();
        assert!(text.contains("\"theme\": \"paper\""), "{text}");
        assert!(text.contains("unknown_keep"), "{text}");
        // Invalid + unknown save nothing, hint allowed/closest.
        for (text_in, needle) in [
            ("config theme bogus", "allowed:"),
            ("config them paper", "closest: theme"),
            ("config colors red", "edit settings.json"),
        ] {
            let mut app = App::default();
            let (close, keep, action) = run_command_verb(
                &mut app,
                &snap,
                &cfg,
                &bindings,
                &line(text_in),
                "config",
            );
            assert!(close.is_none() && action.is_none(), "{text_in}");
            assert!(
                keep.as_deref().unwrap_or("").contains(needle),
                "{text_in}: {keep:?}"
            );
        }
        let text =
            std::fs::read_to_string(dir.join("rtui/settings.json")).unwrap();
        assert!(text.contains("\"theme\": \"paper\""), "{text}");
        // Unknown verb hint lists config.
        let mut app = App::default();
        let (_, keep, _) =
            run_command_verb(&mut app, &snap, &cfg, &bindings, &line("bogus"), "bogus");
        assert!(keep.unwrap().contains("help config"));
        // Help lists config.
        let help = help_lines(&cfg, &bindings).join("\n");
        assert!(help.contains("split/name/help/config"), "{help}");
    }

    #[test]
    fn agent_marker_551() {
        let cfg = config::Config::default();
        let ascii = config::Config {
            icons: config::IconSet::Ascii,
            ..cfg.clone()
        };
        // Icon cell: agent `◆` (ascii `@`), colour =
        // identity (refs #592); working agent never spins
        // away, plain shell keeps symbol + spinner.
        let hex = "#a78bfa";
        set_motion_phase(1);
        let working = pane_icon_span(Some(StatusKind::Working), Some(hex), &cfg).unwrap();
        assert_eq!(working.content, "\u{25c6}");
        assert_eq!(working.style.fg, Some(color(hex)));
        assert!(working.style.add_modifier.contains(Modifier::BOLD));
        let shell_working =
            pane_icon_span(Some(StatusKind::Working), None, &cfg).unwrap();
        assert_ne!(shell_working.content, "\u{25c6}");
        assert_ne!(shell_working.content, "\u{25cf}", "shell still spins");
        set_motion_phase(0);
        // Vivid identity while live/working; blocked
        // amber and error red override identity; idle is
        // dim identity, not palette dim (refs #592).
        for (kind, fg) in [
            (StatusKind::Live, Some(color(hex))),
            (StatusKind::Blocked, status_style(StatusKind::Blocked, &cfg).fg),
            (StatusKind::Idle, Some(color(hex))),
            (StatusKind::Error, status_style(StatusKind::Error, &cfg).fg),
        ] {
            let span = pane_icon_span(Some(kind), Some(hex), &cfg).unwrap();
            assert_eq!(span.content, "\u{25c6}", "{kind:?}");
            assert_eq!(span.style.fg, fg, "{kind:?}");
        }
        let idle = pane_icon_span(Some(StatusKind::Idle), Some(hex), &cfg).unwrap();
        assert!(idle.style.add_modifier.contains(Modifier::DIM));
        let no_status = pane_icon_span(None, Some(hex), &cfg).unwrap();
        assert_eq!(no_status.content, "\u{25c6}");
        assert_eq!(no_status.style.fg, Some(color(hex)));
        assert!(no_status.style.add_modifier.contains(Modifier::DIM));
        assert!(pane_icon_span(None, None, &cfg).is_none());
        assert_eq!(
            pane_icon_span(Some(StatusKind::Idle), Some(hex), &ascii).unwrap().content,
            "@"
        );
        assert_eq!(
            pane_icon_span(Some(StatusKind::Idle), None, &cfg).unwrap().content,
            "\u{25cb}",
            "plain shell unchanged"
        );
        // Pane header / status bar symbols unchanged:
        // they still draw through status_span.
        assert_eq!(status_span(StatusKind::Working, &cfg).content, "\u{25cf}");
        assert_eq!(status_span(StatusKind::Blocked, &cfg).content, "!");
        // Sidebar rows: word still shows when it fits
        // whole; custom name kept, only the icon changes.
        let text = |line: &Line| {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect::<String>()
        };
        let row = |kind, agent: Option<&str>, name, cfg: &config::Config| {
            text(&sidebar_status_line(
                "    ", kind, agent, None, name, 16, Style::default(), cfg,
            ))
        };
        assert_eq!(row(Some(StatusKind::Working), Some(hex), "a1", &cfg), "    \u{25c6} a1 working");
        assert_eq!(row(Some(StatusKind::Blocked), Some(hex), "a1", &cfg), "    \u{25c6} a1 blocked");
        assert_eq!(row(Some(StatusKind::Idle), Some(hex), "a1", &cfg), "    \u{25c6} a1");
        assert_eq!(row(Some(StatusKind::Working), Some(hex), "a1", &ascii), "    @ a1 working");
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals[0].name_override = Some("myname".into());
        assert_eq!(terminal_row_text(&snap.terminals[0], 16), "myname");
        assert_eq!(
            row(Some(StatusKind::Working), Some(hex), "myname", &cfg),
            "    \u{25c6} myname"
        );
        // Folded count suffix: `◆n` only folded + >0.
        assert_eq!(
            count_label("~/proj", 12, 2, true, cfg.icons),
            "~/proj (12) \u{25c6}2"
        );
        assert_eq!(count_label("~/proj", 12, 2, true, ascii.icons), "~/proj (12) @2");
        assert_eq!(count_label("~/proj", 12, 2, false, cfg.icons), "~/proj");
        assert_eq!(count_label("~/proj", 12, 0, true, cfg.icons), "~/proj (12)");
        let fitted = fit_label("~/proj", " (12) \u{25c6}2", 13);
        assert!(fitted.contains("\u{25c6}2"), "{fitted}");
        assert!(display_width(&fitted) <= 13, "{fitted}");
        // Agent counts plumbed into machine/space rows.
        let snap = hc::demo_snapshot("demo");
        let nodes = machine_nodes(&snap);
        assert_eq!((nodes[0].terminals, nodes[0].agents), (3, 2));
        let spaces = spaces_of(&snap);
        let agents_of = |name: &str| {
            spaces.iter().find(|sp| sp.name == name).map(|sp| sp.agents)
        };
        assert_eq!(agents_of("herdr-rtui"), Some(2));
        assert_eq!(agents_of("scratch"), Some(0));
        let sp = spaces.iter().find(|sp| sp.name == "herdr-rtui").unwrap();
        assert!(text(&space_row_line_rename(sp, true, false, 20, &cfg, None, None))
            .contains("(2) \u{25c6}2"));
        assert!(!text(&space_row_line_rename(sp, false, false, 20, &cfg, None, None))
            .contains("\u{25c6}"));
        assert!(text(&machine_row_line(&nodes[0], true, 20, Style::default(), &cfg))
            .contains("(3) \u{25c6}2"));
        assert!(!text(&machine_row_line(&nodes[0], false, 20, Style::default(), &cfg))
            .contains("\u{25c6}"));
        // Ask overlay: source → default target, @agent
        // chip updates it, no-agent wording, ascii,
        // narrow width keeps identity whole.
        let mut app = App::default();
        app.selected = 2;
        app.active_space = Some(terminal_space_id(&snap, &snap.terminals[0]));
        let mut line = AskLine::new(
            AskKind::Ask, FocusPane::Pane, 2, InputMode::Command,
        );
        assert_eq!(
            ask_overlay_title(&app, &snap, &line, &cfg, 72),
            " ?ask shell \u{2192} \u{25c6}claude\u{b7}t1 \u{b7} @ pick \u{b7} Enter send "
        );
        line.text = "@codex hi".into();
        line.chips.push(AskChip {
            kind: AskChipKind::Agent,
            token: "@codex".into(),
            identity: ask_agent_identity(&snap, &snap.terminals[1]),
            target: Some("t2".into()),
        });
        assert!(ask_overlay_title(&app, &snap, &line, &cfg, 72)
            .contains("\u{25c6}codex\u{b7}t2"));
        line.chips.clear();
        assert!(ask_overlay_title(&app, &snap, &line, &cfg, 72)
            .contains("\u{25c6}codex\u{b7}t2"), "typed @agent updates target");
        line.text.clear();
        assert!(ask_overlay_title(&app, &snap, &line, &ascii, 72)
            .contains("@claude\u{b7}t1"));
        let narrow = ask_overlay_title(&app, &snap, &line, &cfg, 40);
        assert!(narrow.contains("shell \u{2192} \u{25c6}claude\u{b7}t1"), "{narrow}");
        assert!(display_width(&narrow) <= 40, "{narrow}");
        app.active_space = None;
        assert_eq!(
            ask_overlay_title(&app, &snap, &line, &cfg, 72),
            " ?ask shell \u{2192} no agent in this space "
        );
        // Delivered text (origin only, amended) + toast
        // (both panes): exact picked shapes.
        let mut source = snap.terminals[2].clone();
        source.label = "t4 shell12".into();
        source.address = "t4".into();
        let mut target = snap.terminals[0].clone();
        target.label = "t9 shell34".into();
        target.address = "t9".into();
        target.agent_name = Some("claude".into());
        assert_eq!(
            ask_delivered_text(&snap, Some(&source), "~/proj", "why?"),
            "[ask \u{b7} shell12\u{b7}t4 \u{b7} ~/proj \u{b7} human] why?"
        );
        assert_eq!(
            ask_sent_toast(Some(&source), Some(&target), "t9"),
            "ask sent shell12 \u{2192} shell34"
        );
        // Help teaches the marker in the active icon set.
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("\u{25c6} = agent pane"), "{help}");
        let help_ascii =
            help_lines(&ascii, &std::collections::BTreeMap::new()).join("\n");
        assert!(help_ascii.contains("@ = agent pane"), "{help_ascii}");
        // Frames at 60/80/100, sidebar width 17 (default):
        // agent rows `◆`, shell row unchanged, stack
        // title list `◆`, folded `◆n`, expanded none.
        assert_eq!(cfg.sidebar_width, 17);
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-agent551-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#)
            .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |app: &App, cfg: &config::Config, width: u16| -> String {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, app, "events: demo", cfg, None, &layout, &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };
        for width in [60u16, 80, 100] {
            let all = frame(&App::default(), &cfg, width);
            assert!(all.contains("\u{25c6} claude"), "{width}:\n{all}");
            assert!(all.contains("\u{25c6} codex"), "{width}:\n{all}");
            // Plain idle shell collapses to the count
            // on its space row (refs #768).
            assert!(all.contains("scratch \u{25cb}"), "{width}:\n{all}");
            assert!(!all.contains("\u{25cb} shell"), "{width}:\n{all}");
            assert!(!all.contains("\u{25c6}2"), "{width} expanded no count:\n{all}");
        }
        // Stack title list: collapsed agent title row.
        let mut stacked = App::default();
        stacked.stack = true;
        stacked.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        let all = frame(&stacked, &cfg, 80);
        assert!(all.contains("\u{25b8} \u{25c6} codex"), "stack title:\n{all}");
        // Split pane headers keep status symbols.
        let mut split = App::default();
        split.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        let all = frame(&split, &cfg, 80);
        assert!(all.contains("t1 claude \u{25cf}"), "pane header:\n{all}");
        assert!(all.contains("t2 codex !"), "pane header:\n{all}");
        let all_ascii = frame(&App::default(), &ascii, 80);
        assert!(all_ascii.contains("@ claude"), "ascii:\n{all_ascii}");
        assert!(all_ascii.contains("scratch o"), "ascii:\n{all_ascii}");
        let mut folded = App::default();
        folded
            .folded_spaces
            .insert(terminal_space_id(&snap, &snap.terminals[0]));
        let all = frame(&folded, &cfg, 80);
        assert!(all.contains("(2) \u{25c6}2"), "folded space:\n{all}");
        let mut folded_machine = App::default();
        folded_machine.folded_machines.insert("local".into());
        let all = frame(&folded_machine, &cfg, 80);
        assert!(all.contains("(3) \u{25c6}2"), "folded machine:\n{all}");
        let mut folded_zero = App::default();
        folded_zero
            .folded_spaces
            .insert(terminal_space_id(&snap, &snap.terminals[2]));
        let all = frame(&folded_zero, &cfg, 80);
        assert!(all.contains("scratch (1)"), "folded zero:\n{all}");
        assert!(!all.contains("\u{25c6}0"), "zero agents no suffix:\n{all}");
    }

        #[test]
    fn reach_ui_592() {
        // B1 glyphs + ascii, pill/toast text, lease apply.
        let cfg = config::Config::default();
        assert_eq!(reach_glyph(false, cfg.icons), "\u{25ce}");
        assert_eq!(reach_glyph(true, cfg.icons), "\u{25c9}");
        assert_eq!(reach_glyph(false, config::IconSet::Ascii), "o");
        assert_eq!(reach_glyph(true, config::IconSet::Ascii), "*");
        let snap = hc::demo_snapshot("demo");
        let mut reaches = Vec::new();
        let t = apply_reach(&mut reaches, Some("t1".into()), "t2".into(), false, true, &snap, &cfg);
        assert!(t.unwrap().contains("\u{25ce}"), "reading toast");
        // Repeat start silent; upgrade speaks; end clears.
        assert!(apply_reach(&mut reaches, Some("t1".into()), "t2".into(), false, true, &snap, &cfg).is_none());
        let t = apply_reach(&mut reaches, Some("t1".into()), "t2".into(), true, true, &snap, &cfg);
        assert!(t.unwrap().contains("co-working"));
        assert!(reach_pill(&reaches, &snap, &cfg).unwrap().contains("\u{25c9}"));
        let t = apply_reach(&mut reaches, Some("t1".into()), "t2".into(), true, false, &snap, &cfg);
        assert!(t.unwrap().contains("done"));
        assert!(reaches.is_empty() && reach_pill(&reaches, &snap, &cfg).is_none());
        // Unknown actor honest.
        let t = apply_reach(&mut reaches, None, "t2".into(), false, true, &snap, &cfg);
        assert!(t.unwrap().starts_with("? \u{25ce}"));
        // Sidebar: reach glyph in actor colour, blocked wins.
        let line = sidebar_status_line("    ", Some(StatusKind::Idle), None, Some((false, "#f472b6")), "bash", 16, Style::default(), &cfg);
        assert!(line.spans.iter().any(|sp| sp.content.as_ref() == "\u{25ce}"));
        let line = sidebar_status_line("    ", Some(StatusKind::Blocked), Some("#f472b6"), Some((true, "#f472b6")), "bash", 16, Style::default(), &cfg);
        assert!(!line.spans.iter().any(|sp| sp.content.as_ref() == "\u{25c9}"), "blocked amber wins");
    }

#[test]
    fn agent_colour_592() {
        let cfg = config::Config::default();
        // Palette: 8 named hues, names match config
        // vocabulary, no red/amber hex in either variant.
        assert_eq!(AGENT_HUES.len(), 8);
        for (i, (name, dark, light)) in AGENT_HUES.iter().enumerate() {
            assert_eq!(*name, config::AGENT_COLOR_NAMES[i]);
            for hex in [dark, light] {
                let v = u32::from_str_radix(&hex[1..], 16).unwrap();
                let (r, g, b) = (
                    (v >> 16 & 255) as f32 / 255.0,
                    (v >> 8 & 255) as f32 / 255.0,
                    (v & 255) as f32 / 255.0,
                );
                let max = r.max(g).max(b);
                let min = r.min(g).min(b);
                let hue = if max == min {
                    0.0
                } else if max == r {
                    60.0 * ((g - b) / (max - min)).rem_euclid(6.0)
                } else if max == g {
                    60.0 * ((b - r) / (max - min) + 2.0)
                } else {
                    60.0 * ((r - g) / (max - min) + 4.0)
                };
                assert!(
                    !(hue < 15.0 || hue > 345.0 || (25.0..55.0).contains(&hue)),
                    "{name} {hex} hue {hue} reads red/amber"
                );
            }
        }
        // Two agents (demo claude/codex) get different
        // colours; plain shell gets none; assignment is
        // stable across recomputation (restart) and list
        // order.
        let snap = hc::demo_snapshot("demo");
        let map = agent_colors(&snap, &cfg);
        assert_eq!(map.len(), 2, "{map:?}");
        assert_ne!(map["t1"], map["t2"]);
        assert_eq!(map, agent_colors(&snap, &cfg));
        let mut shuffled = snap.clone();
        shuffled.terminals.reverse();
        assert_eq!(map, agent_colors(&shuffled, &cfg));
        assert!(agent_color_hex(&snap, &snap.terminals[2], &cfg).is_none());
        // Same program twice: least-used keeps them apart.
        let mut two = snap.clone();
        two.terminals[1].label = "t2 claude".into();
        let map2 = agent_colors(&two, &cfg);
        assert_ne!(map2["t1"], map2["t2"], "two claude panes differ");
        // Config override wins (named hue + hex), and a
        // named override counts as used for the others.
        let mut over = cfg.clone();
        over.agent_colors.insert("claude".into(), "violet".into());
        let map3 = agent_colors(&snap, &over);
        assert_eq!(map3["t1"], "#a78bfa");
        assert_ne!(map3["t2"], "#a78bfa");
        over.agent_colors.insert("codex".into(), "#123456".into());
        assert_eq!(agent_colors(&snap, &over)["t2"], "#123456");
        // More agents than hues: counts stay balanced
        // (least-used), never a pile on one hue.
        let mut many = snap.clone();
        many.terminals.clear();
        for i in 1..=16 {
            let mut t = snap.terminals[0].clone();
            t.address = format!("t{i}");
            t.label = format!("t{i} claude");
            many.terminals.push(t);
        }
        let map4 = agent_colors(&many, &cfg);
        let mut counts = std::collections::BTreeMap::new();
        for hex in map4.values() {
            *counts.entry(hex.clone()).or_insert(0usize) += 1;
        }
        assert_eq!(counts.len(), 8, "{counts:?}");
        assert!(counts.values().all(|&c| c == 2), "{counts:?}");
        // Blocked overrides identity in amber and pulses
        // only with motion on; motion off = steady amber.
        let hex = map["t1"].as_str();
        set_motion_phase(2);
        let blocked = pane_icon_span(Some(StatusKind::Blocked), Some(hex), &cfg).unwrap();
        assert_eq!(blocked.style.fg, status_style(StatusKind::Blocked, &cfg).fg);
        assert!(blocked.style.add_modifier.contains(Modifier::DIM), "pulse dim half");
        let still = config::Config { motion: false, ..cfg.clone() };
        let blocked_still =
            pane_icon_span(Some(StatusKind::Blocked), Some(hex), &still).unwrap();
        assert!(blocked_still.style.add_modifier.contains(Modifier::BOLD));
        assert!(!blocked_still.style.add_modifier.contains(Modifier::DIM));
        set_motion_phase(0);
        // Light theme: same agent, light variant of its hue.
        let mut light_cfg = cfg.clone();
        light_cfg.palette.background = "#ffffff".into();
        assert!(palette_is_light(&light_cfg));
        let light_map = agent_colors(&snap, &light_cfg);
        let dark_index = AGENT_HUES.iter().position(|(_, d, _)| *d == map["t1"]).unwrap();
        assert_eq!(light_map["t1"], AGENT_HUES[dark_index].2);
        assert_ne!(light_map["t1"], light_map["t2"]);
        // Helpers (maintainer decision): known agent-made
        // worktree + master in main group = dimmer master
        // family, no palette hue consumed; unknown
        // provenance / no master = own colour; override
        // wins over family.
        let mut team = snap.clone();
        team.terminals.clear();
        for i in 1..=9 {
            let mut t = snap.terminals[0].clone();
            t.address = format!("t{i}");
            t.label = format!("t{i} claude");
            team.terminals.push(t);
        }
        // t1 master (main), t2 known helper, t3..t9 others.
        let facts = |t: &hc::Entry| -> Option<AgentGitFacts> {
            match t.address.as_str() {
                "t1" => Some(("/repo/.git".into(), true, false)),
                "t2" => Some(("/repo/.git".into(), false, true)),
                _ => None,
            }
        };
        let map5 = agent_colors_with(&team, &cfg, facts);
        assert_eq!(map5["t2"], agent_family_hex(&map5["t1"], &cfg));
        assert_ne!(map5["t2"], map5["t1"]);
        let own: std::collections::BTreeSet<&String> = (1..=9)
            .filter(|i| *i != 2)
            .map(|i| &map5[&format!("t{i}")])
            .collect();
        assert_eq!(own.len(), 8, "helper consumed no hue: {map5:?}");
        // Family step is clear in dark and light, and an
        // idle helper (family + DIM) differs from idle
        // master (hue + DIM) and blocked amber.
        for c in [&cfg, &light_cfg] {
            let fam = agent_family_hex(&map5["t1"], c);
            assert_ne!(fam, map5["t1"]);
            let idle_helper =
                pane_icon_span(Some(StatusKind::Idle), Some(&fam), c).unwrap();
            assert!(idle_helper.style.add_modifier.contains(Modifier::DIM));
            assert_ne!(idle_helper.style.fg, Some(color(&map5["t1"])));
            let blocked =
                pane_icon_span(Some(StatusKind::Blocked), Some(&fam), c).unwrap();
            assert_eq!(blocked.style.fg, status_style(StatusKind::Blocked, c).fg);
        }
        // Unknown provenance (human-made worktree): own.
        let human = |t: &hc::Entry| -> Option<AgentGitFacts> {
            match t.address.as_str() {
                "t1" => Some(("/repo/.git".into(), true, false)),
                "t2" => Some(("/repo/.git".into(), false, false)),
                _ => None,
            }
        };
        let map6 = agent_colors_with(&team, &cfg, human);
        assert_ne!(map6["t2"], agent_family_hex(&map6["t1"], &cfg));
        assert!(AGENT_HUES.iter().any(|(_, d, _)| *d == map6["t2"]));
        // No master present: helper keeps own colour.
        let no_master = |t: &hc::Entry| -> Option<AgentGitFacts> {
            (t.address == "t2")
                .then(|| ("/repo/.git".into(), false, true))
        };
        let map7 = agent_colors_with(&team, &cfg, no_master);
        assert!(AGENT_HUES.iter().any(|(_, d, _)| *d == map7["t2"]));
        // Override for the helper wins over family.
        let mut over2 = cfg.clone();
        over2.agent_colors.insert("claude".into(), "violet".into());
        // All panes are claude here, so name the helper
        // pane distinctly and override by its label.
        let mut team2 = team.clone();
        team2.terminals[1].label = "t2 helperx".into();
        team2.terminals[1].agent_name = Some("helperx".into());
        over2.agent_colors.clear();
        over2.agent_colors.insert("helperx".into(), "cyan".into());
        let map8 = agent_colors_with(&team2, &over2, facts);
        assert_eq!(map8["t2"], "#22d3ee", "override wins over family");
    }

    #[test]
    fn which_key_delay_entries_and_fit() {
        let cfg = config::Config::default();
        let mut app = App::default();
        let t0 = std::time::Instant::now();
        assert!(!which_key_visible(&app, &cfg, t0));
        app.prefix_pending = true;
        app.prefix_since = Some(t0);
        // Default delay is 800 ms (refs #382 trial).
        assert_eq!(cfg.which_key_delay_ms, 800);
        assert!(!which_key_visible(&app, &cfg, t0 + Duration::from_millis(799)));
        assert!(which_key_visible(&app, &cfg, t0 + Duration::from_millis(800)));
        // Poll wake lands on the deadline, not a 250 ms tick
        // after it; once visible, no wake is chained (that
        // would busy-loop), and disabled means no wake at all.
        assert_eq!(
            which_key_wake_in(&app, &cfg, t0 + Duration::from_millis(750)),
            Some(Duration::from_millis(50))
        );
        assert_eq!(
            which_key_wake_in(&app, &cfg, t0),
            Some(Duration::from_millis(800))
        );
        assert_eq!(which_key_wake_in(&app, &cfg, t0 + Duration::from_millis(800)), None);
        assert_eq!(which_key_wake_in(&app, &cfg, t0 + Duration::from_secs(2)), None);
        let mut off = cfg.clone();
        off.which_key = false;
        assert!(!which_key_visible(&app, &off, t0 + Duration::from_secs(2)));
        assert_eq!(which_key_wake_in(&app, &off, t0), None);
        let entries = which_key_entries(&cfg, &Default::default());
        assert!(entries.iter().any(|r| r[0].contains("c")), "{entries:?}");
        assert!(!entries.iter().any(|r| r[0] == "Ctrl+g"));
        for w in [58usize, 78, 98, 118] {
            for line in which_key_rows(&entries, w, &cfg) {
                let text: String = line.spans.iter().map(|sp| sp.content.as_ref()).collect();
                assert!(display_width(&text) <= w, "w={w}: {text:?}");
            }
        }
        // Which-key states the tree model, not just "split",
        // and never a pane limit.
        assert!(
            entries.iter().any(|r| r[0] == "v / -" && r[1].contains("no limit")),
            "{entries:?}"
        );
        assert!(
            !entries.iter().any(|r| r[1].contains("panes max")),
            "{entries:?}"
        );
    }
    #[test]
    fn split_refusal_only_for_size_or_outside_tree() {
        // No pane-count limit (#293): splitting a 4-pane
        // tree again is fine at 100 cols; refusal is only
        // for a pane that cannot render at 8x4 or no pane
        // area — before anything spawns, nothing hidden.
        // A target outside the tree is NOT refused: the
        // split follows it to its own tab (refs #630).
        let area = ratatui::layout::Rect::new(0, 0, 79, 28);
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Vertical, "t3");
        tree.split("t3", SplitDir::Horizontal, "t4");
        let app = App {
            selected: 3,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            ..Default::default()
        };
        assert_eq!(
            split_refusal(&app, "t4", SplitDir::Vertical, Some(area), true, "Ctrl+B"),
            None,
            "5th pane allowed"
        );
        // Tiny area: honest size refusal, configured prefix.
        let tiny = ratatui::layout::Rect::new(0, 0, 20, 10);
        let msg = split_refusal(&app, "t4", SplitDir::Vertical, Some(tiny), true, "Ctrl+A")
            .unwrap();
        assert!(msg.contains("too small to split"), "{msg}");
        assert!(msg.contains("Ctrl+A x"), "configured prefix named: {msg}");
        assert!(!msg.contains("panes max"), "{msg}");
        // Target outside the tree: allowed beside and
        // below (refs #630) — it lands in its own tab.
        for dir in [SplitDir::Vertical, SplitDir::Horizontal] {
            assert_eq!(
                split_refusal(&app, "t9", dir, Some(area), true, "Ctrl+B"),
                None,
                "outside-tree split allowed"
            );
        }
        // …but the 8x4 size refusal still applies to it.
        let narrow = ratatui::layout::Rect::new(0, 0, 12, 10);
        let msg = split_refusal(&app, "t9", SplitDir::Vertical, Some(narrow), true, "Ctrl+B")
            .unwrap();
        assert!(msg.contains("too small to split"), "{msg}");
        // No pane area (mod fills main).
        let msg = split_refusal(&app, "t4", SplitDir::Vertical, None, true, "Ctrl+B").unwrap();
        assert!(msg.contains("no terminal pane area"), "{msg}");
        // Legacy stack flag + plain Column-10 tree
        // (refs #723): renders as one stack block, so
        // split beside AND below at 100x30 must not
        // refuse on tiny raw leaf rects.
        let legacy = PaneTree::Column((1..=10)
            .map(|i| (0.1, PaneTree::leaf(&format!("t{i}")))).collect());
        let mut app = App {
            selected: 9,
            focus_pane: FocusPane::Pane,
            split: Some(legacy),
            stack: true,
            ..Default::default()
        };
        let big = ratatui::layout::Rect::new(0, 0, 100, 30);
        for dir in [SplitDir::Vertical, SplitDir::Horizontal] {
            assert_eq!(
                split_refusal(&app, "t10", dir, Some(big), true, "Ctrl+B"),
                None, "legacy stacked split allowed {dir:?}");
        }
        // Partial stack + tiny pre-existing column
        // leaves elsewhere: splitting the huge visible
        // pane still allowed both dirs (refs #723).
        let partial = PaneTree::Row(vec![
            (0.5, PaneTree::stack(
                (1..=5).map(|i| format!("s{i}")).collect(), "s5").unwrap()),
            (0.5, PaneTree::Column((1..=9)
                .map(|i| (1.0 / 9.0, PaneTree::leaf(&format!("c{i}"))))
                .collect())),
        ]);
        let app2 = App {
            selected: 0, focus_pane: FocusPane::Pane,
            split: Some(partial), ..Default::default()
        };
        for dir in [SplitDir::Vertical, SplitDir::Horizontal] {
            assert_eq!(
                split_refusal(&app2, "s5", dir, Some(big), true, "Ctrl+B"),
                None, "tiny leaves elsewhere do not block {dir:?}");
        }
        // Collapsed stack target, tiny slot: split
        // below must refuse after title block.
        let tiny_stack = App {
            selected: 0, focus_pane: FocusPane::Pane,
            split: Some(PaneTree::stack(
                (1..=5).map(|i| format!("s{i}")).collect(), "s5").unwrap()),
            ..Default::default()
        };
        let short = ratatui::layout::Rect::new(0, 0, 100, 10);
        assert!(split_refusal(&tiny_stack, "s1",
            SplitDir::Horizontal, Some(short), true, "Ctrl+B").is_some(),
            "collapsed target tiny slot refuses");
        app.normalize_legacy_stack("t10");
        assert_eq!(app.split.as_ref().unwrap().stack_state(), StackState::All);
        assert!(app.stack_restore.is_some(), "old tree kept for unstack");
        // Help states the tree model too.
        let cfg = config::Config::default();
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("split beside/below the focused node/stack lands TYPE"), "{help}");
        assert!(!help.contains("2 panes max"), "{help}");
    }
    #[test]
    fn split_follows_visible_pane_630() {
        // refs #630 design A: splitting a visible pane
        // outside the active tab's tree follows it to
        // its tab (owning layout, else a new tab named
        // for the pane); the previous tree is preserved
        // exactly and clicking back restores it.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: ["t1", "t2", "t3", "t4", "t5", "t6", "t9", "t10"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let tree4 = || {
            let mut tree = PaneTree::leaf("t1");
            tree.split("t1", SplitDir::Vertical, "t2");
            tree.split("t2", SplitDir::Vertical, "t3");
            tree.split("t3", SplitDir::Horizontal, "t4");
            tree
        };
        let outside_app = |stack: bool| App {
            selected: 6, // t9, outside the 4-pane tree
            focus_pane: FocusPane::Pane,
            split: Some(tree4()),
            stack,
            ..Default::default()
        };
        // Unowned pane, stack on: own tab named for the
        // pane, stack kept, previous tree untouched.
        let mut app = outside_app(true);
        // Focus pane 3 of the tree first, then select
        // the outside pane: click-back must restore
        // pane 3, not the first pane (refs #630).
        app.selected = 2; // t3
        app.note_tree_focus(&snap);
        app.selected = 6; // t9, outside
        app.prepare_split(&snap, "t9");
        assert_eq!(app.tabs.len(), 2, "one new tab, no duplicate");
        assert_eq!(app.tabs[app.active_tab].name, "t9");
        assert!(app.split.is_none(), "lands single, then splits");
        assert!(app.stack, "stacked view kept");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t9"));
        let main = app.tabs.iter().find(|t| t.name == "main").unwrap();
        assert_eq!(
            main.split.as_ref().unwrap().terminals(),
            vec!["t1", "t2", "t3", "t4"],
            "previous 4-pane tree preserved exactly"
        );
        // The split itself: label `t9·2p`, honest at
        // 60/80/100 (regions never overflow the bar).
        app.split = Some(PaneTree::pair("t9", SplitDir::Vertical, "t10"));
        app.selected = 7;
        assert!(
            tab_labels(&app).iter().any(|l| l.contains("t9\u{b7}2p")),
            "{:?}",
            tab_labels(&app)
        );
        for w in [60u16, 80, 100] {
            for (x0, x1, _) in tab_regions_snap(w, &app, 2, Some(&snap), None, true, config::IconSet::Unicode) {
                assert!(x0 < x1 && x1 <= w, "w={w} region {x0}..{x1}");
            }
        }
        // Clicking back restores layout + count, focus
        // inside the tree (not the alone view).
        let main_idx = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert!(app.switch_tab(main_idx, &snap));
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1", "t2", "t3", "t4"]
        );
        assert_eq!(
            app.selected_address(&snap).as_deref(),
            Some("t3"),
            "click-back focus is the remembered pane 3"
        );
        // Owned by another layout tab: switch there, no
        // duplicate tab, split lands in that tree.
        let mut app = outside_app(false);
        app.selected = 4; // t5
        let mut shell = TabState::new("shell");
        shell.selected_address = Some("t5".into());
        shell.split = Some(PaneTree::pair("t5", SplitDir::Vertical, "t6"));
        app.tabs.push(shell);
        app.prepare_split(&snap, "t5");
        assert_eq!(app.tabs.len(), 2, "no duplicate tab");
        assert_eq!(app.tabs[app.active_tab].name, "shell");
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t5", "t6"]);
        let main = app.tabs.iter().find(|t| t.name == "main").unwrap();
        assert_eq!(main.split.as_ref().unwrap().pane_count(), 4);
        // Pin-owned pane: switch to the pin tab.
        let mut app = outside_app(false);
        app.tabs.push(TabState::pinned(config::PinnedTab {
            machine: "local".into(),
            space: "alpha".into(),
            address: "t9".into(),
            name: "shell".into(),
        }));
        app.prepare_split(&snap, "t9");
        assert_eq!(app.tabs.len(), 2, "pin tab reused");
        assert!(app.tabs[app.active_tab].pin.is_some());
        assert!(app.split.is_none());
        // Drag edge onto an outside pane: lands in its
        // new tab instead of cancelling.
        let mut app = outside_app(false);
        let msg = app.drop_drag(&snap, "t10", "t9", "right");
        assert!(msg.contains("added t10"), "{msg}");
        assert_eq!(app.tabs[app.active_tab].name, "t9");
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t9", "t10"]);
        // Pane picker add beside an outside anchor.
        let mut app = outside_app(false);
        app.pane_picker = Some((false, 8));
        let msg = app.activate_pane_picker(&snap, 8); // t10 row
        assert!(msg.contains("added t10"), "{msg}");
        assert_eq!(app.tabs[app.active_tab].name, "t9");
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t9", "t10"]);
        // Menu split rows enabled outside the tree.
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let app = outside_app(true);
        let items = menu_items(&cfg, &app, &snap, &layout);
        for label in ["split beside", "split below", "new stacked pane"] {
            let row = items.iter().find(|(l, _, _, _)| l == label).unwrap();
            assert!(row.3, "{label} enabled outside tree: {row:?}");
        }
    }
    #[test]
    fn active_tab_restore_639() {
        // refs #639: clicking the active tab (or its
        // Alt+number, same switch_tab path) restores
        // the layout when selection is outside the
        // tree; inside is a no-op; main is unchanged;
        // a gone saved pane falls back to the first
        // live tree pane.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: ["t1", "t2", "t3", "t9"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let tree3 = || {
            let mut tree = PaneTree::leaf("t1");
            tree.split("t1", SplitDir::Vertical, "t2");
            tree.split("t2", SplitDir::Horizontal, "t3");
            tree
        };
        let flagged_app = |selected: usize| {
            let mut tab = TabState::new("bronco");
            tab.flagged = true;
            tab.split = Some(tree3());
            tab.selected_address = Some("t2".into());
            App {
                tabs: vec![tab, TabState::new("main")],
                active_tab: 0,
                selected,
                focus_pane: FocusPane::Sidebar,
                split: Some(tree3()),
                ..Default::default()
            }
        };
        // Outside (t9): restore to the saved in-tree
        // pane, COMMAND in the pane, honest notice.
        let mut app = flagged_app(3);
        app.set_pane_mode("t2", InputMode::Type);
        let idx = tab_index_for_number(&app, 0).unwrap();
        assert_eq!(idx, app.active_tab, "Alt+1 is the active tab");
        assert!(app.switch_tab(idx, &snap), "active tab restores");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert_eq!(app.mode(&snap), InputMode::Command);
        assert_eq!(
            app.tab_switch_label(),
            "tab 1 bronco\u{b7}3p \u{2014} layout restored"
        );
        // Remembered in-tree focus wins over the older
        // saved selection (refs #630 tree_focus).
        let mut app = flagged_app(3);
        app.tabs[0].tree_focus = Some("t3".into());
        assert!(app.switch_tab(0, &snap));
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t3"));
        // Inside the tree: no-op, selection + focus stay.
        let mut app = flagged_app(1);
        assert!(!app.switch_tab(0, &snap), "inside-tree no-op");
        assert_eq!(app.selected, 1);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert!(app.tab_restore_notice.is_none());
        // Main with a tree, selection outside: unchanged.
        let mut app = App {
            selected: 3,
            focus_pane: FocusPane::Sidebar,
            split: Some(tree3()),
            ..Default::default()
        };
        assert!(!app.switch_tab(0, &snap), "main never restores");
        assert_eq!(app.selected, 3);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Saved + remembered panes gone: first live
        // tree pane (t1 is gone from this snapshot).
        let gone_snap = hc::Snapshot {
            terminals: ["t2", "t3", "t9"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            ..snap.clone()
        };
        let mut app = flagged_app(2);
        app.tabs[0].selected_address = Some("t1".into());
        app.tabs[0].tree_focus = Some("t1".into());
        assert!(app.switch_tab(0, &gone_snap));
        assert_eq!(
            app.selected_address(&gone_snap).as_deref(),
            Some("t2"),
            "first live tree pane"
        );
        // Single-pane pin tab: restore to the pinned
        // pane; plain single-pane tab: unchanged.
        let mut app = App {
            tabs: vec![
                TabState::pinned(config::PinnedTab {
                    machine: "local".into(),
                    space: "alpha".into(),
                    address: "t1".into(),
                    name: "shell".into(),
                }),
                TabState::new("main"),
            ],
            active_tab: 0,
            selected: 3,
            ..Default::default()
        };
        assert!(app.switch_tab(0, &snap), "pin tab restores");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t1"));
        assert!(app.tab_switch_label().contains("restored"));
        let mut app = App {
            tabs: vec![TabState::new("shell"), TabState::new("main")],
            active_tab: 0,
            selected: 3,
            ..Default::default()
        };
        app.tabs[0].selected_address = Some("t1".into());
        assert!(!app.switch_tab(0, &snap), "plain single tab unchanged");
        assert_eq!(app.selected, 3);
    }
    #[test]
    fn save_load_in_tree_repair_639() {
        // refs #639 F3 (Shawn pick A): save/load keep
        // flagged/ordinary layout tabs in-tree; main
        // exempt; pin tabs already exempt, verified.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: ["t1", "t2", "t3", "t9"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let tree3 = || {
            let mut tree = PaneTree::leaf("t1");
            tree.split("t1", SplitDir::Vertical, "t2");
            tree.split("t2", SplitDir::Horizontal, "t3");
            tree
        };
        // Stranded save does not corrupt: flagged and
        // ordinary layout tabs keep tree_focus, and
        // the persisted row is in-tree.
        for flagged in [true, false] {
            let mut tab = TabState::new("bronco");
            tab.flagged = flagged;
            tab.split = Some(tree3());
            tab.selected_address = Some("t2".into());
            tab.tree_focus = Some("t3".into());
            let mut app = App {
                tabs: vec![tab, TabState::new("main")],
                active_tab: 0,
                selected: 3, // t9, outside the tree
                split: Some(tree3()),
                ..Default::default()
            };
            app.save_tab(&snap);
            assert_eq!(
                app.tabs[0].selected_address.as_deref(),
                Some("t3"),
                "stranded save keeps tree_focus (flagged={flagged})"
            );
            let saved = app.layout_tabs(&snap);
            assert_eq!(saved[0].selected.as_deref(), Some("t3"));
        }
        // Stranded persisted row loads repaired:
        // restore fixes the row to the first leaf,
        // switching there lands in-tree.
        let mut cfg = config::Config::default();
        cfg.layout_tabs = vec![config::LayoutTab {
            name: "bronco".into(),
            selected: Some("t9".into()),
            stack: Some(false),
            split: Some(tree3().to_json()),
            restore: None,
            pin: None,
            flagged: true,
            active: false,
        }];
        let mut app = App::default();
        app.restore_layout_tabs(&cfg);
        let bronco = app.tabs.iter().position(|t| t.name == "bronco").unwrap();
        assert_eq!(
            app.tabs[bronco].selected_address.as_deref(),
            Some("t1"),
            "persisted stranded row repaired on load"
        );
        assert!(app.switch_tab(bronco, &snap));
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t1"));
        // In-session stranded load: tree_focus wins,
        // then first live leaf when that pane is gone.
        let mut tab = TabState::new("work");
        tab.split = Some(tree3());
        tab.selected_address = Some("t9".into());
        tab.tree_focus = Some("t3".into());
        let mut app = App {
            tabs: vec![TabState::new("main"), tab],
            active_tab: 0,
            selected: 3,
            ..Default::default()
        };
        assert!(app.switch_tab(1, &snap));
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t3"));
        assert_eq!(app.tabs[1].selected_address.as_deref(), Some("t3"));
        let gone_snap = hc::Snapshot {
            terminals: ["t2", "t3", "t9"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            ..snap.clone()
        };
        let mut tab = TabState::new("work");
        tab.split = Some(tree3());
        tab.selected_address = Some("t9".into());
        tab.tree_focus = Some("t1".into()); // gone
        let mut app = App {
            tabs: vec![TabState::new("main"), tab],
            active_tab: 0,
            selected: 2,
            ..Default::default()
        };
        assert!(app.switch_tab(1, &gone_snap));
        assert_eq!(
            app.selected_address(&gone_snap).as_deref(),
            Some("t2"),
            "first live leaf fallback"
        );
        // Main strand unchanged: save writes the
        // outside selection, load lands on it.
        let mut app = App {
            selected: 3,
            split: Some(tree3()),
            ..Default::default()
        };
        app.save_tab(&snap);
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t9"));
        app.selected = 0;
        app.load_tab(&snap);
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t9"));
        // Pin exempt, verified: stranded save/load and
        // a stranded persisted pin row all keep the pin.
        let pin = config::PinnedTab {
            machine: "local".into(),
            space: "alpha".into(),
            address: "t1".into(),
            name: "shell".into(),
        };
        let mut app = App {
            tabs: vec![TabState::pinned(pin.clone()), TabState::new("main")],
            active_tab: 0,
            selected: 3,
            ..Default::default()
        };
        app.save_tab(&snap);
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t1"));
        app.load_tab(&snap);
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t1"));
        let mut cfg = config::Config::default();
        cfg.layout_tabs = vec![config::LayoutTab {
            name: "local\u{b7}shell".into(),
            selected: Some("t9".into()),
            stack: Some(false),
            split: None,
            restore: None,
            pin: Some(pin),
            flagged: false,
            active: false,
        }];
        let mut app = App::default();
        app.restore_layout_tabs(&cfg);
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t1"));
    }
    #[test]
    fn mod_target_tab_641() {
        // refs #641 (whole-tab audit F1+F13): addressed
        // mod close/select/pin resolve the target
        // pane's owning tab or refuse honestly; the
        // active tab's panes are never closed/killed
        // by accident. Close is view-only (terminal
        // keeps running), as documented for the
        // approximated upstream commands.
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: ["t1", "t2", "t3", "t9", "t10"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let tree3 = || {
            let mut tree = PaneTree::leaf("t1");
            tree.split("t1", SplitDir::Vertical, "t2");
            tree.split("t2", SplitDir::Horizontal, "t3");
            tree
        };
        let pin_tab = |addr: &str, name: &str| {
            TabState::pinned(config::PinnedTab {
                machine: "local".into(),
                space: "alpha".into(),
                address: addr.into(),
                name: name.into(),
            })
        };
        // Active multi-pane flagged tab + outside pane
        // t9 in its own ordinary tab: pane.close t9
        // closes only t9's tab; the active 3-pane tree,
        // active tab, and selection are untouched.
        let mut bronco = TabState::new("bronco");
        bronco.flagged = true;
        bronco.split = Some(tree3());
        bronco.selected_address = Some("t2".into());
        let mut outside = TabState::new("outside");
        outside.selected_address = Some("t9".into());
        let mut app = App {
            tabs: vec![bronco.clone(), outside, TabState::new("main")],
            active_tab: 0,
            selected: 1, // t2, inside the active tree
            split: Some(tree3()),
            ..Default::default()
        };
        let msg = app.mod_close_pane(&snap, "t9").unwrap();
        assert!(msg.contains("view only"), "{msg}");
        assert_eq!(app.tabs.len(), 2, "only the outside tab closed");
        assert_eq!(app.tabs[app.active_tab].name, "bronco");
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1", "t2", "t3"],
            "active tree untouched"
        );
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        // tab.close t10, owned by an inactive layout
        // tab: that tab closes view-only, active stays.
        let mut work = TabState::new("work");
        work.split = Some(PaneTree::pair("t9", SplitDir::Vertical, "t10"));
        work.selected_address = Some("t10".into());
        let mut app = App {
            tabs: vec![bronco.clone(), work, TabState::new("main")],
            active_tab: 0,
            selected: 1,
            split: Some(tree3()),
            ..Default::default()
        };
        app.mod_close_tab(&snap, "t10").unwrap();
        assert_eq!(app.tabs.len(), 2);
        assert!(!app.tabs.iter().any(|t| t.name == "work"));
        assert_eq!(app.tabs[app.active_tab].name, "bronco");
        assert_eq!(app.split.as_ref().unwrap().pane_count(), 3);
        // pane.close inside an inactive tree removes
        // only that leaf; its tab keeps the rest, the
        // active tab/selection do not move.
        let mut work = TabState::new("work");
        work.split = Some(PaneTree::pair("t9", SplitDir::Vertical, "t10"));
        work.selected_address = Some("t10".into());
        work.tree_focus = Some("t10".into());
        let mut app = App {
            tabs: vec![bronco.clone(), work, TabState::new("main")],
            active_tab: 0,
            selected: 1,
            split: Some(tree3()),
            ..Default::default()
        };
        app.mod_close_pane(&snap, "t10").unwrap();
        let work = app.tabs.iter().find(|t| t.name == "work").unwrap();
        assert!(work.split.is_none(), "tree collapsed to t9 alone");
        assert_eq!(work.selected_address.as_deref(), Some("t9"));
        assert_eq!(app.tabs[app.active_tab].name, "bronco");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        // Refusals: unowned pane, main's only pane,
        // tab.close on main, unavailable slot. Nothing
        // closes in any of them.
        let mut app = App {
            tabs: vec![bronco.clone(), TabState::new("main")],
            active_tab: 0,
            selected: 1,
            split: Some(tree3()),
            ..Default::default()
        };
        let err = app.mod_close_pane(&snap, "t9").unwrap_err();
        assert!(err.contains("no tab owns"), "{err}");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.split.as_ref().unwrap().pane_count(), 3);
        let mut app = App {
            selected: 3, // t9 selected in main, no tree
            ..Default::default()
        };
        assert!(app
            .mod_close_pane(&snap, "t9")
            .unwrap_err()
            .contains("main stays"));
        assert!(app
            .mod_close_tab(&snap, "t9")
            .unwrap_err()
            .contains("main tab stays"));
        assert_eq!(app.tabs.len(), 1, "main never removed by mod close");
        let mut gone = entry("t9 shell", "t9");
        gone.status = Some("unavailable".into());
        let gone_snap = hc::Snapshot {
            terminals: vec![gone],
            ..snap.clone()
        };
        let mut app = App {
            tabs: vec![pin_tab("t9", "shell"), TabState::new("main")],
            active_tab: 1,
            ..Default::default()
        };
        assert!(app
            .mod_close_pane(&gone_snap, "t9")
            .unwrap_err()
            .contains("unavailable"));
        assert_eq!(app.tabs.len(), 2);
        // tab.select by id switches to the owning tab
        // and selects the pane there; an unowned pane
        // lands on main, not stranded on the pin tab.
        let mut work = TabState::new("work");
        work.split = Some(PaneTree::pair("t9", SplitDir::Vertical, "t10"));
        work.selected_address = Some("t9".into());
        let mut app = App {
            tabs: vec![pin_tab("t1", "shell"), work, TabState::new("main")],
            active_tab: 0,
            selected: 0,
            ..Default::default()
        };
        let msg = app.mod_tab_select(&snap, 4).unwrap(); // t10
        assert!(msg.contains("work"), "{msg}");
        assert_eq!(app.tabs[app.active_tab].name, "work");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t10"));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert_eq!(app.mode(&snap), InputMode::Command);
        let mut app = App {
            tabs: vec![pin_tab("t1", "shell"), TabState::new("main")],
            active_tab: 0,
            selected: 0,
            ..Default::default()
        };
        app.mod_tab_select(&snap, 3).unwrap(); // t9, unowned
        assert_eq!(app.tabs[app.active_tab].name, "main");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t9"));
        // terminal.pin acts on the addressed pane:
        // pinning t9 while the t1 pin tab is active
        // keeps t1 pinned and does not switch tabs;
        // unpinning t1 while t9's pin is active removes
        // only t1's pin.
        let mut app = App {
            tabs: vec![pin_tab("t1", "shell"), TabState::new("main")],
            active_tab: 0,
            selected: 0,
            ..Default::default()
        };
        app.mod_set_pinned(&snap, 3, true).unwrap(); // pin t9
        assert_eq!(app.pinned_tabs().len(), 2, "both pins exist");
        assert!(app
            .pinned_tabs()
            .iter()
            .any(|p| p.address == "t1"));
        assert_eq!(
            app.tabs[app.active_tab].pin.as_ref().unwrap().address,
            "t1",
            "active pin unchanged, no tab switch"
        );
        assert_eq!(app.selected, 0, "selection not stolen");
        // Already-state is a no-op, not a toggle.
        app.mod_set_pinned(&snap, 3, true).unwrap();
        assert_eq!(app.pinned_tabs().len(), 2);
        let t9_pin = app
            .tabs
            .iter()
            .position(|t| {
                t.pin.as_ref().is_some_and(|p| p.address == "t9")
            })
            .unwrap();
        assert!(app.switch_tab(t9_pin, &snap));
        app.mod_set_pinned(&snap, 0, false).unwrap(); // unpin t1
        assert_eq!(app.pinned_tabs().len(), 1);
        assert_eq!(app.pinned_tabs()[0].address, "t9");
        assert_eq!(
            app.tabs[app.active_tab].pin.as_ref().unwrap().address,
            "t9",
            "active pin survives addressed unpin of another"
        );
        // space.select by id force-leaves the pin tab
        // like the index route.
        let mut beta = entry("t9 shell", "t9");
        beta.cwd = Some("/tmp/beta".into());
        let mut alpha = entry("t1 shell", "t1");
        alpha.cwd = Some("/tmp/alpha".into());
        let space_snap = hc::Snapshot {
            terminals: vec![alpha, beta],
            ..snap.clone()
        };
        let beta_id = terminal_space_id(&space_snap, &space_snap.terminals[1]);
        let mut app = App {
            tabs: vec![pin_tab("t1", "shell"), TabState::new("main")],
            active_tab: 0,
            selected: 0,
            zoom: Some(FocusPane::Sidebar),
            ..Default::default()
        };
        assert!(app.mod_space_select(&space_snap, &beta_id));
        assert_eq!(app.tabs[app.active_tab].name, "main", "left the pin");
        assert_eq!(
            app.selected_address(&space_snap).as_deref(),
            Some("t9")
        );
        assert!(app.zoom.is_none());
        assert_eq!(app.focus_pane, FocusPane::Pane);
        // Space id forms: exact dir, machine/dir, and
        // the mod spaces() folder form resolve; an
        // ambiguous folder basename refuses.
        let spaces = vec![
            SpaceId::dir("local", "/tmp/alpha", "/t/alpha"),
            SpaceId::dir("local", "/tmp/beta", "/t/beta"),
            SpaceId::dir("local", "/work/beta", "/w/beta"),
        ];
        assert_eq!(
            App::resolve_mod_space(&spaces, "/tmp/beta").unwrap(),
            spaces[1]
        );
        assert_eq!(
            App::resolve_mod_space(&spaces, "local/alpha").unwrap(),
            spaces[0]
        );
        assert!(App::resolve_mod_space(&spaces, "beta")
            .unwrap_err()
            .contains("ambiguous"));
        assert!(App::resolve_mod_space(&spaces, "nope")
            .unwrap_err()
            .contains("unknown space"));
    }
    #[test]
    fn tab_label_follows_split_panes() {
        // The tab label follows the panes: `·Np` while
        // split, gone once the last split pane closes;
        // inactive tabs keep their own marker.
        let mut app = App::default();
        assert_eq!(tab_labels(&app), vec!["\u{2691} \u{256d} main \u{256e}".to_string()]);
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        assert_eq!(
            tab_labels(&app),
            vec!["\u{2691} \u{256d} main\u{b7}2p \u{256e}".to_string()]
        );
        assert_eq!(app.tab_label(), "tab 1/1 main \u{b7} 2 panes");
        // Frame: the marker is in the drawn tab bar at 80 cols.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-split-label-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let top: String = (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect();
        assert!(top.contains("t1\u{b7}local\u{b7}claude\u{b7}2p"), "main identity full, never folded: {top:?}");
        // Closing the split removes the marker everywhere.
        app.split = None;
        assert_eq!(tab_labels(&app), vec!["\u{2691} \u{256d} main \u{256e}".to_string()]);
        assert_eq!(app.tab_label(), "tab 1/1 main");
        // Inactive tab with its own split keeps its marker.
        app.tabs.push(TabState::new("shell"));
        app.tabs[1].split = Some(PaneTree::pair("t1", SplitDir::Horizontal, "t2"));
        let labels = tab_labels(&app);
        assert!(!labels[0].contains("2p"), "{labels:?}");
        assert!(labels[1].contains("shell\u{b7}2p"), "{labels:?}");
    }
    use super::*;
    #[test]
    fn hc_request_allowlist_and_caps() {
        // Typed allowlist only; unverified/unknown rejected.
        for bad in [
            r#"{"method":"machine.exec","params":{}}"#,
            r#"{"method":"network.invite.create","params":{}}"#,
            r#"{"method":"terminal.send","params":{"terminal":"t1","text":"x"}}"#,
            r#"{"method":"terminal.run","params":{"argv":["sh"],"machine":"box"}}"#,
            r#"{"method":"terminal.run","params":{}}"#,
            r#"{"method":"terminal.run","params":{"argv":[],"line":"sh"}}"#,
            r#"{"method":"terminal.read","params":{"terminal":"t1","lines":1001}}"#,
            r#"{"method":"terminal.wait","params":{}}"#,
            r#"{"method":"terminal.list","params":{"extra":1}}"#,
        ] {
            assert!(validate_hc_request(bad).is_err(), "{bad}");
        }
        let (m, p, t) = validate_hc_request(
            r#"{"method":"terminal.run","params":{"argv":["sh","-c","true"],"labels":{"job":"x"}}}"#,
        )
        .unwrap();
        assert_eq!(m, "terminal.run");
        assert_eq!(p["argv"][0], "sh");
        assert_eq!(t, 15_000);
        // Timeout asks clamp to the per-method cap.
        let (_, _, t) = validate_hc_request(
            r#"{"method":"terminal.wait","params":{"terminal":"t1"},"timeout_ms":9999999}"#,
        )
        .unwrap();
        assert_eq!(t, 300_000);
        let (_, _, t) = validate_hc_request(
            r#"{"method":"terminal.read","params":{"terminal":"t1"},"timeout_ms":50}"#,
        )
        .unwrap();
        assert_eq!(t, 50);
        // Result size cap rejects, never truncates silently.
        let big = serde_json::json!({"text": "x".repeat(HC_RESULT_CAP)});
        assert!(cap_hc_result(&big).unwrap_err().contains("cap"));
        assert!(cap_hc_result(&serde_json::json!({"ok": true})).is_ok());
        // Demo execution rejects clearly.
        let job = HostRequestJob {
            target: RequestTarget::Dock { generation: 1 },
            request: ratatui_shell::HostRequest {
                id: 1,
                op: "hc".into(),
                params: r#"{"method":"terminal.list","params":{}}"#.into(),
            },
            socket: None,
            live: false,
            workdir: None,
            worktree_root: PathBuf::new(),
            llm_config_path: PathBuf::new(),
            hc_binary: None,
            checking: false,
            web: None,
        };
        assert!(execute_host_request(&job)
            .unwrap_err()
            .contains("not available in demo"));
        // Worktree op: same demo gate; unknown ops rejected.
        let wt_job = HostRequestJob {
            target: RequestTarget::Dock { generation: 1 },
            request: ratatui_shell::HostRequest {
                id: 2,
                op: "worktree".into(),
                params: r#"{"action":"list","params":{}}"#.into(),
            },
            socket: None,
            live: false,
            workdir: None,
            worktree_root: PathBuf::new(),
            llm_config_path: PathBuf::new(),
            hc_binary: None,
            checking: false,
            web: None,
        };
        assert!(execute_host_request(&wt_job)
            .unwrap_err()
            .contains("herdr.worktree is not available in demo"));
        let llm_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 4,
                op: "llmComplete".into(),
                params: r#"{"params":{"prompt":"x"}}"#.into(),
            },
            ..wt_job.clone()
        };
        assert!(execute_host_request(&llm_job)
            .unwrap_err()
            .contains("herdr.llmComplete is not available in demo"));
        // Exec op: demo gate rejects and never spawns;
        // live runs argv-only and resolves the result JSON.
        let exec_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 5,
                op: "exec".into(),
                params: r#"{"command":"echo","args":["hi;there"],"options":{"cwd":null,"on":null,"timeout":null}}"#.into(),
            },
            ..wt_job.clone()
        };
        assert!(execute_host_request(&exec_job)
            .unwrap_err()
            .contains("herdr.exec is not available in demo"));
        // Live echo is Unix-only here (Windows has no
        // echo.exe); the exec host tests cover the rest.
        #[cfg(unix)]
        {
            let exec_live = HostRequestJob {
                live: true,
                workdir: Some(std::env::temp_dir()),
                ..exec_job
            };
            let out = execute_host_request(&exec_live).unwrap();
            assert!(out.contains(r#""code":0"#), "{out}");
            assert!(out.contains("hi;there"), "{out}");
        }
        #[cfg(not(unix))]
        let _ = exec_job;
        let bad_job = HostRequestJob {
            request: ratatui_shell::HostRequest {
                id: 3,
                op: "bogus".into(),
                params: "{}".into(),
            },
            ..wt_job
        };
        assert!(execute_host_request(&bad_job)
            .unwrap_err()
            .contains("unknown host request op"));
    }

    #[test]
    fn notify_rate_limit_coalesces_and_osc9_sanitizes() {
        let mut limiter = NotifyLimiter::default();
        let t0 = std::time::Instant::now();
        assert_eq!(
            limiter.admit("done", "job 1", t0).as_deref(),
            Some("notify: done — job 1")
        );
        // Inside the window: coalesced, not shown.
        assert!(limiter
            .admit("done", "job 2", t0 + Duration::from_millis(100))
            .is_none());
        assert!(limiter
            .admit("done", "job 3", t0 + Duration::from_millis(200))
            .is_none());
        // After the window: shown with the coalesced count.
        assert_eq!(
            limiter
                .admit("done", "job 4", t0 + NOTIFY_WINDOW)
                .as_deref(),
            Some("notify: done — job 4 (+2 coalesced)")
        );
        // Mod text cannot inject escapes into OSC 9.
        let esc = osc9_notify("a\x1b]52;c;evil\x07", "b\nc");
        // Only our own ESC/BEL survive; the payload text is
        // inert inside the OSC 9 string.
        assert_eq!(esc.matches('\x1b').count(), 1, "{esc:?}");
        assert_eq!(esc.matches('\x07').count(), 2, "{esc:?}");
    }

    /// Mock hc socket through the real dispatcher: submit a
    /// typed request, worker executes rpc_call, result
    /// returns on mpsc tagged with the target generation.
    #[cfg(unix)]
    #[test]
    fn dispatcher_mock_hc_socket_round_trip() {
        use std::io::{BufRead, BufReader, Write};
        use std::os::unix::fs::PermissionsExt;
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir()
            .join(format!("rtui-dispatch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        let path = dir.join("hc.sock");
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let req: serde_json::Value =
                serde_json::from_str(&line).unwrap();
            assert_eq!(req["method"], "terminal.list");
            writeln!(
                stream,
                "{}",
                serde_json::json!({"jsonrpc":"2.0","id":1,
                    "result":{"terminals":[{"address":"t1"}]}})
            )
            .unwrap();
        });
        let snap = hc::Snapshot {
            source: "hc connected (mock)".into(),
            live: true,
            terminals: Vec::new(),
            machines: Vec::new(),
            socket: Some(path),
            diagnostic: Vec::new(),
            hc_missing: false, stale: false,
        };
        let mut dispatcher = HostRequestDispatcher::new();
        dispatcher
            .submit(
                RequestTarget::Dock { generation: 7 },
                ratatui_shell::HostRequest {
                    id: 42,
                    op: "hc".into(),
                    params: r#"{"method":"terminal.list","params":{}}"#
                        .into(),
                },
                snap.socket.clone(),
                snap.live,
                None,
                PathBuf::new(),
                PathBuf::new(),
                None,
                None,
            )
            .map_err(|_| "submit rejected")
            .unwrap();
        let deadline =
            std::time::Instant::now() + Duration::from_secs(5);
        let done = loop {
            let mut done = dispatcher.drain_done();
            if !done.is_empty() {
                break done.remove(0);
            }
            assert!(std::time::Instant::now() < deadline, "no result");
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(done.id, 42);
        assert_eq!(
            done.target,
            RequestTarget::Dock { generation: 7 }
        );
        assert!(done.result.unwrap().contains("\"t1\""));
        assert_eq!(dispatcher.outstanding, 0);
        server.join().unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }


    #[test]
    fn keybinding_dispatch_consumes_key_83() {
        // #83: a dispatched binding consumes the key; only an
        // unbound key falls through to built-in/selection/Ctrl+C.
        use config::Action;
        let bindings: std::collections::BTreeMap<config::Chord, Action> = [
            ("alt-down", Action::SelectNext),
            ("alt-j", Action::SelectNext),
            ("q", Action::Help),
            ("enter", Action::Refresh),
            ("ctrl-c", Action::Help),
            ("prefix+]", Action::Mod("changelog_next".into())),
            ("prefix+j", Action::SelectNext),
            ("ctrl+b", Action::Help),
        ]
        .into_iter()
        .map(|(spec, a)| (config::parse_chord(spec).unwrap(), a))
        .collect();
        let lookup = |c: &config::Chord| bindings.get(c).cloned();
        let prefix = config::parse_chord("ctrl+b").unwrap();
        let resolve = |spec: &str, pending: bool, focused: bool| {
            resolve_key_dispatch(
                &config::parse_chord(spec).unwrap(),
                pending,
                focused,
                &prefix,
                true,
                lookup,
            )
        };
        // Guide examples: exactly one action, no fallthrough.
        assert_eq!(resolve("alt-down", false, false), KeyDispatch::Action(Action::SelectNext));
        assert_eq!(resolve("alt-j", false, false), KeyDispatch::Action(Action::SelectNext));
        assert_eq!(resolve("q", false, false), KeyDispatch::Action(Action::Help));
        assert_eq!(resolve("enter", false, false), KeyDispatch::Action(Action::Refresh));
        // Ctrl+C remap wins over selection-copy.
        assert_eq!(resolve("ctrl-c", false, false), KeyDispatch::Action(Action::Help));
        assert_eq!(resolve("ctrl-c", false, true), KeyDispatch::Action(Action::Help));
        // Prefix sequences consume, bound or not.
        assert!(matches!(resolve("]", true, false), KeyDispatch::Action(_)));
        assert_eq!(resolve("j", true, false), KeyDispatch::Action(Action::SelectNext));
        assert!(matches!(resolve("z", true, false), KeyDispatch::Consumed(_)));
        // Explicit binding for the prefix chord itself wins
        // over entering prefix mode.
        assert_eq!(resolve("ctrl+b", false, false), KeyDispatch::Action(Action::Help));
        // Prefix key with no explicit binding enters prefix mode.
        assert_eq!(
            resolve_key_dispatch(&prefix, false, false, &prefix, true, |_| None),
            KeyDispatch::Prefix
        );
        // Unbound keys fall through; plain typing while focused
        // is never stolen, ctrl/alt chords still dispatch.
        assert_eq!(resolve("j", false, false), KeyDispatch::Fallthrough);
        assert_eq!(resolve("q", false, true), KeyDispatch::Fallthrough);
        assert_eq!(resolve("alt-j", false, true), KeyDispatch::Action(Action::SelectNext));
        // Event chords normalize like specs: shifted glyph and
        // uppercase imply shift, with or without SHIFT reported.
        let ev = |code: KeyCode, mods: KeyModifiers| {
            chord_for_key(&crossterm::event::KeyEvent::new(code, mods)).unwrap()
        };
        assert_eq!(
            ev(KeyCode::Char('}'), KeyModifiers::NONE),
            config::parse_chord("shift-]").unwrap()
        );
        assert_eq!(
            ev(KeyCode::Char('?'), KeyModifiers::SHIFT),
            config::parse_chord("prefix+?").map(|mut c| { c.prefix = false; c }).unwrap()
        );
        assert_eq!(
            ev(KeyCode::Char('Q'), KeyModifiers::SHIFT),
            config::parse_chord("shift-q").unwrap()
        );
        assert_eq!(
            ev(KeyCode::Down, KeyModifiers::ALT),
            config::parse_chord("alt-down").unwrap()
        );
    }

    #[test]
    fn focus_locked_dispatch_163() {
        // Start Focus = Pane with a terminal, Sidebar without.
        let mut app = App::default();
        app.start_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.start_focus(true, 0);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        app.start_focus(false, 0);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        // Spatial hjkl, right dock (#195):
        // Sidebar | Pane | Mod.
        let mut app = App::default();
        app.start_focus(true, 3);
        assert!(app.focus_spatial(FocusDir::Right, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert!(!app.focus_spatial(FocusDir::Left, true, 3, ModDock::Right));
        assert!(app.focus_spatial(FocusDir::Right, true, 3, ModDock::Right));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        // No mod dock: Sidebar <-> Pane only, Mod unreachable.
        assert!(!app.focus_spatial(FocusDir::Right, true, 3, ModDock::Hidden));
        assert!(app.focus_spatial(FocusDir::Left, true, 3, ModDock::Hidden));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Bottom dock: Pane Down -> Mod, Mod Up -> Pane.
        app.focus_pane = FocusPane::Pane;
        assert!(app.focus_spatial(FocusDir::Down, true, 3, ModDock::Bottom));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(app.focus_spatial(FocusDir::Up, true, 3, ModDock::Bottom));
        assert_eq!(app.focus_pane, FocusPane::Pane);
        // Lock: essential Ctrl+g only, single chord.
        assert_eq!(
            config::essential_lock_action(&config::parse_chord("ctrl+g").unwrap()),
            Some(config::Action::LockedToggle)
        );
        assert_eq!(
            config::builtin_prefix_action(
                &config::parse_chord("prefix+g").unwrap(), true, &Default::default()),
            None
        );
        // prefix+prefix = SendPrefix; prefix+Esc with no
        // binding cancels; unknown prefix key is consumed.
        let prefix = config::parse_chord("ctrl+b").unwrap();
        assert_eq!(
            resolve_key_dispatch(&prefix, true, true, &prefix, true, |_| None),
            KeyDispatch::Action(config::Action::SendPrefix)
        );
        let esc = config::parse_chord("esc").unwrap();
        assert_eq!(
            resolve_key_dispatch(&esc, true, true, &prefix, true, |_| None),
            KeyDispatch::PrefixCancel
        );
        let z = config::parse_chord("z").unwrap();
        assert!(matches!(
            resolve_key_dispatch(&z, true, true, &prefix, true, |_| None),
            KeyDispatch::Consumed(_)
        ));
        // Core lookup beats a mod binding for the same chord:
        // prefix+tab is FocusNext, not mod select_next.
        let tab = config::parse_chord("tab").unwrap();
        let core = |c: &config::Chord| {
            config::builtin_prefix_action(c, true, &Default::default())
        };
        assert_eq!(
            resolve_key_dispatch(&tab, true, true, &prefix, true, core),
            KeyDispatch::Action(config::Action::FocusNext)
        );
    }

    #[test]
    fn input_draft_per_terminal_104() {
        // #104: a draft typed for one terminal must never be submitted
        // to another; switching away stashes it, switching back
        // restores it (with its cursor).
        let snap = hc::demo_snapshot("test");
        assert!(snap.terminals.len() >= 2);
        let mut app = App::default();
        app.selected = 0;
        app.sync_input_draft(&snap);
        assert!(app.focus(snap.terminals.len()));
        app.input = "echo for t1".into();
        app.input_cursor = app.input.chars().count();
        // Selection moves to the second terminal (click / j / refresh):
        // the t1 draft is stashed, t2 starts empty, Enter sends nothing.
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "");
        assert_eq!(app.submit(), Some(String::new()));
        app.input = "ls".into();
        app.input_cursor = 2;
        // Back to t1: its own draft and cursor return, not t2's.
        app.selected = 0;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "echo for t1");
        assert_eq!(app.input_cursor, "echo for t1".chars().count());
        // t2 kept its own draft, and submitting it sends only that.
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "ls");
        assert_eq!(app.submit().as_deref(), Some("ls"));
        // A submitted draft does not resurrect on switching back.
        app.selected = 0;
        app.sync_input_draft(&snap);
        app.selected = 1;
        app.sync_input_draft(&snap);
        assert_eq!(app.input, "");
    }

    #[test]
    fn esc_clears_sidebar_filter_151() {
        // #151/#349: sidebar Esc clears machine focus +
        // active space instead of quitting; no-op when
        // neither is set. Focus folds unfold too.
        let mut app = App::default();
        assert!(!app.clear_sidebar_filter());
        app.machine_focus = true;
        app.folded_machines.insert("box".into());
        app.active_space = Some(SpaceId::new("local", "ws-1"));
        assert!(app.clear_sidebar_filter());
        assert!(!app.machine_focus);
        assert!(app.folded_machines.is_empty());
        assert_eq!(app.active_space, None);
        assert!(!app.clear_sidebar_filter(), "second Esc is a no-op");
    }

    #[test]
    fn paste_inserts_text_never_keys_84() {
        // #84: pasted newlines/tabs must not submit, steal
        // focus, or move selection — text lands in the line.
        let mut app = App::default();
        // Unfocused: refused, nothing inserted.
        assert_eq!(app.paste("echo first\necho second\tmore\n"), (0, false));
        assert!(app.input.is_empty());
        assert!(app.focus(3));
        let (n, truncated) = app.paste("echo first\necho second\tmore\n");
        assert!(!truncated);
        assert_eq!(app.input, "echo first echo second more ");
        assert_eq!(n, app.input.chars().count());
        assert_eq!(app.input_cursor, n);
        assert!(app.focused(), "paste does not change focus");
        assert_eq!(app.selected, 0, "paste does not move selection");
        // Control chars (ESC etc.) are dropped, not executed.
        app.kill_line();
        app.paste("a\u{1b}[31mb\u{7}c");
        assert_eq!(app.input, "a[31mbc");
        // Insert at cursor, mid-line.
        app.cursor_home();
        app.move_cursor(1);
        app.paste("XY");
        assert_eq!(app.input, "aXY[31mbc");
        // Paste bomb is capped and reported truncated.
        app.kill_line();
        let (n, truncated) = app.paste(&"x".repeat(20_000));
        assert!(truncated);
        assert_eq!(n, 16_384);
        assert_eq!(app.input.chars().count(), 16_384);
    }

    #[test]
    fn terminal_guard_restores_once_84() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        fn count() {
            CALLS.fetch_add(1, Ordering::SeqCst);
        }
        // Normal path: explicit restore, drop is a no-op.
        let mut guard = TerminalGuard { restore: count, armed: true };
        guard.restore_now();
        guard.restore_now();
        drop(guard);
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        // Partial setup / panic unwind: drop alone restores.
        let result: Result<(), String> = (|| {
            let _guard = TerminalGuard { restore: count, armed: true };
            Err("setup failed after alternate screen".to_string())
        })();
        assert!(result.is_err());
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        // restore_terminal with nothing active is a no-op
        // (panic hook + guard both attempt; first wins).
        TERMINAL_ACTIVE.store(false, Ordering::SeqCst);
        restore_terminal();
        assert!(!TERMINAL_ACTIVE.load(Ordering::SeqCst));
    }

    #[test]
    fn bad_color_never_panics_84() {
        assert_eq!(color("#12345é"), Color::Reset);
        assert_eq!(color("red"), Color::Reset);
        assert_eq!(color("#39ff14"), Color::Rgb(0x39, 0xff, 0x14));
    }

    fn entry(label: &str, address: &str) -> hc::Entry {
        hc::Entry {
            label: label.into(),
            detail: String::new(),
            address: address.into(),
            output: Vec::new(),
            cwd: None,
            root_cwd: None,
            name_override: None,
            status: None,
            machine: None,
            space: None,
        space_id: None,
        read_error: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
        }
    }

    #[test]
    fn space_is_machine_plus_exact_dir_497() {
        // #497: same dir = one space (labels ignored),
        // subdir = another space, same dir on another
        // machine = another space, root cwd beats launch
        // cwd (cd moves the pane), no dir = legacy name.
        let mut a = entry("t1 a", "t1");
        a.cwd = Some("/tmp/proj".into());
        a.space = Some("old-instance-name".into());
        a.space_id = Some("s-aaa".into());
        let mut b = entry("t2 b", "t2");
        b.cwd = Some("/tmp/proj".into());
        b.space_id = Some("s-bbb".into());
        let mut sub = entry("t3 c", "t3");
        sub.cwd = Some("/tmp/proj/src".into());
        let mut remote = entry("box/t1 d", "box/t1");
        remote.cwd = Some("/tmp/proj".into());
        let mut moved = entry("t4 e", "t4");
        moved.cwd = Some("/tmp/proj".into());
        moved.root_cwd = Some("/tmp/other".into());
        let mut legacy = entry("t5 f", "t5");
        legacy.space = Some("scratch".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![a, b, sub, remote, moved, legacy];
        snap.machines = Vec::new();
        let spaces = spaces_of(&snap);
        // local /tmp/proj (2), /tmp/proj/src, /tmp/other,
        // legacy scratch, box /tmp/proj = 5 spaces.
        assert_eq!(spaces.len(), 5, "{spaces:?}");
        let proj = spaces
            .iter()
            .find(|sp| sp.id.machine == "local"
                && sp.id.dir.as_deref() == Some("/tmp/proj"))
            .unwrap();
        assert_eq!(proj.terminals, 2);
        assert_eq!(proj.name, "/t/proj");
        assert!(spaces.iter().any(|sp| sp.id.machine == "box"
            && sp.id.dir.as_deref() == Some("/tmp/proj")));
        assert!(spaces.iter().any(|sp| sp.id.dir.as_deref()
            == Some("/tmp/other")));
        assert!(spaces.iter().any(|sp| sp.id.dir.is_none()
            && sp.name == "scratch"));
        // Inherit: dir origin needs no labels; legacy
        // origin adopts an instance.
        let (inst, _name, adopt) =
            inherit_space_identity(&snap, &snap.terminals[0]);
        assert_eq!(inst, None);
        assert!(adopt.is_empty());
        let (inst2, name2, adopt2) =
            inherit_space_identity(&snap, &snap.terminals[5]);
        assert!(hc::valid_space_id(inst2.as_deref().unwrap()));
        assert_eq!(name2, "scratch");
        assert_eq!(adopt2, vec!["t5".to_string()]);
    }

    #[test]
    fn fish_label_497() {
        let home = Some("/home/u");
        assert_eq!(fish_label("/home/u/projects/herdr-rtui/src", home), "~/p/h/src");
        assert_eq!(fish_label("/home/u", home), "~");
        assert_eq!(fish_label("/home/u/.config/herdr", home), "~/.c/herdr");
        assert_eq!(fish_label("/", home), "/");
        assert_eq!(fish_label("/tmp/proj", home), "/t/proj");
        assert_eq!(fish_label("/srv/proj", None), "/s/proj");
        // Home prefix must be a path boundary.
        assert_eq!(fish_label("/home/ux/proj", home), "/h/u/proj");
    }

    #[test]
    fn sidebar_door_and_idle_collapse_768() {
        // Singular counts drop the number (refs #768).
        assert_eq!(summary_count("\u{25c6}", 0), "");
        assert_eq!(summary_count("\u{25c6}", 1), "\u{25c6}");
        assert_eq!(summary_count("\u{25cb}", 2), "\u{25cb}2");
        assert_eq!(summary_count("!", 1), "!");
        let cfg = config::Config::default();
        assert_eq!(
            count_label("~/proj", 3, 1, true, cfg.icons),
            "~/proj (3) \u{25c6}",
            "folded agent count singular too"
        );

        let base = std::env::temp_dir().join(format!(
            "rtui-sidebar-door-768-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("proj");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n")
            .unwrap();
        let admin = repo.join(".git/worktrees/fix");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/fix-x\n")
            .unwrap();
        std::fs::write(admin.join("commondir"), "../..\n").unwrap();
        let wt = base.join("proj-fix");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", admin.display()),
        )
        .unwrap();
        let notes = base.join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        let mk = |label: &str,
                  addr: &str,
                  cwd: &std::path::Path,
                  status: &str| {
            let mut t = entry(label, addr);
            t.cwd = Some(cwd.to_string_lossy().into_owned());
            t.status = Some(status.into());
            t
        };
        let mut agent = mk("t1 claude", "t1", &repo, "working");
        agent.agent_name = Some("claude".into());
        let mut renamed = mk("t5 shell", "t5", &wt, "idle");
        renamed.name_override = Some("keep".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![
            agent,
            mk("t2 shell", "t2", &repo, "idle"),
            mk("t3 shell", "t3", &repo, "idle"),
            mk("t4 shell", "t4", &wt, "blocked"),
            renamed,
            mk("t6 shell", "t6", &notes, "idle"),
        ];
        snap.machines = Vec::new();
        let mut app = App::default();
        let spaces = app.spaces(&snap);
        let proj_idx = spaces
            .iter()
            .position(|sp| sp.id.repo.is_some())
            .unwrap();
        let proj = spaces[proj_idx].clone();

        // Counts partition the bucket; plain panes are
        // the collapsed ones.
        let main_counts =
            bucket_counts(&app, &snap, &proj.id, Some(&proj.groups[0].key));
        assert_eq!(
            main_counts,
            PaneCounts { agents: 1, idle: 2, attention: 0, collapsed: 2, expanded: false }
        );
        assert_eq!(
            summary_suffix(&main_counts, cfg.icons),
            " \u{25c6} \u{25cb}2"
        );
        let mut ascii = cfg.clone();
        ascii.icons = config::IconSet::Ascii;
        assert_eq!(summary_suffix(&main_counts, ascii.icons), " @ o2");
        assert_eq!(
            summary_suffix(
                &PaneCounts { agents: 1, idle: 0, attention: 1, collapsed: 0, expanded: false },
                cfg.icons
            ),
            "",
            "nothing collapsed: no suffix duplicating news rows"
        );
        let fix_counts =
            bucket_counts(&app, &snap, &proj.id, Some(&proj.groups[1].key));
        assert_eq!(
            fix_counts,
            PaneCounts { agents: 0, idle: 1, attention: 1, collapsed: 0, expanded: false },
            "blocked + renamed keep rows, nothing collapsed"
        );

        // Rows: news only (working agent, blocked,
        // renamed); idle shells t2/t3/t6 have no row.
        let rows = sidebar_rows(&snap, &app);
        for i in [0, 3, 4] {
            assert!(rows.contains(&SidebarRow::Terminal(i)), "t{} row", i + 1);
        }
        for i in [1, 2, 5] {
            assert!(!rows.contains(&SidebarRow::Terminal(i)), "t{} collapsed", i + 1);
        }
        assert_eq!(main_counts.total(), 3);
        assert!(pane_is_news(&app, &snap, 3));
        assert!(!pane_is_news(&app, &snap, 1));

        // Branch row text: counts whole, name ellipsizes
        // first at narrow width; hover vivid, cursor fill.
        let text = |line: &Line| -> String {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect()
        };
        let line = group_row_line(
            &proj.groups[0], false, 20, &cfg,
            Some(&main_counts), false, false,
        );
        assert_eq!(text(&line), "    \u{21b3} main \u{25c6} \u{25cb}2");
        let narrow = group_row_line(
            &proj.groups[0], false, 12, &cfg,
            Some(&main_counts), false, false,
        );
        assert!(display_width(&text(&narrow)) <= 12, "{}", text(&narrow));
        assert!(text(&narrow).contains("\u{25cb}2"), "{}", text(&narrow));
        let hovered = group_row_line(
            &proj.groups[0], false, 20, &cfg,
            Some(&main_counts), true, false,
        );
        assert_eq!(
            hovered.spans[2].style.fg,
            Some(color(&cfg.palette.accent))
        );
        let cursor = group_row_line(
            &proj.groups[0], false, 20, &cfg,
            Some(&main_counts), false, true,
        );
        assert_eq!(
            cursor.spans[2].style.bg,
            Some(color(&cfg.palette.selection))
        );

        // Count click expands in place, again re-collapses.
        let (msg, _) = sidebar_click(
            &mut app, &snap, &cfg, SidebarHit::Counts(proj_idx, Some(0)),
        );
        assert!(msg.unwrap().contains("2 plain panes shown"));
        let rows = sidebar_rows(&snap, &app);
        assert!(rows.contains(&SidebarRow::Terminal(1)));
        assert!(rows.contains(&SidebarRow::Terminal(2)));
        sidebar_click(
            &mut app, &snap, &cfg, SidebarHit::Counts(proj_idx, Some(0)),
        );
        assert!(!sidebar_rows(&snap, &app)
            .contains(&SidebarRow::Terminal(1)));

        // Keyboard parity: l expands the selected
        // bucket's plain panes, h re-collapses, then
        // h/l fall through to fold/unfold (None here).
        app.selected = 0;
        app.selected_group_row = None;
        assert!(idle_expand_key(&mut app, &snap, true)
            .unwrap()
            .contains("2 plain panes shown"));
        assert!(sidebar_rows(&snap, &app)
            .contains(&SidebarRow::Terminal(1)));
        assert!(idle_expand_key(&mut app, &snap, true).is_none());
        assert!(idle_expand_key(&mut app, &snap, false)
            .unwrap()
            .contains("collapsed to counts"));
        assert!(idle_expand_key(&mut app, &snap, false).is_none());

        // Zones: branch name is the door, counts expand.
        let layout = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 30,
            mod_name: Some("clock".into()),
        };
        let geo = pane_geometry(
            ratatui::layout::Rect::new(0, 0, 100, 30),
            &cfg,
            &layout,
        );
        let zones = sidebar_zones(&app, &snap, &cfg, &geo);
        assert!(zones.iter().any(|z| {
            z.hit == SidebarHit::Group(proj_idx, 1)
                && z.label.contains("stack worktree fix-x")
        }), "{zones:?}");
        assert!(zones.iter().any(|z| {
            z.hit == SidebarHit::Counts(proj_idx, Some(0))
                && z.label == "show plain panes"
        }), "{zones:?}");

        // Keyboard: j/k stops on the branch row, Enter
        // route (sidebar_click Group) stacks only that
        // worktree; exit restores the return pane.
        app.selected = 0;
        let msg = select_sidebar_row(&mut app, &snap, true)
            .expect("row move");
        assert!(msg.unwrap().contains("worktree fix-x"));
        assert_eq!(app.selected, 0, "cursor move keeps selection");
        assert!(app.selected_group_row.is_some());
        select_sidebar_row(&mut app, &snap, true).expect("row move");
        assert_eq!(app.selected, 3);
        assert!(app.selected_group_row.is_none());
        select_sidebar_row(&mut app, &snap, false).expect("row move");
        assert!(app.selected_group_row.is_some());
        app.selected = 0;
        let (msg, refresh) = sidebar_click(
            &mut app, &snap, &cfg, SidebarHit::Group(proj_idx, 1),
        );
        assert!(refresh);
        assert!(msg.unwrap().contains("worktree fix-x stack (2 terminals)"));
        let st = app.space_stack.clone().expect("branch stack");
        assert_eq!(stack_member_indices(&app, &snap, &st), vec![3, 4]);
        assert!(app.selected_group_row.is_none());
        exit_space_stack(&mut app, &snap);
        assert_eq!(app.selected, 0, "exit restores return pane");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn repo_space_worktree_groups_553() {
        // Fixture repo + linked worktree (pure-fs .git
        // shapes; detection never forks git).
        let base = std::env::temp_dir().join(format!(
            "rtui-repo-space-553-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let repo = base.join("proj");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        let admin = repo.join(".git/worktrees/fix");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/fix-x\n").unwrap();
        std::fs::write(admin.join("commondir"), "../..\n").unwrap();
        let wt = base.join("proj-fix");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", admin.display()))
            .unwrap();
        let notes = base.join("notes");
        std::fs::create_dir_all(&notes).unwrap();

        let mut master = entry("t1 claude", "t1");
        master.cwd = Some(repo.to_string_lossy().into_owned());
        master.agent_name = Some("claude".into());
        let mut shell = entry("t2 shell", "t2");
        shell.cwd = Some(repo.join("src").to_string_lossy().into_owned());
        let mut helper = entry("t3 codex", "t3");
        helper.cwd = Some(wt.to_string_lossy().into_owned());
        helper.agent_name = Some("codex".into());
        let mut plain = entry("t4 shell", "t4");
        plain.cwd = Some(notes.to_string_lossy().into_owned());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![master, shell, helper, plain];
        snap.machines = Vec::new();

        // Two worktrees + a subdir = one repo space with
        // main/fix-x groups; non-git dir stays exact-dir.
        let spaces = spaces_of(&snap);
        assert_eq!(spaces.len(), 2, "{spaces:?}");
        let proj = spaces.iter().find(|sp| sp.id.repo.is_some()).unwrap();
        assert_eq!(proj.terminals, 3);
        assert_eq!(proj.agents, 2);
        assert_eq!(proj.groups.len(), 2);
        assert_eq!(proj.groups[0].label, "main");
        assert_eq!(proj.groups[0].terminals, 2);
        assert_eq!(proj.groups[1].label, "fix-x");
        assert_eq!(proj.groups[1].agents, 1);
        let plain_sp = spaces.iter().find(|sp| sp.id.repo.is_none()).unwrap();
        assert!(plain_sp.groups.is_empty());

        // Sidebar rows: space, group, panes, group, pane.
        let mut app = App::default();
        let rows = sidebar_rows(&snap, &app);
        let proj_idx = app
            .spaces(&snap)
            .iter()
            .position(|sp| sp.id.repo.is_some())
            .unwrap();
        let pos = rows
            .iter()
            .position(|r| *r == SidebarRow::Space(proj_idx))
            .unwrap();
        // Plain idle panes collapse (refs #768): only
        // the selected master keeps a row; the idle
        // shell + idle helper live in the counts.
        assert_eq!(
            &rows[pos..pos + 4],
            &[
                SidebarRow::Space(proj_idx),
                SidebarRow::Group(proj_idx, 0),
                SidebarRow::Terminal(0),
                SidebarRow::Group(proj_idx, 1),
            ]
        );
        // `sidebar_idle_panes: "show"` restores every row.
        let mut app_show = App::default();
        app_show.sidebar_idle_panes =
            config::SidebarIdlePanes::Show;
        let rows_show = sidebar_rows(&snap, &app_show);
        assert!(rows_show.contains(&SidebarRow::Terminal(1)));
        assert!(rows_show.contains(&SidebarRow::Terminal(2)));
        // Group row text, unicode + ascii, folded count.
        let line_text = |line: &Line| -> String {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect()
        };
        let cfg = config::Config::default();
        assert_eq!(
            line_text(&group_row_line(&proj.groups[1], false, 20, &cfg, None, false, false)),
            "    \u{21b3} fix-x"
        );
        assert_eq!(
            line_text(&group_row_line(&proj.groups[1], true, 20, &cfg, None, false, false)),
            "    \u{21b3} fix-x (1) \u{25c6}"
        );
        let mut ascii = cfg.clone();
        ascii.icons = config::IconSet::Ascii;
        assert_eq!(
            line_text(&group_row_line(&proj.groups[1], true, 20, &ascii, None, false, false)),
            "    > fix-x (1) @"
        );
        // Folded group hides its panes from rows + j/k.
        app.toggle_group_fold(&snap, &proj.id, &proj.groups[1].key);
        assert!(!sidebar_rows(&snap, &app).contains(&SidebarRow::Terminal(2)));
        assert!(!app.visible_terminals(&snap).contains(&2));
        app.toggle_group_fold(&snap, &proj.id, &proj.groups[1].key);

        // Ask default = repo master (main group), even
        // when the helper pane is selected; overlay and
        // delivered text carry the origin group.
        app.selected = 2;
        app.active_space = Some(proj.id.clone());
        assert_eq!(
            ask_master(&app, &snap).map(|t| t.address.as_str()),
            Some("t1")
        );
        let line = AskLine::new(
            AskKind::Ask, FocusPane::Pane, 2, InputMode::Command,
        );
        let title = ask_overlay_title(&app, &snap, &line, &cfg, 72);
        assert!(title.contains("codex/fix-x"), "{title}");
        assert!(title.contains("\u{25c6}claude\u{b7}t1"), "{title}");
        assert_eq!(
            ask_delivered_text(
                &snap,
                Some(&snap.terminals[2]),
                "proj",
                "why?"
            ),
            "[ask \u{b7} codex\u{b7}t3 \u{b7} proj/fix-x \u{b7} human] why?"
        );

        // Persisted exact-dir keys migrate to the repo
        // space: fold + name + bookmark saved against the
        // linked worktree dir land on the repo space.
        let mut cfg2 = config::Config::default();
        cfg2.folded_spaces =
            vec![("local".into(), wt.to_string_lossy().into_owned())];
        cfg2.space_names = vec![(
            "local".into(),
            wt.to_string_lossy().into_owned(),
            "myproj".into(),
        )];
        cfg2.bookmarks =
            vec![("local".into(), wt.to_string_lossy().into_owned())];
        let mut app2 = App::default();
        app2.selected = 3; // plain pane: shown space stays
        app2.apply_space_fold_cfg(&cfg2, &snap);
        assert!(app2.is_folded(&proj.id), "fold migrated");
        let spaces2 = app2.spaces(&snap);
        let proj2 = spaces2.iter().find(|sp| sp.id.repo.is_some()).unwrap();
        assert_eq!(proj2.name, "myproj", "name migrated");
        assert!(proj2.bookmark, "bookmark migrated");
        assert_eq!(spaces2.len(), 2, "no orphan exact-dir row");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn space_stable_alphabetical_548() {
        let mut a = entry("t1 a", "t1");
        a.cwd = Some("/tmp/aaa".into());
        let mut b = entry("t2 b", "t2");
        b.cwd = Some("/tmp/bbb".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![a, b];
        snap.machines = Vec::new();
        let mut app = App::default();
        app.selected = 0;
        // Alphabetical, stable: focus/status never reorder.
        assert_eq!(app.spaces(&snap)[0].name, "/t/aaa");
        snap.terminals[1].status = Some("blocked".into());
        app.selected = 1;
        app.sync_active_space(&snap);
        assert_eq!(app.spaces(&snap)[0].name, "/t/aaa");
        assert_eq!(app.spaces(&snap)[1].name, "/t/bbb");
        // Reverse input order: same alphabetical output.
        snap.terminals.reverse();
        assert_eq!(app.spaces(&snap)[0].name, "/t/aaa");
    }

    #[test]
    fn drag_drop_497() {
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![entry("t1 a", "t1"), entry("t2 b", "t2"), entry("t3 c", "t3")];
        snap.machines = Vec::new();
        let mut app = App::default();
        app.selected = 0;
        // Edge split adds.
        assert!(app.drop_drag(&snap, "t2", "t1", "right").contains("split"));
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t1", "t2"]);
        // Once per layout.
        assert!(app.drop_drag(&snap, "t2", "t1", "left").contains("already"));
        // Centre swap.
        assert!(app.drop_drag(&snap, "t2", "t1", "centre").contains("swapped"));
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t2", "t1"]);
        // Same pane cancels.
        assert!(app.drop_drag(&snap, "t1", "t1", "centre").contains("cancelled"));
    }

    #[test]
    fn pane_picker_move_497() {
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![entry("t1 a", "t1"), entry("t2 b", "t2"), entry("t3 c", "t3")];
        snap.machines = Vec::new();
        let mut app = App::default();
        app.selected = 0;
        // Add existing t2 (row 2: new, t1, t2).
        app.pane_picker = Some((false, 2));
        assert!(app.activate_pane_picker(&snap, 2).contains("added"));
        assert_eq!(app.split.as_ref().unwrap().terminals(), vec!["t1", "t2"]);
        // Once per layout: adding t2 again focuses.
        app.pane_picker = Some((false, 2));
        assert!(app.activate_pane_picker(&snap, 2).contains("already"));
        assert_eq!(app.split.as_ref().unwrap().pane_count(), 2);
        // Move t2 to new tab: leaves current layout.
        app.selected = 1;
        app.pane_picker = Some((true, 0));
        let msg = app.activate_pane_picker(&snap, 0);
        assert!(msg.contains("new tab"), "{msg}");
        let main = app.tabs.iter().find(|t| t.name == "main").unwrap();
        assert!(!App::tab_panes(main).contains(&"t2".to_string()));
    }

    #[test]
    fn stack_persist_restore_645() {
        // F7/F10/F11 (refs #645): stack persisted per
        // tab (stack_default only new tabs/main, legacy
        // row without stack takes the default), restart
        // lands the last active tab, restore dedupes
        // pins/flagged and rejects second ordinary main
        // / pin+flagged hybrid / empty-address pin
        // honestly, pinned_tabs-only pins merge in, and
        // a dead single-pane tab lands on its
        // unavailable slot while dead main is labelled
        // honestly, never a wrong live pane.
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![
            entry("t1 a", "t1"), entry("t2 b", "t2"),
            entry("t3 c", "t3"), entry("t4 d", "t4"),
        ];
        snap.machines = Vec::new();
        let tree12 = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let tree34 = PaneTree::pair("t3", SplitDir::Vertical, "t4");
        let row = |name: &str, selected: &str, stack: Option<bool>,
                   split: Option<PaneTree>, flagged: bool, active: bool| {
            config::LayoutTab {
                name: name.into(),
                selected: Some(selected.into()),
                stack,
                split: split.as_ref().map(|t| t.to_json()),
                restore: None,
                pin: None,
                flagged,
                active,
            }
        };
        // Flagged split-view restarts split and lands
        // active; stacked tab restarts stacked; main
        // takes stack_default either way.
        for default in [true, false] {
            let mut cfg = config::Config {
                stack_default: default,
                ..Default::default()
            };
            cfg.layout_tabs = vec![
                row("bronco", "t2", Some(false), Some(tree12.clone()), true, true),
                row("work", "t3", Some(true), Some(tree34.clone()), false, false),
                row("legacy", "t1", None, None, false, false),
            ];
            let mut app = App::default();
            app.restore_layout_tabs(&cfg);
            app.sync_unavailable_slots(&mut snap.clone());
            app.load_tab(&snap);
            app.apply_stack_cfg(&cfg);
            assert_eq!(app.tabs[app.active_tab].name, "bronco",
                "restart lands last active (default={default})");
            assert!(!app.stack, "flagged split restarts split");
            assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
            let work = app.tabs.iter().position(|t| t.name == "work").unwrap();
            assert!(app.switch_tab(work, &snap));
            assert!(app.stack, "stacked tab restarts stacked");
            let legacy = app.tabs.iter().find(|t| t.name == "legacy").unwrap();
            assert_eq!(legacy.stack, default, "legacy row takes stack_default");
            let main = app.tabs.iter().find(|t| is_main_anchor(t)).unwrap();
            assert_eq!(main.stack, default, "main takes stack_default");
            assert!(app.restore_notices.is_empty(),
                "clean restore is quiet: {:?}", app.restore_notices);
        }
        // Persist round-trip: active non-main marked,
        // main active marks nothing.
        let mut app = App::default();
        let mut bronco = TabState::new("bronco");
        bronco.flagged = true;
        bronco.split = Some(tree12.clone());
        bronco.selected_address = Some("t2".into());
        bronco.stack = false;
        app.tabs.insert(0, bronco);
        app.active_tab = 0;
        app.split = Some(tree12.clone());
        app.stack = false;
        app.selected = 1;
        let saved = app.layout_tabs(&snap);
        assert_eq!(saved.len(), 1);
        assert!(saved[0].active && saved[0].stack == Some(false),
            "saved active+stack: {saved:?}");
        let mut cfg = config::Config::default();
        cfg.layout_tabs = saved;
        let mut app2 = App::default();
        app2.restore_layout_tabs(&cfg);
        assert_eq!(app2.tabs[app2.active_tab].name, "bronco");
        assert!(!app2.stack);
        app.active_tab = 1; // main
        app.split = None;
        app.selected = 0;
        let saved = app.layout_tabs(&snap);
        assert!(!saved[0].active, "main active marks no row");
        // Duplicate/conflict rows + pinned_tabs merge.
        let pin = |addr: &str, name: &str| config::PinnedTab {
            machine: "local".into(), space: "main".into(),
            address: addr.into(), name: name.into(),
        };
        let pin_row = |p: config::PinnedTab, flagged: bool| config::LayoutTab {
            name: pin_label(&p),
            selected: Some(p.address.clone()),
            stack: Some(false),
            split: None,
            restore: None,
            pin: Some(p),
            flagged,
            active: false,
        };
        let mut cfg = config::Config::default();
        cfg.layout_tabs = vec![
            pin_row(pin("t1", "a"), false),
            pin_row(pin("t1", "a"), false), // duplicate pin
            row("bronco", "t2", Some(false), Some(tree12.clone()), true, false),
            row("bronco2", "t1", Some(false), Some(tree12.clone()), true, false),
            row("main", "t3", Some(true), None, false, false), // second main
            pin_row(pin("t3", "c"), true), // hybrid
            pin_row(pin("", "empty"), false), // empty address
            row("work", "t4", Some(true), None, false, true),
            row("other", "t4", Some(true), None, false, true), // also active
        ];
        cfg.pinned_tabs = vec![pin("t1", "a"), pin("t4", "d")];
        let mut app = App::default();
        app.restore_layout_tabs(&cfg);
        let names: Vec<&str> = app.tabs.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(app.tabs.iter().filter(|t| t.pin.is_some()).count(), 2,
            "pin t1 deduped + t4 recovered: {names:?}");
        assert_eq!(app.tabs.iter().filter(|t| t.flagged).count(), 1,
            "flagged deduped: {names:?}");
        assert_eq!(app.tabs.iter().filter(|t| is_main_anchor(t)).count(), 1,
            "one main anchor: {names:?}");
        assert!(!names.contains(&"bronco2") && !names.contains(&"local\u{b7}c"),
            "duplicate/hybrid gone: {names:?}");
        assert_eq!(app.tabs[app.active_tab].name, "work",
            "first active row wins");
        let notices = app.restore_notices.join("\n");
        for want in ["duplicate pin", "duplicate flagged",
                     "second ordinary main", "both pin and flagged",
                     "no address", "recovered from pinned_tabs",
                     "also marked active"] {
            assert!(notices.contains(want), "notice {want:?}: {notices}");
        }
        // A newly pinned tab seeds stack_default.
        let mut app = App { selected: 0, ..Default::default() };
        assert!(app.toggle_pin(&snap).contains("pinned"));
        assert!(app.stack, "new pin tab starts at stack_default");
        // Dead single-pane ordinary/flagged/main tabs
        // get unavailable slots; a dead pin does not
        // (its unavailable state is already honest).
        let mut app = App::default();
        let mut work = TabState::new("work");
        work.selected_address = Some("t9".into());
        let mut solo = TabState::new("solo");
        solo.flagged = true;
        solo.selected_address = Some("t8".into());
        app.tabs = vec![work, solo, TabState::pinned(pin("t6", "f")),
                        TabState::new("main")];
        app.tabs[3].selected_address = Some("t7".into());
        app.active_tab = 0;
        app.selected = 0;
        let mut dead_snap = snap.clone();
        app.sync_unavailable_slots(&mut dead_snap);
        for addr in ["t9", "t8", "t7"] {
            let slot = dead_snap.terminals.iter()
                .find(|t| t.address == addr).unwrap();
            assert_eq!(slot.status.as_deref(), Some("unavailable"),
                "dead single {addr} slot");
        }
        assert!(!dead_snap.terminals.iter().any(|t| t.address == "t6"),
            "dead pin gets no fake slot");
        assert!(app.switch_tab(1, &dead_snap));
        assert_eq!(dead_snap.terminals[app.selected].address, "t8",
            "flagged dead single lands on its slot, not a live pane");
        let labels = tab_labels_snap(&app, Some(&dead_snap),
                                     config::IconSet::Unicode);
        assert!(labels.iter().any(|l| l.contains("t7\u{b7}local\u{b7}unavailable")),
            "dead main identity honest: {labels:?}");
        // Dead main before any slot sync, and active
        // main with no panes at all.
        let mut app = App::default();
        app.tabs.push(TabState::new("work"));
        app.tabs[0].selected_address = Some("t7".into());
        app.active_tab = 1;
        app.selected = 0;
        let labels = tab_labels_snap(&app, Some(&snap),
                                     config::IconSet::Unicode);
        assert!(labels.iter().any(|l| l.contains("main\u{b7}unavailable")),
            "dead main label: {labels:?}");
        let app = App::default();
        let empty = hc::Snapshot { terminals: Vec::new(), ..snap.clone() };
        let labels = tab_labels_snap(&app, Some(&empty),
                                     config::IconSet::Unicode);
        assert!(labels[0].contains("main\u{b7}unavailable"),
            "no-pane main label: {labels:?}");
    }

    #[test]
    fn inactive_close_move_pins_643() {
        // F5: closing an inactive tab (x / menu /
        // warn-confirm all route through close_tab_at)
        // removes only that tab; active tab, selection,
        // focus, split, and input stay put. F6:
        // move-pane/drag targets exclude pin tabs,
        // moving a pinned pane out cannot strand the
        // pin, move-to-new-tab activates the new tab
        // even when a flagged tab shares the pane, and
        // moving the last pane out leaves no empty tab.
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![
            entry("t1 a", "t1"), entry("t2 b", "t2"),
            entry("t3 c", "t3"), entry("t4 d", "t4"),
        ];
        snap.machines = Vec::new();
        let pin_tab = |addr: &str, name: &str| {
            TabState::pinned(config::PinnedTab {
                machine: "local".into(),
                space: "main".into(),
                address: addr.into(),
                name: name.into(),
            })
        };
        // --- F5 inactive close before and after active.
        let mut app = App::default(); // [main]
        let mut work = TabState::new("work");
        work.split = Some(PaneTree::pair("t2", SplitDir::Vertical, "t3"));
        work.selected_address = Some("t3".into());
        app.tabs.insert(0, pin_tab("t1", "pinone"));
        app.tabs.insert(1, work);
        // [pin, work, main], active work on t3.
        app.active_tab = 1;
        app.split = app.tabs[1].split.clone();
        app.selected = 2;
        app.focus_pane = FocusPane::Pane;
        app.input = "draft".into();
        assert!(app.close_tab_at(0, &snap), "inactive pin closes");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tabs[app.active_tab].name, "work",
            "active tab identity kept, index shifted");
        assert_eq!(app.selected, 2, "selection unchanged");
        assert_eq!(app.focus_pane, FocusPane::Pane, "focus unchanged");
        assert_eq!(app.input, "draft", "input unchanged");
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t2", "t3"], "split unchanged");
        // Inactive close after the active tab.
        let mut other = TabState::new("other");
        other.selected_address = Some("t4".into());
        app.tabs.insert(1, other); // [work, other, main]
        assert!(app.close_tab_at(1, &snap));
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[app.active_tab].name, "work");
        assert_eq!(app.selected, 2);
        // Main anchor refuses even inactive; active
        // close still lands on the neighbour.
        let main_idx = app.tabs.iter().position(|t| is_main_anchor(t)).unwrap();
        assert!(!app.close_tab_at(main_idx, &snap), "main stays");
        assert!(app.close_tab_at(app.active_tab, &snap));
        assert_eq!(app.tabs[app.active_tab].name, "main");

        // --- F6 move targets exclude pins.
        let mut app = App::default(); // [main]
        app.tabs.insert(0, pin_tab("t1", "pinone"));
        let mut work = TabState::new("work");
        work.selected_address = Some("t2".into());
        app.tabs.insert(1, work);
        // [pin, work, main], active main on t3.
        app.active_tab = 2;
        app.selected = 2;
        app.pane_picker = Some((true, 0));
        let rows = app.pane_picker_rows(&snap);
        assert_eq!(rows, vec![
            "move to tab: work".to_string(),
            "move to new tab".to_string(),
        ], "pin is not a move target: {rows:?}");
        assert_eq!(app.move_targets(), vec![1]);

        // --- Moving the pinned pane out keeps the pin.
        app.active_tab = 0; // pin tab, t1
        app.split = None;
        app.selected = 0;
        let work_sel = app.move_targets().iter()
            .position(|&i| app.tabs[i].name == "work").unwrap();
        app.pane_picker = Some((true, work_sel));
        let msg = app.activate_pane_picker(&snap, work_sel);
        assert!(msg.contains("moved t1 to tab work"), "{msg}");
        let pin = app.tabs.iter().find(|t| t.pin.is_some()).unwrap();
        assert_eq!(pin.selected_address.as_deref(), Some("t1"),
            "pin keeps its pane, never stranded");
        assert!(pin.split.is_none(), "pin gains no tree");
        let work = app.tabs.iter().find(|t| t.name == "work").unwrap();
        assert!(App::tab_panes(work).contains(&"t1".to_string()));
        // Pin tab is still enterable and lands on t1.
        let pin_idx = app.tabs.iter().position(|t| t.pin.is_some()).unwrap();
        assert!(app.switch_tab(pin_idx, &snap));
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t1"));

        // --- Move to new tab activates the new tab even
        // when a flagged tab shares the selected pane.
        let mut app = App::default(); // [main]
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        app.tabs[0].split = app.split.clone();
        app.tabs[0].selected_address = Some("t2".into());
        let mut flagged = TabState::new("flagged");
        flagged.flagged = true;
        flagged.split = Some(PaneTree::pair("t2", SplitDir::Vertical, "t3"));
        flagged.selected_address = Some("t2".into());
        app.tabs.insert(0, flagged); // [flagged, main]
        app.active_tab = 1;
        app.selected = 1; // t2
        let new_sel = app.move_targets().len();
        app.pane_picker = Some((true, new_sel));
        let msg = app.activate_pane_picker(&snap, new_sel);
        assert!(msg.contains("new tab"), "{msg}");
        assert_eq!(app.tabs[app.active_tab].name, "tab",
            "new tab active, not the flagged tab sharing t2");
        assert!(app.split.is_none());
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        let main = app.tabs.iter().find(|t| is_main_anchor(t)).unwrap();
        assert_eq!(main.selected_address.as_deref(), Some("t1"),
            "source keeps its remaining pane selected");
        assert!(!App::tab_panes(main).contains(&"t2".to_string()));

        // --- Moving the last pane out leaves no empty
        // tab (existing target and new tab alike); a
        // two-pane source stays with its remaining pane.
        for to_new in [false, true] {
            let mut app = App::default(); // [main]
            let mut solo = TabState::new("solo");
            solo.selected_address = Some("t2".into());
            app.tabs.insert(0, solo); // [solo, main]
            app.active_tab = 0;
            app.split = None;
            app.selected = 1; // t2
            let sel = if to_new {
                app.move_targets().len()
            } else {
                app.move_targets().iter()
                    .position(|&i| is_main_anchor(&app.tabs[i])).unwrap()
            };
            app.pane_picker = Some((true, sel));
            let msg = app.activate_pane_picker(&snap, sel);
            assert!(msg.contains("moved t2"), "{msg}");
            assert!(!app.tabs.iter().any(|t| t.name == "solo"),
                "empty source tab removed (to_new={to_new})");
            assert!(app.tabs.iter().all(|t| !App::tab_panes(t).is_empty()
                || is_main_anchor(t)),
                "no empty tab left: {:?}",
                app.tabs.iter().map(|t| t.name.clone()).collect::<Vec<_>>());
        }
        // Drag edge onto a pin-owned pane refuses before
        // switching; the pin gains no tree.
        let mut app = App::default(); // [main]
        app.tabs.insert(0, pin_tab("t1", "pinone"));
        app.active_tab = 1; // main
        app.split = None;
        app.selected = 1; // t2
        let msg = app.drop_drag(&snap, "t2", "t1", "right");
        assert!(msg.contains("pin tab keeps one pane"), "{msg}");
        assert_eq!(app.tabs[app.active_tab].name, "main",
            "refusal does not switch tabs");
        let pin = app.tabs.iter().find(|t| t.pin.is_some()).unwrap();
        assert!(pin.split.is_none(), "pin gains no tree from drag");
        assert_eq!(pin.selected_address.as_deref(), Some("t1"));
    }

    #[test]
    fn layout_persistence_close_497() {
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![entry("t1 a", "t1"), entry("t2 b", "t2"), entry("t3 c", "t3")];
        snap.machines = Vec::new();
        let mut app = App::default();
        let mut tab = TabState::new("work");
        tab.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        tab.selected_address = Some("t2".into());
        tab.stack = true;
        app.tabs.push(tab);
        let mut tab2 = TabState::new("shared");
        tab2.split = Some(PaneTree::pair("t2", SplitDir::Horizontal, "t3"));
        app.tabs.push(tab2);
        app.active_tab = 1;
        app.split = app.tabs[1].split.clone();
        app.stack = true;
        app.selected = 1;
        // Close plan: t1 dies, t2 shared survives.
        let (dies, survives) = app.close_plan(1).unwrap();
        assert_eq!(dies, vec!["t1".to_string()]);
        assert_eq!(survives, vec!["t2".to_string()]);
        assert!(app.close_plan(0).is_none(), "main anchored");
        // Persist + restore roundtrip incl name/stack/tree.
        let saved = app.layout_tabs(&snap);
        assert_eq!(saved.len(), 2);
        let mut cfg = config::Config::default();
        cfg.layout_tabs = saved;
        let mut app2 = App::default();
        app2.restore_layout_tabs(&cfg);
        assert_eq!(app2.tabs.len(), 3);
        let work = app2.tabs.iter().find(|t| t.name == "work").unwrap();
        assert!(work.stack);
        assert_eq!(work.selected_address.as_deref(), Some("t2"));
        assert_eq!(App::tab_panes(work), vec!["t1".to_string(), "t2".to_string()]);
        // Unavailable slot sync: gone leaf placeholder.
        snap.terminals.retain(|t| t.address != "t1");
        app2.sync_unavailable_slots(&mut snap);
        let slot = snap.terminals.iter().find(|t| t.address == "t1").unwrap();
        assert_eq!(slot.status.as_deref(), Some("unavailable"));
    }


    #[test]
    fn main_anchor_640() {
        // Main is a unique unremovable, unrenamable
        // anchor (refs #640): close_tab (prefix+x
        // outside the tree, menu remove-only, unpin
        // route) refuses it while another tab exists,
        // menu rows say so honestly, and an ordinary
        // tab cannot be renamed into a second "main".
        // Flagged/pinned tabs named "main" keep working.
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![entry("t1 a", "t1"), entry("t2 b", "t2")];
        snap.machines = Vec::new();
        let cfg = config::Config::default();
        let mut app = App::default();
        app.tabs.push(TabState::new("work"));
        app.active_tab = 0;
        assert!(is_main_tab(&app, 0));
        assert!(!app.close_tab(&snap), "main+tab: main stays");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0);
        assert!(app.close_plan(0).is_none(), "kill route guarded too");
        // Menu remove-only / close-tab rows on main:
        // disabled with the honest hint (Enter/click
        // reports "remove tab only: main tab stays").
        let layout = LayoutState::from_cfg(&cfg);
        let menu = menu_items(&cfg, &app, &snap, &layout);
        for label in ["remove tab only", "close tab"] {
            let row = menu.iter().find(|(l, ..)| l == label).unwrap();
            assert_eq!(row.1, "main tab stays", "{label}");
            assert!(!row.3, "{label} disabled on main");
        }
        // Ordinary tab still closes remove-only.
        app.active_tab = 1;
        let menu = menu_items(&cfg, &app, &snap, &layout);
        let row = menu.iter().find(|(l, ..)| l == "remove tab only").unwrap();
        assert_eq!(row.1, "panes keep running");
        assert!(row.3);
        // Rename ordinary -> "main" refused with hint,
        // old name kept; another name still works.
        assert!(app.start_tab_rename());
        app.space_rename.as_mut().unwrap().text = "main".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("anchor"), "{msg}");
        assert_eq!(app.tabs[1].name, "work");
        assert!(app.start_tab_rename());
        app.space_rename.as_mut().unwrap().text = "ops".into();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("tab renamed: ops"));
        // The anchor itself cannot be renamed away.
        app.active_tab = 0;
        assert!(!app.start_tab_rename(), "anchor unrenamable");
        // Flagged "main": flags/unflags/persists, is not
        // the anchor, and close_tab may remove it.
        let tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let mut flagged = TabState::new("main");
        flagged.flagged = true;
        flagged.split = Some(tree.clone());
        flagged.selected_address = Some("t1".into());
        app.tabs.push(flagged);
        let fi = app.tabs.len() - 1;
        assert!(!is_main_tab(&app, fi));
        let saved = app.layout_tabs(&snap);
        assert!(saved.iter().any(|t| t.flagged && t.name == "main"),
            "flagged main persists: {saved:?}");
        app.active_tab = fi;
        app.split = Some(tree);
        app.selected = 0;
        assert!(app.start_tab_rename(), "flagged main renames");
        app.space_rename.as_mut().unwrap().text = "main".into();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("tab renamed: main"));
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("unflagged main"), "{msg}");
        assert!(app.tabs.iter().any(|t| is_main_anchor(t)),
            "anchor still present after unflag");
        // Pinned "main": renames and unpins (close_tab)
        // as before; only the anchor is guarded.
        let mut pin = TabState::pinned(config::PinnedTab {
            machine: "local".into(),
            space: "main".into(),
            address: "t2".into(),
            name: "main".into(),
        });
        pin.name = "main".into();
        app.tabs.push(pin);
        let pi = app.tabs.len() - 1;
        assert!(!is_main_tab(&app, pi));
        app.active_tab = pi;
        app.split = None;
        assert!(app.start_tab_rename(), "pin main renames");
        app.space_rename.as_mut().unwrap().text = "main".into();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("tab renamed: main"));
        assert!(app.close_tab(&snap), "pin main removable");
        assert!(app.tabs.iter().any(|t| is_main_anchor(t)));
    }

    /// Interleaved spaces (refs #629): alpha tree
    /// a1..a4, beta panes between them in global order,
    /// so a closed pane's global-index successor is in
    /// another space. Shared tab also references a4.
    fn close629_fixture(stack: bool) -> (App, hc::Snapshot) {
        let mut terminals = Vec::new();
        for n in 1..=4 {
            for (addr, space) in
                [(format!("a{n}"), "alpha"), (format!("b{n}"), "beta")]
            {
                let mut e = entry(&format!("{addr} shell"), &addr);
                e.space = Some(space.into());
                terminals.push(e);
            }
        }
        let mut snap = hc::demo_snapshot("test");
        snap.live = true;
        snap.terminals = terminals;
        snap.machines = Vec::new();
        let tree = PaneTree::Row(
            (1..=4)
                .map(|n| (0.25, PaneTree::leaf(&format!("a{n}"))))
                .collect(),
        );
        let mut app = App::default();
        let mut work = TabState::new("work");
        work.split = Some(tree.clone());
        work.stack = stack;
        app.tabs.push(work);
        let mut shared = TabState::new("shared");
        shared.split = Some(PaneTree::pair("a4", SplitDir::Horizontal, "b4"));
        app.tabs.push(shared);
        app.active_tab = 1;
        app.split = Some(tree);
        app.stack = stack;
        app.focus_pane = FocusPane::Pane;
        app.active_space = Some(terminal_space_id(
            &snap,
            snap.terminals.iter().find(|t| t.address == "a4").unwrap(),
        ));
        (app, snap)
    }

    #[test]
    fn close_pane_fallback_629() {
        // (gone, selected, lands, stack): latest, middle,
        // first, non-focused; stack and split alike.
        for (gone, selected, lands, stack) in [
            ("a4", "a4", "a3", true),
            ("a4", "a4", "a3", false),
            ("a2", "a2", "a1", false),
            ("a1", "a1", "a2", true),
            ("a4", "a2", "a2", true),
        ] {
            let (mut app, before) = close629_fixture(stack);
            app.selected = before
                .terminals
                .iter()
                .position(|t| t.address == selected)
                .unwrap();
            let mut after = before.clone();
            after.terminals.retain(|t| t.address != gone);
            // Refresh-proven death and explicit kill share
            // this helper; both routes assert here.
            assert_eq!(
                App::refresh_gone_panes(&before, &after),
                vec![gone.to_string()],
                "{gone} proven gone"
            );
            assert!(app.reconcile_gone_panes(
                &before,
                &after,
                &[gone.to_string()],
                Some(selected),
            ));
            assert_eq!(
                after.terminals[app.selected].address, lands,
                "close {gone} selected {selected} stack={stack}"
            );
            assert_eq!(
                app.shown_space(&after).map(|id| id.name),
                Some("alpha".to_string()),
                "space unchanged closing {gone}"
            );
            let tree = app.split.as_ref().unwrap();
            assert_eq!(tree.pane_count(), 3, "count drops closing {gone}");
            assert!(!tree.contains(gone), "no ghost leaf {gone}");
            assert_eq!(
                app.tabs[app.active_tab].split.as_ref().unwrap().terminals(),
                tree.terminals(),
                "active tab mirror updated"
            );
            // Other layout keeps its unavailable slot.
            assert!(App::tab_panes(&app.tabs[2]).contains(&"a4".to_string()));
            app.sync_unavailable_slots(&mut after);
            if gone == "a4" {
                let slot = after
                    .terminals
                    .iter()
                    .find(|t| t.address == "a4")
                    .expect("shared layout slot");
                assert_eq!(slot.status.as_deref(), Some("unavailable"));
                assert!(
                    !app.split.as_ref().unwrap().contains("a4"),
                    "slot is not in the active tab"
                );
            }
        }
        // No tree (single view): previous pane in the
        // same space, never the interleaved successor.
        for (gone, lands) in [("a2", "a1"), ("a1", "a2")] {
            let (mut app, before) = close629_fixture(false);
            app.split = None;
            app.tabs[1].split = None;
            app.selected = before
                .terminals
                .iter()
                .position(|t| t.address == gone)
                .unwrap();
            let mut after = before.clone();
            after.terminals.retain(|t| t.address != gone);
            assert!(app.reconcile_gone_panes(
                &before,
                &after,
                &[gone.to_string()],
                Some(gone),
            ));
            assert_eq!(after.terminals[app.selected].address, lands);
        }
        // Honest hint: pane x / menu close kills
        // everywhere; it is not prefix+x remove-only.
        let (mut app, snap) = close629_fixture(true);
        app.selected = 6;
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 30),
            &cfg,
            &app,
            &snap,
            &layout,
        );
        let close = targets
            .iter()
            .find(|t| matches!(t.kind, ChromeKind::ClosePane(_)))
            .expect("close pane chrome");
        assert_eq!(close.hint, "kills everywhere");
        let menu = menu_items(&cfg, &app, &snap, &layout);
        let row = menu.iter().find(|(label, ..)| label == "close pane").unwrap();
        assert_eq!(row.1, "kills everywhere");
    }

    #[test]
    fn close_pane_empty_pin_offline_629() {
        // Emptied non-main tab: previous tab fallback.
        let (mut app, before) = close629_fixture(false);
        app.tabs[0].selected_address = Some("b1".into());
        let tree = PaneTree::pair("a1", SplitDir::Vertical, "a2");
        app.split = Some(tree.clone());
        app.tabs[1].split = Some(tree);
        app.selected = before
            .terminals
            .iter()
            .position(|t| t.address == "a2")
            .unwrap();
        let mut after = before.clone();
        after
            .terminals
            .retain(|t| t.address != "a1" && t.address != "a2");
        assert!(app.reconcile_gone_panes(
            &before,
            &after,
            &["a1".to_string(), "a2".to_string()],
            Some("a2"),
        ));
        assert_eq!(app.active_tab, 0, "previous tab");
        assert_eq!(after.terminals[app.selected].address, "b1");
        assert!(app.tabs[1].split.is_none(), "emptied tab tree cleared");
        // No panes at all: sidebar, honestly.
        let (mut app, mut before) = close629_fixture(false);
        before.terminals.retain(|t| t.address == "a1" || t.address == "a2");
        app.split = Some(PaneTree::pair("a1", SplitDir::Vertical, "a2"));
        app.tabs[1].split = app.split.clone();
        app.selected = 1;
        let mut after = before.clone();
        after.terminals.clear();
        assert!(app.reconcile_gone_panes(
            &before,
            &after,
            &["a1".to_string(), "a2".to_string()],
            Some("a2"),
        ));
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Pin tab unchanged, active or not.
        let pin = config::PinnedTab {
            machine: "local".into(),
            space: "alpha".into(),
            address: "a4".into(),
            name: "a4".into(),
        };
        let (mut app, before) = close629_fixture(true);
        app.tabs.push(TabState::pinned(pin.clone()));
        app.selected = 6;
        let mut after = before.clone();
        after.terminals.retain(|t| t.address != "a4");
        assert!(app.reconcile_gone_panes(
            &before,
            &after,
            &["a4".to_string()],
            Some("a4"),
        ));
        assert_eq!(after.terminals[app.selected].address, "a3");
        assert_eq!(
            app.tabs.last().unwrap().pin.as_ref().unwrap().address,
            "a4",
            "pin tab untouched"
        );
        let (mut app, before) = close629_fixture(true);
        app.tabs.push(TabState::pinned(pin));
        app.active_tab = app.tabs.len() - 1;
        app.split = None;
        app.selected = 6;
        let mut after = before.clone();
        after.terminals.retain(|t| t.address != "a4");
        assert!(!app.reconcile_gone_panes(
            &before,
            &after,
            &["a4".to_string()],
            Some("a4"),
        ));
        assert!(app.pin_unavailable(&after).is_some(), "honest unavailable pin");
        // Offline machine: absence is not proven death;
        // connected machine: it is.
        let mut before = hc::demo_snapshot("test");
        before.live = true;
        before.terminals = vec![entry("box/t1 shell", "box/t1"), entry("t1 shell", "t1")];
        before.machines = Vec::new();
        let mut after = before.clone();
        after.terminals.retain(|t| t.address == "t1");
        assert!(App::refresh_gone_panes(&before, &after).is_empty());
        let mut machine = entry("box", "box");
        machine.detail = "connected".into();
        after.machines = vec![machine];
        assert_eq!(
            App::refresh_gone_panes(&before, &after),
            vec!["box/t1".to_string()]
        );
    }

    /// Unavailable row close (refs #638): slot selected
    /// outside the active tree with >1 tab — row `×`,
    /// menu, and the prefix+x gate all target that
    /// pane only; single-tab menu enabled; slot vs
    /// live attach-refused; neighbour focus.
    fn unavailable638_fixture() -> (App, hc::Snapshot) {
        let mut terminals = Vec::new();
        for addr in ["a1", "a2"] {
            let mut e = entry(&format!("{addr} shell"), addr);
            e.space = Some("alpha".into());
            terminals.push(e);
        }
        let mut slot = entry("x1 unavailable", "x1");
        slot.space = Some("alpha".into());
        slot.detail = "unavailable".into();
        slot.status = Some("unavailable".into());
        terminals.push(slot);
        let mut a3 = entry("a3 shell", "a3");
        a3.space = Some("alpha".into());
        terminals.push(a3);
        let mut snap = hc::demo_snapshot("test");
        snap.live = true;
        snap.terminals = terminals;
        snap.machines = Vec::new();
        let tree = PaneTree::Row(vec![
            (0.34, PaneTree::leaf("a1")),
            (0.33, PaneTree::leaf("a2")),
            (0.33, PaneTree::leaf("a3")),
        ]);
        let mut app = App::default();
        let mut work = TabState::new("work");
        work.split = Some(tree.clone());
        app.tabs.push(work);
        let mut shared = TabState::new("shared");
        shared.split =
            Some(PaneTree::pair("a3", SplitDir::Horizontal, "x1"));
        app.tabs.push(shared);
        app.active_tab = 1;
        app.split = Some(tree);
        app.selected = 2; // x1 slot, outside active tree
        app.focus_pane = FocusPane::Sidebar;
        (app, snap)
    }

    #[test]
    fn unavailable_row_close_638() {
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        // Row x: visible when selected, right edge,
        // honest slot label; hidden when neither
        // selected nor hovered; back on row hover.
        let (mut app, snap) = unavailable638_fixture();
        assert!(app.selected_unavailable(&snap));
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let row_x = targets
            .iter()
            .find(|t| t.kind == ChromeKind::CloseUnavailable(2))
            .expect("unavailable row x when selected")
            .clone();
        assert!(row_x.enabled);
        assert_eq!(row_x.label, "remove unavailable slot");
        assert!(row_x.hint.contains("slot only"), "{}", row_x.hint);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert!(
            row_x.x >= geo.sidebar.x + geo.sidebar.width - 3,
            "x at row right edge: {} vs sidebar {:?}",
            row_x.x,
            geo.sidebar
        );
        assert_eq!(
            chrome_at(frame, &cfg, &app, &snap, &layout, row_x.x, row_x.y)
                .map(|t| t.kind),
            Some(ChromeKind::CloseUnavailable(2)),
            "row x cell clicks"
        );
        app.selected = 3;
        app.pointer = None;
        assert!(
            !chrome_targets(frame, &cfg, &app, &snap, &layout)
                .iter()
                .any(|t| matches!(t.kind, ChromeKind::CloseUnavailable(_))),
            "no row x when neither selected nor hovered"
        );
        app.pointer = Some((geo.sidebar.x + 5, row_x.y));
        assert!(
            chrome_targets(frame, &cfg, &app, &snap, &layout)
                .iter()
                .any(|t| t.kind == ChromeKind::CloseUnavailable(2)),
            "row x on hover"
        );
        // Menu close enabled outside tree, >1 tab.
        let (app, snap) = unavailable638_fixture();
        let menu = menu_items(&cfg, &app, &snap, &layout);
        let row = menu.iter().find(|(label, ..)| label == "close pane").unwrap();
        assert!(row.3, "menu close enabled for unavailable");
        assert_eq!(row.1, "removes unavailable slot");
        // Slot removal: only that pane, tab + its panes
        // untouched, every layout cleared, neighbour
        // focus = previous remaining pane (a2).
        let (mut app, mut snap) = unavailable638_fixture();
        let tabs_before = app.tabs.len();
        let msg = app.close_unavailable_slot(&mut snap, "x1");
        assert_eq!(msg, "unavailable slot removed");
        assert_eq!(app.tabs.len(), tabs_before, "no tab closed");
        assert_eq!(app.active_tab, 1, "active tab unchanged");
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["a1".to_string(), "a2".into(), "a3".into()],
            "active tree untouched"
        );
        for tab in &app.tabs {
            assert!(
                !App::tab_panes(tab).contains(&"x1".to_string()),
                "slot cleared from every layout"
            );
        }
        assert!(!snap.terminals.iter().any(|t| t.address == "x1"));
        assert_eq!(
            snap.terminals[app.selected].address, "a2",
            "previous remaining pane, same space"
        );
        app.sync_unavailable_slots(&mut snap);
        assert!(
            !snap.terminals.iter().any(|t| t.address == "x1"),
            "slot does not return"
        );
        // Non-selected slot: focus never moves.
        let (mut app, mut snap) = unavailable638_fixture();
        app.selected = 3; // a3
        app.close_unavailable_slot(&mut snap, "x1");
        assert_eq!(snap.terminals[app.selected].address, "a3");
        // Single tab, outside its tree: menu enabled,
        // removal keeps the tab and its tree.
        let (mut app, mut snap) = unavailable638_fixture();
        app.tabs.truncate(1);
        app.active_tab = 0;
        app.tabs[0].split = app.split.clone();
        let menu = menu_items(&cfg, &app, &snap, &layout);
        let row = menu.iter().find(|(label, ..)| label == "close pane").unwrap();
        assert!(row.3, "single-tab outside-tree menu close enabled");
        app.close_unavailable_slot(&mut snap, "x1");
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.split.as_ref().unwrap().pane_count(), 3);
        assert_eq!(snap.terminals[app.selected].address, "a2");
        // Live attach-refused terminal: unavailable for
        // close routes, kill-everywhere wording, and
        // clearing the refusal restores normal routes.
        let (mut app, mut snap) = unavailable638_fixture();
        snap.terminals[2].status = Some("idle".into());
        snap.terminals[2].label = "x1 shell".into();
        assert!(!app.selected_unavailable(&snap));
        app.attach_unavailable = Some("x1".into());
        assert!(app.selected_unavailable(&snap));
        let menu = menu_items(&cfg, &app, &snap, &layout);
        let row = menu.iter().find(|(label, ..)| label == "close pane").unwrap();
        assert!(row.3);
        assert_eq!(row.1, "kills everywhere");
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let row_x = targets
            .iter()
            .find(|t| t.kind == ChromeKind::CloseUnavailable(2))
            .expect("row x for attach-refused");
        assert_eq!(row_x.label, "close unavailable pane");
        assert!(row_x.hint.contains("kills everywhere"));
        app.attach_unavailable = None;
        assert!(!app.selected_unavailable(&snap));
    }

    #[test]
    fn unavailable_prune_remove_all_754() {
        // Pick A+B (refs #754): startup auto-prune of
        // provably-dead leaves from main/ordinary only,
        // flagged/pin keep honest slots, one-click
        // remove-all clears flagged + pin-tab trees,
        // offline
        // proves nothing, stack cycling skips slots.
        let row = |name: &str, selected: &str,
                   split: Option<PaneTree>, flagged: bool| {
            config::LayoutTab {
                name: name.into(),
                selected: Some(selected.into()),
                stack: Some(false),
                split: split.as_ref().map(|t| t.to_json()),
                restore: None,
                pin: None,
                flagged,
                active: false,
            }
        };
        let tree3 = PaneTree::Row(vec![
            (0.34, PaneTree::leaf("t1")),
            (0.33, PaneTree::leaf("t8")),
            (0.33, PaneTree::leaf("t9")),
        ]);
        let mut cfg = config::Config::default();
        cfg.layout_tabs = vec![
            row("work", "t8", Some(tree3), false),
            row("bronco", "t1",
                Some(PaneTree::pair("t1", SplitDir::Vertical, "t7")),
                true),
        ];
        cfg.pinned_tabs = vec![config::PinnedTab {
            machine: "local".into(), space: "main".into(),
            address: "t6".into(), name: "f".into(),
        }];
        let mut snap = hc::demo_snapshot("test");
        snap.live = true;
        snap.terminals = vec![entry("t1 a", "t1"), entry("t2 b", "t2")];
        snap.machines = Vec::new();
        // Startup: ordinary dead leaves pruned, status
        // count 2, persisted layout clean; flagged
        // slot kept and grouped under its layout, pin
        // untouched with no fake slot.
        let mut app = App::default();
        app.restore_layout_tabs(&cfg);
        let pruned = app.prune_dead_slots(&mut snap.clone());
        assert_eq!(pruned, vec!["t8".to_string(), "t9".into()],
            "ordinary dead pruned only");
        let mut snap2 = snap.clone();
        app.prune_dead_slots(&mut snap2);
        app.sync_unavailable_slots(&mut snap2);
        assert!(!snap2.terminals.iter().any(|t| t.address == "t8"
            || t.address == "t9" || t.address == "t6"),
            "no ordinary/pin slot synthesized");
        let slot = snap2.terminals.iter()
            .find(|t| t.address == "t7").expect("flagged slot kept");
        assert_eq!(slot.status.as_deref(), Some("unavailable"));
        assert_eq!(slot.space.as_deref(), Some("bronco"),
            "slot groups under owning layout, not fake main");
        let saved = app.layout_tabs(&snap2);
        let work = saved.iter().find(|t| t.name == "work").unwrap();
        assert_eq!(work.selected.as_deref(), Some("t1"),
            "survivor is the ordinary tab's saved pane");
        assert!(work.split.is_none(), "collapsed to single pane");
        let saved_json = format!("{saved:?}");
        assert!(!saved_json.contains("t8") && !saved_json.contains("t9"),
            "persisted layout_tabs clean: {saved_json}");
        assert!(saved_json.contains("t7"),
            "flagged dead leaf persists honestly");
        assert!(app.tabs.iter().any(|t| t.pin.as_ref()
            .is_some_and(|p| p.address == "t6")), "pin untouched");
        // Menu row counts the flagged slot; remove-all
        // clears it from the flagged tree, pin stays.
        let menu = menu_items(&config::Config::default(), &app,
            &snap2, &LayoutState::from_cfg(&config::Config::default()));
        let row_all = menu.iter()
            .find(|(_, _, kind, _)| *kind == ChromeKind::RemoveAllUnavailable)
            .expect("remove-all menu row");
        assert_eq!(row_all.0, "?1 unavailable \u{b7} remove all");
        assert!(row_all.3);
        let msg = app.remove_all_unavailable_slots(&mut snap2);
        assert_eq!(msg, "removed 1 unavailable slot");
        let bronco = app.tabs.iter().find(|t| t.name == "bronco").unwrap();
        assert_eq!(bronco.selected_address.as_deref(), Some("t1"));
        assert!(bronco.split.is_none());
        assert!(!snap2.terminals.iter().any(|t| t.address == "t7"));
        assert!(app.tabs.iter().any(|t| t.pin.is_some()),
            "pin still untouched after remove-all");
        assert_eq!(app.remove_all_unavailable_slots(&mut snap2),
            "no unavailable slots");
        // Pin-tab tree (refs #754 follow-up, real-run
        // shape): dead leaves inside a pin tab are
        // NOT auto-pruned, but explicit remove-all
        // clears them; a lone unavailable pin stays.
        let mut app = App::default();
        let mut pintab = TabState::new("local\u{b7}f");
        pintab.pin = Some(config::PinnedTab {
            machine: "local".into(), space: "main".into(),
            address: "t1".into(), name: "f".into(),
        });
        pintab.split = Some(PaneTree::pair(
            "t1", SplitDir::Vertical, "t7"));
        pintab.selected_address = Some("t7".into());
        app.tabs.push(pintab);
        let mut lone = TabState::new("local\u{b7}g");
        lone.pin = Some(config::PinnedTab {
            machine: "local".into(), space: "main".into(),
            address: "t6".into(), name: "g".into(),
        });
        lone.selected_address = Some("t6".into());
        app.tabs.push(lone);
        let mut snap6 = snap.clone();
        assert!(app.prune_dead_slots(&mut snap6).is_empty(),
            "auto-prune never touches pin tabs");
        app.sync_unavailable_slots(&mut snap6);
        assert!(snap6.terminals.iter().any(|t| t.address == "t7"),
            "pin-tab dead leaf shows its slot");
        let menu = menu_items(&config::Config::default(), &app,
            &snap6, &LayoutState::from_cfg(&config::Config::default()));
        let row_all = menu.iter()
            .find(|(_, _, kind, _)| *kind == ChromeKind::RemoveAllUnavailable)
            .expect("remove-all row for pin-tab slot");
        assert_eq!(row_all.0, "?1 unavailable \u{b7} remove all",
            "lone pin not counted");
        assert_eq!(app.remove_all_unavailable_slots(&mut snap6),
            "removed 1 unavailable slot");
        let pintab = app.tabs.iter()
            .find(|t| t.pin.as_ref().is_some_and(|p| p.name == "f"))
            .unwrap();
        assert!(pintab.split.is_none(), "pin tree collapsed");
        assert_eq!(pintab.selected_address.as_deref(), Some("t1"),
            "live pin pane is the survivor");
        let lone = app.tabs.iter()
            .find(|t| t.pin.as_ref().is_some_and(|p| p.name == "g"))
            .unwrap();
        assert_eq!(lone.selected_address.as_deref(), Some("t6"),
            "lone unavailable pin stays");
        assert_eq!(app.remove_all_unavailable_slots(&mut snap6),
            "no unavailable slots");
        // Offline / not live: nothing pruned.
        let mut app = App::default();
        app.restore_layout_tabs(&cfg);
        let mut offline = snap.clone();
        offline.live = false;
        assert!(app.prune_dead_slots(&mut offline).is_empty(),
            "demo/offline proves nothing");
        app.sync_unavailable_slots(&mut offline);
        assert!(offline.terminals.iter().any(|t| t.address == "t8"),
            "offline slot kept");
        // Remote machine unlisted: not proven dead;
        // listed connected: pruned.
        let mut app = App::default();
        let mut remote = TabState::new("remote");
        remote.split = Some(PaneTree::pair(
            "t1", SplitDir::Vertical, "box/t9"));
        remote.selected_address = Some("box/t9".into());
        app.tabs.push(remote);
        let mut snap3 = snap.clone();
        assert!(app.prune_dead_slots(&mut snap3).is_empty(),
            "unlisted machine proves nothing");
        let mut machine = entry("box", "box");
        machine.detail = "connected".into();
        snap3.machines = vec![machine];
        assert_eq!(app.prune_dead_slots(&mut snap3),
            vec!["box/t9".to_string()],
            "connected machine absence is proven death");
        // Main death while another tab active: leaf
        // pruned from main's tree, no slot under main.
        let mut app = App::default();
        app.tabs[0].split = Some(PaneTree::pair(
            "t1", SplitDir::Vertical, "t9"));
        app.tabs[0].selected_address = Some("t9".into());
        let mut other = TabState::new("other");
        other.selected_address = Some("t2".into());
        app.tabs.push(other);
        app.active_tab = 1;
        app.split = None;
        app.selected = 1;
        let mut snap4 = snap.clone();
        assert_eq!(app.prune_dead_slots(&mut snap4),
            vec!["t9".to_string()]);
        assert!(app.tabs[0].split.is_none());
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t1"));
        app.sync_unavailable_slots(&mut snap4);
        assert!(!snap4.terminals.iter().any(|t| t.address == "t9"),
            "no slot under main");
        assert_eq!(snap4.terminals[app.selected].address, "t2",
            "non-selected prune never moves focus");
        // Emptied ordinary tab is removed; active
        // falls back to the previous tab.
        let mut app = App::default();
        let mut dead = TabState::new("dead");
        dead.selected_address = Some("t9".into());
        app.tabs.push(dead);
        app.active_tab = 1;
        app.selected = 0;
        let mut snap5 = snap.clone();
        assert_eq!(app.prune_dead_slots(&mut snap5),
            vec!["t9".to_string()]);
        assert_eq!(app.tabs.len(), 1, "emptied ordinary tab removed");
        assert!(is_main_anchor(&app.tabs[app.active_tab]));
        // Stack cycling skips slots, both directions,
        // and steps off a slot to the next live pane.
        let mut snap6 = snap.clone();
        let mut slot = entry("t9 unavailable", "t9");
        slot.status = Some("unavailable".into());
        snap6.terminals.push(slot);
        let mut app = App::default();
        app.split = PaneTree::stack(
            vec!["t1".into(), "t9".into(), "t2".into()], "t1");
        app.stack = true;
        app.selected = 0;
        let msg = cycle_stack(&mut app, &snap6, true).unwrap();
        assert_eq!(snap6.terminals[app.selected].address, "t2",
            "cycle skips the slot: {msg}");
        assert!(msg.contains("stack 2/2"), "{msg}");
        cycle_stack(&mut app, &snap6, true);
        assert_eq!(snap6.terminals[app.selected].address, "t1");
        app.selected = 2; // the slot itself
        cycle_stack(&mut app, &snap6, false);
        assert_eq!(snap6.terminals[app.selected].address, "t1",
            "stepping off a slot lands on previous live");
    }

    #[test]
    fn bookmark_dirs_497() {
        let mut a = entry("t1 a", "t1");
        a.cwd = Some("/tmp".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![a];
        snap.machines = Vec::new();
        let mut app = App::default();
        app.bookmarks.insert(("local".into(), "/tmp".into()));
        app.bookmarks.insert(("local".into(), "/tmp/gone-497".into()));
        app.bookmarks.insert(("box".into(), "/srv/x".into()));
        let spaces = app.spaces(&snap);
        let tmp = spaces.iter().find(|sp| sp.id.dir.as_deref() == Some("/tmp")).unwrap();
        // /tmp exists on Unix; on Windows a local Unix-abs
        // bookmark is honestly unavailable (refs #539).
        assert!(tmp.bookmark && tmp.unavailable == cfg!(windows) && tmp.terminals == 1);
        let gone = spaces.iter().find(|sp| sp.id.dir.as_deref() == Some("/tmp/gone-497")).unwrap();
        assert!(gone.bookmark && gone.unavailable && gone.terminals == 0);
        let boxsp = spaces.iter().find(|sp| sp.id.machine == "box").unwrap();
        assert!(boxsp.bookmark && boxsp.unavailable);
        assert!(app.machines(&snap).iter().any(|n| n.id == "box"));
        // Toggle remove never touches terminals.
        let id = tmp.id.clone();
        assert_eq!(app.toggle_bookmark(&id), Some(false));
        assert_eq!(snap.terminals.len(), 1);
        assert_eq!(app.toggle_bookmark(&id), Some(true));
        // Empty bookmark click queues spawn; gone does not.
        let cfg = config::Config::default();
        let spaces = app.spaces(&snap);
        let gi = spaces.iter().position(|sp| sp.id.dir.as_deref() == Some("/tmp/gone-497")).unwrap();
        let (msg, _) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(gi));
        assert!(msg.unwrap().contains("unavailable"));
        assert!(app.bookmark_spawn.is_none());
        app.bookmarks.insert(("local".into(), "/var".into()));
        let spaces = app.spaces(&snap);
        let vi = spaces.iter().position(|sp| sp.id.dir.as_deref() == Some("/var")).unwrap();
        let (msg, _) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(vi));
        // /var exists on Unix (spawn queues); on Windows
        // it is unavailable and queues nothing (#539).
        if cfg!(windows) {
            assert!(msg.unwrap().contains("unavailable"));
            assert!(app.bookmark_spawn.is_none());
        } else {
            assert!(msg.unwrap().contains("starting shell"));
            assert_eq!(app.bookmark_spawn.unwrap().dir.as_deref(), Some("/var"));
        }
    }

    #[test]
    fn prefix_n_names_focused_thing_497() {
        let mut a = entry("t1 a", "t1");
        a.cwd = Some("/tmp/aaa".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![a];
        snap.machines = Vec::new();
        let cfg = config::Config::default();
        let mut app = App::default();
        app.selected = 0;
        // Pane focus -> pane rename; commit sets display
        // name only, empty clears.
        app.focus_pane = FocusPane::Pane;
        assert!(app.start_focused_rename(&snap).contains("rename pane"));
        app.space_rename.as_mut().unwrap().text = "my pane".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("pane renamed: my pane"), "{msg}");
        assert_eq!(terminal_row_text(&snap.terminals[0], 24), "my pane");
        assert!(app.start_focused_rename(&snap).contains("rename pane"));
        app.space_rename.as_mut().unwrap().text = "  ".into();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("pane name cleared"));
        assert_eq!(snap.terminals[0].name_override, None);
        // Sidebar space row -> space label per machine+dir;
        // identity unchanged, empty clears to fish label.
        app.focus_pane = FocusPane::Sidebar;
        let id = terminal_space_id(&snap, &snap.terminals[0]);
        app.selected_space_row = Some(id.clone());
        assert!(app.start_focused_rename(&snap).contains("rename space"));
        app.space_rename.as_mut().unwrap().text = "alpha proj".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("space renamed: alpha proj"), "{msg}");
        assert_eq!(app.spaces(&snap)[0].name, "alpha proj");
        assert_eq!(app.spaces(&snap)[0].id.dir.as_deref(), Some("/tmp/aaa"));
        assert!(app.start_focused_rename(&snap).contains("rename space"));
        app.space_rename.as_mut().unwrap().text = String::new();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("space name cleared"));
        assert_eq!(app.spaces(&snap)[0].name, "/t/aaa");
        // Mod focus / machine row: honest hint, no editor.
        app.focus_pane = FocusPane::Mod;
        assert!(app.start_focused_rename(&snap).contains("name picker"));
        assert!(app.space_rename.is_none());
        app.focus_pane = FocusPane::Sidebar;
        app.selected_machine = Some(0);
        assert!(app.start_focused_rename(&snap).contains("select a space"));
        assert!(app.space_rename.is_none());
        // Picker rows show current names; tab rename via
        // picker target, main tab anchored.
        app.selected_machine = None;
        let rows = app.name_picker_rows(&snap);
        assert!(rows[0].starts_with("space: "), "{rows:?}");
        assert!(rows[1].starts_with("pane: "), "{rows:?}");
        assert_eq!(rows[2], "tab: main");
        assert!(!app.start_tab_rename(), "main anchored");
        app.tabs.push(TabState::new("layout1"));
        app.active_tab = 1;
        assert!(app.start_tab_rename());
        app.space_rename.as_mut().unwrap().text = "work".into();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("tab renamed: work"));
        assert_eq!(app.tabs[1].name, "work");
        assert!(app.start_tab_rename());
        app.space_rename.as_mut().unwrap().text = String::new();
        assert!(commit_rename(&mut app, &mut snap, &cfg)
            .unwrap()
            .contains("tab name cleared"));
    }

    #[test]
    fn cross_machine_spawn_machine_resolution() {
        // Remote origin: address prefix is the --on name,
        // even when a record field carries a hostname.
        let mut remote = entry("box/t1 seed", "box/t1");
        remote.machine = Some("some-hostname".into());
        remote.cwd = Some("/srv/proj".into());
        let local = entry("t1 shell", "t1");
        let mut demo = entry("shell2 (demo)", "demo-shell2");
        demo.machine = Some("box".into());
        let mut snap = hc::demo_snapshot("test");
        snap.terminals = vec![local, remote, demo];
        snap.machines = Vec::new();
        assert_eq!(
            origin_spawn_machine(&snap, Some(&snap.terminals[1])).as_deref(),
            Some("box")
        );
        assert_eq!(origin_spawn_machine(&snap, Some(&snap.terminals[0])), None);
        // Demo pane keeps its labelled machine (never sent).
        assert_eq!(
            origin_spawn_machine(&snap, Some(&snap.terminals[2])).as_deref(),
            Some("box")
        );
        assert_eq!(origin_spawn_machine(&snap, None), None);
        // herdr.run: explicit wins, "local" opts out of
        // inheritance, absent inherits the origin machine.
        assert_eq!(run_spawn_machine(Some("other"), Some("box")).as_deref(), Some("other"));
        assert_eq!(run_spawn_machine(Some("local"), Some("box")), None);
        assert_eq!(run_spawn_machine(None, Some("box")).as_deref(), Some("box"));
        assert_eq!(run_spawn_machine(Some(""), Some("box")).as_deref(), Some("box"));
        assert_eq!(run_spawn_machine(None, None), None);
        // Failure status names the machine.
        assert_eq!(
            spawn_failed("new terminal", Some("box"), "boom"),
            "new terminal on box failed: boom"
        );
        assert_eq!(
            spawn_failed("new terminal", None, "boom"),
            "new terminal failed: boom"
        );
    }

    #[test]
    fn space_rename_commit_demo_and_fresh_default() {
        // #459: demo rename labels locally; fresh rename
        // with unchanged default is a keep, not a write.
        let mut snap = hc::demo_snapshot("test");
        snap.live = false;
        let mut app = App::default();
        app.selected = 0;
        assert!(app.start_current_space_rename(&snap));
        let r = app.space_rename.as_mut().unwrap();
        assert_eq!(r.text, "herdr-rtui");
        r.text = "renamed space".into();
        let cfg = config::Config::default();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("renamed space"), "{msg}");
        assert!(snap
            .terminals
            .iter()
            .filter(|t| t.space.as_deref() == Some("renamed space"))
            .count()
            >= 1);
        assert!(snap.terminals[0].space_id.is_some());
        // Empty name keeps old.
        assert!(app.start_current_space_rename(&snap));
        app.space_rename.as_mut().unwrap().text = "  ".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("kept"), "{msg}");
        // Default name from folder.
        assert_eq!(space_default_name(Some("/tmp/my proj")), "my proj");
        assert_eq!(space_default_name(Some("/")), "main");
        assert_eq!(space_default_name(None), "main");
    }

    #[test]
    fn pending_placeholder_swap_preserves_selection_draft_tree() {
        // refs #478: placeholder placed in a split, draft
        // typed while starting; swap to the real terminal
        // keeps selection, tree position, and draft owner.
        let mut placeholder = hc::starting_shell_entry(
            "shell2",
            None,
            None,
            Some("s-1".into()),
            Some("proj".into()),
        );
        placeholder.space = Some("renamed".into());
        let ph = placeholder.address.clone();
        assert!(hc::is_pending_address(&ph));
        assert!(placeholder.output[0].contains("starting shell"));
        let mut snap = hc::Snapshot {
            source: "test".into(),
            live: true,
            terminals: vec![entry("t1 shell", "t1"), placeholder],
            machines: vec![],
            socket: None,
            diagnostic: vec![],
            hc_missing: false,
            stale: false,
        };
        let mut app = App::default();
        app.selected = 1;
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, &ph));
        app.input = "echo hi".into();
        app.input_owner = Some(ph.clone());
        app.tabs[0].selected_address = Some(ph.clone());
        app.tabs[0].split = app.split.clone();
        // Pinning a placeholder is refused honestly.
        assert!(app.toggle_pin(&snap).contains("still starting"));
        // Program keys are not delivered to a placeholder.
        let (tx, _rx) = std::sync::mpsc::channel();
        let msg = dispatch_program_keys(&snap, &app, vec!["enter".into()], &tx);
        assert!(msg.contains("starting shell"), "{msg}");
        assert!(msg.contains("not delivered"), "{msg}");
        // Real terminal lists; candidate ignores before/claimed.
        snap.terminals.push(entry("t2 shell2", "t2"));
        let pending = PendingSpawn {
            placeholder: ph.clone(),
            name: "shell2".into(),
            before: vec!["t1".into()],
            rx: None,
            what: "new terminal".into(),
            machine: None,
            started: std::time::Instant::now(),
            last_poll: std::time::Instant::now(),
        };
        assert_eq!(
            pending_candidate(&snap, &pending, &[]).as_deref(),
            Some("t2")
        );
        assert_eq!(pending_candidate(&snap, &pending, &["t2".into()]), None);
        let (space_id, space_name) = swap_placeholder(&mut app, &mut snap, &ph, "t2");
        assert_eq!(space_id.as_deref(), Some("s-1"));
        assert_eq!(space_name.as_deref(), Some("renamed"));
        assert_eq!(snap.terminals.len(), 2);
        assert_eq!(snap.terminals[app.selected].address, "t2");
        assert_eq!(app.input_owner.as_deref(), Some("t2"));
        assert_eq!(app.input, "echo hi");
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1".to_string(), "t2".to_string()]
        );
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t2"));
        // Failure placeholder: reason in pane + status.
        let mut snap2 = hc::Snapshot {
            terminals: vec![hc::starting_shell_entry("shell3", None, None, None, None)],
            ..snap.clone()
        };
        let pending2 = PendingSpawn {
            placeholder: snap2.terminals[0].address.clone(),
            name: "shell3".into(),
            before: vec![],
            rx: None,
            what: "new terminal".into(),
            machine: Some("box".into()),
            started: std::time::Instant::now(),
            last_poll: std::time::Instant::now(),
        };
        let msg = fail_placeholder(&mut snap2, &pending2, "hc run exited 3", "Ctrl+b");
        assert!(msg.contains("on box failed"), "{msg}");
        assert_eq!(snap2.terminals[0].status.as_deref(), Some("failed"));
        assert!(
            snap2.terminals[0].output.join(" ").contains("starting shell failed: hc run exited 3"),
            "{:?}",
            snap2.terminals[0].output
        );
    }

    #[test]
    fn pin_tab_toggle_unavailable_restore_persist() {
        // Slice 2: pin = tab machine·name,
        // unpin = close tab, pane gone = tab stays
        // unavailable, restore + settings round-trip.
        let mut a1 = entry("t1 a1", "t1");
        a1.cwd = Some("/work/alpha".into());
        a1.status = Some("blocked".into());
        let mut b1 = entry("box/t9 claude", "box/t9");
        b1.machine = Some("box".into());
        b1.space = Some("api".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let mut app = App::default();
        app.selected = 1;
        let msg = app.toggle_pin(&snap);
        assert!(msg.contains("box\u{b7}claude") && !msg.contains("\u{2691}"), "{msg}");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[0].name, "box\u{b7}claude");
        assert!(app.pin_unavailable(&snap).is_none());
        // Pane gone: tab stays, unavailable, not dropped.
        let gone = hc::Snapshot { terminals: vec![snap.terminals[0].clone()], ..snap.clone() };
        let un = app.pin_unavailable(&gone).expect("unavailable pin");
        assert_eq!(un.machine, "box");
        assert_eq!(app.tabs.len(), 2, "never silently dropped");
        // Unavailable: no typing target. Selection still
        // indexes the fallback terminal, but attach /
        // draft / program keys must not go to it.
        app.clamp(gone.terminals.len());
        assert_eq!(gone.terminals[app.selected].address, "t1");
        assert_eq!(app.selected_address(&gone), None);
        let (tx, _rx) = std::sync::mpsc::channel();
        let msg = dispatch_program_keys(&gone, &app, vec!["enter".into()], &tx);
        assert!(
            msg.contains("box\u{b7}claude unavailable")
                && msg.contains("not delivered"),
            "{msg}"
        );
        // Saving the tab keeps the pin identity address.
        app.save_tab(&gone);
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("box/t9"));
        assert_eq!(app.pinned_tabs()[0].address, "box/t9");
        // Returns: reconnects by address.
        assert!(app.pin_unavailable(&snap).is_none());
        // Already pinned from main switches, no duplicate.
        assert!(app.switch_tab(1, &snap));
        app.selected = 1;
        assert!(app.toggle_pin(&snap).contains("already pinned"));
        assert_eq!(app.tabs.len(), 2);
        // Unpin = close tab; terminal untouched in snap.
        assert!(app.toggle_pin(&snap).contains("unpinned"));
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(snap.terminals.len(), 2);
        // Persistence round-trip through settings file.
        app.selected = 0;
        app.toggle_pin(&snap);
        let dir = std::env::temp_dir().join(format!("herdr-pin-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "{\"sidebar_width\": 24}\n").unwrap();
        let cfg = config::Config { persist_path: Some(path.clone()), ..Default::default() };
        cfg.persist_pinned_tabs(&app.pinned_tabs()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"pinned_tabs\"") && text.contains("/work/alpha") && text.contains("24"), "{text}");
        // Restore (always on, no gate): pinned tab back.
        let mut cfg2 = config::Config::default();
        cfg2.pinned_tabs = app.pinned_tabs();
        let mut app2 = App::default();
        app2.restore_pins(&cfg2);
        assert_eq!(app2.tabs.len(), 2);
        assert_eq!(app2.tabs[0].name, "local\u{b7}a1");
        assert_eq!(app2.active_tab, 1, "main stays active");
        // Chord: prefix+Shift+p, plain prefix+p untouched.
        let chord = config::parse_chord("prefix+shift+p").unwrap();
        assert_eq!(
            config::builtin_prefix_action(&chord, true, &Default::default()),
            Some(config::Action::PinToggle)
        );
        assert_eq!(config::action_for_command("pin.toggle"), config::Action::PinToggle);
        // Drawn unavailable frame: pill + pane title name
        // the pin, never the fallback terminal.
        let mut app3 = App::default();
        app3.selected = 1;
        app3.toggle_pin(&snap);
        app3.focus_pane = FocusPane::Pane;
        let cfg3 = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg3);
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pin-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            draw(
                f, &gone, &watcher, &mut hitboxes, None, &app3,
                "events: live", &cfg3, None, &layout,
                &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX,
            );
        })
        .unwrap();
        let buf = term.backend().buffer();
        let rows: Vec<String> = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let all = rows.join("\n");
        assert!(
            all.contains("box\u{b7}claude \u{2014} unavailable")
                && all.matches('\u{2691}').count() == 1,
            "pane title names pin, one tab flag:\n{all}"
        );
        let status = rows.last().unwrap();
        assert!(
            status.contains("unavailable") && !status.contains("Pane t1"),
            "pill names pin, not fallback: {status:?}"
        );
    }

    #[test]
    fn pin_highlight_follows_pane_short_inactive_no_flag() {
        // Refs #402: selecting a non-pin pane while on
        // the pinned tab moves active/highlight to main;
        // inactive pin is short initials, dim (no tint
        // that reads as a second highlight),
        // no fill; flag only on current pane header;
        // hover names full.
        let mut a1 = entry("t1 claude", "t1");
        a1.cwd = Some("/work/alpha".into());
        let mut b1 = entry("t2 codex", "t2");
        b1.cwd = Some("/work/beta".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pin402-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let draw_buf = |app: &App| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                draw(
                    f, &snap, &watcher, &mut hitboxes, None, app,
                    "events: live", &cfg, None, &layout,
                    &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX,
                );
            })
            .unwrap();
            term.backend().buffer().clone()
        };
        let row0 = |buf: &ratatui::buffer::Buffer| -> String {
            (0..buf.area.width).map(|x| buf[(x, 0)].symbol()).collect()
        };
        let mut app = App::default();
        app.selected = 0;
        app.toggle_pin(&snap);
        assert_eq!(app.active_tab, 0);
        let buf = draw_buf(&app);
        let top = row0(&buf);
        assert!(top.contains("1 local\u{b7}claude"), "focused full: {top:?}");
        // Merged top row (refs #487): the current pane's
        // pin/unpin flag lives in the tab row now.
        assert!(top.contains('\u{2691}'), "merged flag: {top:?}");
        let pin_x = top[..top.find("local").unwrap()].chars().count() as u16;
        let fill = buf[(pin_x, 0)].bg;
        assert_ne!(fill, color(&cfg.palette.chrome), "focused pin filled");
        // Switch to non-pin pane (sidebar j): highlight moves.
        app.selected = 1;
        assert!(app.sync_pin_tab_selection(&snap));
        assert_eq!(app.active_tab, 1, "main active again");
        assert_eq!(snap.terminals[app.selected].address, "t2");
        let buf = draw_buf(&app);
        let top = row0(&buf);
        assert!(top.contains("t2\u{b7}local\u{b7}codex"), "main identity t-id host pane no number: {top:?}");
        assert!(top.contains("1lc"), "inactive folded 1lc: {top:?}");
        assert!(!top.contains("local\u{b7}claude"), "full only focused/hover: {top:?}");
        let all: String = (0..buf.area.height)
            .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(all.matches('\u{2691}').count(), 1, "one flag, beside active tab:\n{all}");
        let short_x = top[..top.find("1lc").unwrap()].chars().count() as u16;
        // Host group fill, muted while folded (focused
        // full fill wins); text readable on it.
        let host = color(&machine_color_hex("local", &cfg).unwrap());
        let muted = blend_color(host, color(&cfg.palette.chrome), 0.45);
        assert_eq!(buf[(short_x, 0)].bg, muted, "folded host fill muted");
        assert_eq!(buf[(short_x + 1, 0)].bg, muted, "host char on host fill");
        assert_eq!(buf[(short_x, 0)].fg, fg_on(muted), "readable on fill");
        let main_x = top[..top.find("codex").unwrap()].chars().count() as u16;
        assert_ne!(buf[(main_x, 0)].bg, color(&cfg.palette.chrome), "main filled");
        // Hover target over short pin names the full pin.
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout,
        );
        let hover = targets
            .iter()
            .find(|t| t.kind == ChromeKind::PinTab(0))
            .expect("pin hover target");
        assert_eq!(hover.label, "local\u{b7}claude");
        assert!(short_x >= hover.x && short_x < hover.x + hover.w);
        // Flag target beside the active tab label only
        // (refs #631); no duplicate pane flag.
        assert_eq!(
            targets.iter().filter(|t| matches!(t.kind, ChromeKind::FlagTab(_))).count(),
            1
        );
        assert!(!targets.iter().any(|t| matches!(t.kind, ChromeKind::PinPane(_))));
        // Space switch first (sets active_space=alpha),
        // then pin, then select beta pane: shown space
        // and main fill must follow to beta, not keep
        // the old pin space identity (refs #402 reopen).
        let mut app4 = App::default();
        app4.sync_active_space(&snap);
        assert_eq!(
            app4.select_space(
                &snap,
                &SpaceId::dir("local", "/work/alpha", "/w/alpha")
            ),
            Some(SpaceId::dir("local", "/work/alpha", "/w/alpha"))
        );
        app4.sync_active_space(&snap);
        app4.toggle_pin(&snap);
        assert_eq!(app4.active_tab, 0);
        app4.selected = 1;
        assert!(app4.sync_pin_tab_selection(&snap));
        app4.sync_active_space(&snap);
        assert_eq!(app4.active_tab, 1);
        assert_eq!(
            app4.shown_space(&snap),
            Some(SpaceId::dir("local", "/work/beta", "/w/beta")),
            "shown space follows pane, not old pin space"
        );
        let buf = draw_buf(&app4);
        let top = row0(&buf);
        let main_x = top[..top.find("codex").unwrap()].chars().count() as u16;
        let host_fill = color(&machine_color_hex("local", &cfg).unwrap());
        assert_eq!(buf[(main_x, 0)].bg, host_fill, "main fill is host colour");
        // Empty space stays shown (selection unchanged).
        let mut app5 = App::default();
        app5.sync_active_space(&snap);
        app5.active_space = Some(SpaceId::new("local", "empty"));
        app5.sync_active_space(&snap);
        assert_eq!(
            app5.shown_space(&snap),
            Some(SpaceId::new("local", "empty"))
        );
        // Unavailable pin: merely viewing it stays (the
        // selection index is only a fallback), but
        // selecting another pane leaves it — the #403
        // early-return trapped the highlight there.
        let mut c1 = entry("t3 shell", "t3");
        c1.cwd = Some("/work/gamma".into());
        let gone = hc::Snapshot {
            terminals: vec![snap.terminals[1].clone(), c1],
            ..snap.clone()
        };
        assert!(app.switch_tab(0, &gone));
        assert!(app.pin_unavailable(&gone).is_some());
        assert!(!app.sync_pin_tab_selection(&gone), "viewing stays");
        assert_eq!(app.active_tab, 0);
        // j/k / sidebar / Alt jump to another pane: leave.
        let fallback = gone.terminals[app.selected].address.clone();
        app.selected = usize::from(app.selected == 0);
        assert!(app.sync_pin_tab_selection(&gone), "selecting other leaves");
        assert_eq!(app.active_tab, 1, "main active, pin not highlighted");
        assert_ne!(gone.terminals[app.selected].address, fallback);
        // Explicit pick of the fallback pane itself leaves too.
        assert!(app.switch_tab(0, &gone));
        assert!(!app.sync_pin_tab_selection(&gone), "viewing stays again");
        assert!(app.force_leave_pin_tab(&gone), "explicit pick leaves");
        assert_eq!(app.active_tab, 1);
    }

    #[test]
    fn pin_leave_lands_owning_tab_or_main_642() {
        // refs #642 (F4 pick B): leaving a pin tab by
        // picking another pane lands on that pane's
        // owning layout/flagged tab (layout shown, pane
        // selected), else main — never the first
        // non-pin tab, and another tab's saved
        // selection is never rewritten by the landing.
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: ["t1", "t2", "t3", "t4", "t5"]
                .iter()
                .map(|a| entry(&format!("{a} shell"), a))
                .collect(),
            machines: vec![], socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let tree3 = || {
            let mut tree = PaneTree::leaf("t1");
            tree.split("t1", SplitDir::Vertical, "t2");
            tree.split("t2", SplitDir::Horizontal, "t3");
            tree
        };
        let pin_tab = |addr: &str| {
            TabState::pinned(config::PinnedTab {
                machine: "local".into(), space: "alpha".into(),
                address: addr.into(), name: "pinme".into(),
            })
        };
        let mut bronco = TabState::new("bronco");
        bronco.flagged = true;
        bronco.split = Some(tree3());
        bronco.selected_address = Some("t2".into());
        bronco.tree_focus = Some("t2".into());
        // Flagged copy and its ordinary source both
        // contain t3: the flagged tab (left) wins.
        let mut source = TabState::new("source");
        source.split = Some(tree3());
        source.selected_address = Some("t1".into());
        let mut app = App {
            tabs: vec![bronco, pin_tab("t5"), source, TabState::new("main")],
            active_tab: 1,
            selected: 2, // t3, owned by bronco
            ..Default::default()
        };
        assert!(app.force_leave_pin_tab(&snap), "pick leaves pin");
        assert_eq!(app.tabs[app.active_tab].name, "bronco",
            "flagged-owned pane lands on its flagged tab");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t3"));
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1", "t2", "t3"],
            "layout shown, not the pane alone"
        );
        assert_eq!(
            app.tabs[0].selected_address.as_deref(), Some("t2"),
            "landing does not rewrite saved selection"
        );
        // In-tree focus then remembers the pick, and a
        // later save keeps it in-tree (not corruption).
        app.note_tree_focus(&snap);
        assert_eq!(app.tabs[0].tree_focus.as_deref(), Some("t3"));
        // Back on the pin, pick an unowned pane: main,
        // and bronco's saved selection is untouched.
        assert!(app.switch_tab(1, &snap));
        let bronco_saved = app.tabs[0].selected_address.clone();
        app.selected = 3; // t4, in no layout
        assert!(app.force_leave_pin_tab(&snap));
        assert_eq!(app.tabs[app.active_tab].name, "main",
            "unowned pane lands on main, not first non-pin");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t4"));
        assert!(app.split.is_none(), "main shows the pane alone");
        assert_eq!(app.tabs[0].selected_address, bronco_saved,
            "flagged selection uncorrupted");
        assert!(app.switch_tab(0, &snap));
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t3"),
            "returning to bronco lands in-tree, not on t4");
        // Ordinary (unflagged) layout tab owns too.
        let mut shell = TabState::new("shell");
        shell.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        shell.selected_address = Some("t1".into());
        let mut app = App {
            tabs: vec![pin_tab("t5"), shell, TabState::new("main")],
            active_tab: 0,
            selected: 1, // t2
            ..Default::default()
        };
        assert!(app.sync_pin_tab_selection(&snap));
        assert_eq!(app.tabs[app.active_tab].name, "shell");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        // Unavailable pin, explicit pick of an owned
        // pane: same owning-tab landing.
        let mut bronco = TabState::new("bronco");
        bronco.flagged = true;
        bronco.split = Some(tree3());
        bronco.selected_address = Some("t1".into());
        let mut app = App {
            tabs: vec![bronco, pin_tab("t9"), TabState::new("main")],
            active_tab: 1,
            selected: 1, // t2
            ..Default::default()
        };
        assert!(app.pin_unavailable(&snap).is_some());
        assert!(app.force_leave_pin_tab(&snap));
        assert_eq!(app.tabs[app.active_tab].name, "bronco");
        assert_eq!(app.selected_address(&snap).as_deref(), Some("t2"));
        // Pin-only (no main anchor): main is recreated
        // anchored right for an unowned pick.
        let mut app = App {
            tabs: vec![pin_tab("t5")],
            active_tab: 0,
            selected: 3, // t4
            ..Default::default()
        };
        assert!(app.force_leave_pin_tab(&snap));
        assert_eq!(app.tabs.len(), 2);
        assert!(app.tabs[0].pin.is_some(), "pin stays left");
        assert_eq!(app.tabs[app.active_tab].name, "main");
        assert_eq!(app.active_tab, 1, "main anchored right");
    }

    #[test]
    fn pin_order_pins_others_main_fold_by_focus() {
        let mut a1 = entry("t1 claude", "t1");
        a1.cwd = Some("/work/alpha".into());
        let mut b1 = entry("t2 codex", "t2");
        b1.cwd = Some("/work/beta".into());
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![a1, b1], machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let cfg = config::Config {
            pinned_tabs: vec![config::PinnedTab {
                machine: "local".into(), space: "alpha".into(),
                address: "t1".into(), name: "claude".into(),
            }],
            ..Default::default()
        };
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.restore_pins(&cfg);
        // Pins left, other tabs, main anchored right
        // unnumbered; pin=1 (Alt+1), main active.
        assert!(app.tabs[0].pin.is_some());
        assert_eq!(app.tabs[1].name, "main");
        assert_eq!(app.active_tab, 1);
        let labels = tab_labels_snap(&app, Some(&snap), config::IconSet::Unicode);
        assert_eq!(labels[0], "1lc", "{labels:?}");
        assert_eq!(labels[1], "\u{2691} t1\u{b7}local\u{b7}claude", "main identity full unfocused, flag beside label: {labels:?}");
        assert_eq!(tab_index_for_number(&app, 0), Some(0), "Alt+1 pin");
        assert_eq!(tab_index_for_number(&app, 1), None, "main unnumbered");
        let regions = tab_regions_snap(100, &app, 2, Some(&snap), None, true, config::IconSet::Unicode);
        assert_eq!(regions[1], (80, 97, 1), "main identity beside marker without cluster, grows left: {regions:?}");
        // Other tabs go between pins and main.
        app.new_tab("shell", &snap);
        assert_eq!(
            app.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["local\u{b7}claude", "shell", "main"]
        );
        assert_eq!(app.active_tab, 1, "new tab active at its number");
        assert!(app.switch_tab(2, &snap));
        // No close x on folded pin or on the main
        // identity (refs #627), focused or not.
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert!(!targets.iter().any(|t| t.kind == ChromeKind::CloseTab(2)));
        assert!(!targets.iter().any(|t| t.kind == ChromeKind::CloseTab(0)));
        app.focus_pane = FocusPane::Pane;
        let labels = tab_labels_snap(&app, Some(&snap), config::IconSet::Unicode);
        assert_eq!(labels[2], "\u{2691} t1\u{b7}local\u{b7}claude", "main identity same text focused: {labels:?}");
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert!(!targets.iter().any(|t| t.kind == ChromeKind::CloseTab(2)));
        // Focus pin tab + pane: full label.
        assert!(app.switch_tab(0, &snap));
        app.focus_pane = FocusPane::Pane;
        app.selected = 0;
        let labels = tab_labels_snap(&app, Some(&snap), config::IconSet::Unicode);
        assert!(labels[0].contains("1 local\u{b7}claude"), "{labels:?}");
        // Sidebar focus: folded again, still active tab.
        app.focus_pane = FocusPane::Sidebar;
        let labels = tab_labels_snap(&app, Some(&snap), config::IconSet::Unicode);
        assert_eq!(labels[0], "\u{2691} 1lc", "active folded pin keeps flag: {labels:?}");
        // Host char identity colour in drawn frame.
        let mod_path = std::env::temp_dir()
            .join(format!("herdr-rtui-pinleft-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"x"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| { draw(f, &snap, &watcher, &mut hitboxes, None, &app,
            "events: live", &cfg, None, &layout,
            &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX); }).unwrap();
        let buf = term.backend().buffer().clone();
        let top: String = (0..100).map(|x| buf[(x, 0)].symbol()).collect();
        let host_x = top[..top.find("1lc").unwrap()].chars().count() as u16 + 1;
        let host = color(&machine_color_hex("local", &cfg).unwrap());
        // Active-but-folded (sidebar focus): full host
        // fill; inactive folded is the muted blend.
        assert_eq!(buf[(host_x, 0)].bg, host, "active folded host fill: {top:?}");
        assert_eq!(buf[(host_x, 0)].fg, fg_on(host), "readable on fill");
        // Machine-qualify: remote pin t1 != local t1.
        let pin = config::PinnedTab { machine: "box".into(), space: "alpha".into(),
            address: "t1".into(), name: "claude".into() };
        assert!(!app.pin_matches(&snap, &pin, &snap.terminals[0]));
        // Machine switch: Alt+Shift+number parsing +
        // j/k cycle only that machine's panes (wrap).
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('!'), KeyModifiers::ALT)), Some(0));
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT | KeyModifiers::SHIFT)), Some(1));
        assert_eq!(alt_shift_digit(&KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT)), None);
        assert_eq!(alt_digit(&KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT)), Some(0));
        assert_eq!(alt_digit(&KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT | KeyModifiers::SHIFT)), None);
        let mut remote = entry("t3 shell", "box/t3");
        remote.machine = Some("box".into());
        let snap2 = hc::Snapshot { terminals: vec![
            snap.terminals[0].clone(), snap.terminals[1].clone(), remote],
            ..snap.clone() };
        assert_eq!(app.switch_machine(&snap2, 1).as_deref(), Some("box"));
        assert_eq!(app.selected, 2);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 2, "only box panes cycle");
        assert_eq!(app.switch_machine(&snap2, 0).as_deref(), Some("local"));
        assert_eq!(app.selected, 0);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 1);
        assert!(app.cycle_machine_pane(&snap2, true));
        assert_eq!(app.selected, 0, "wraps within local");
        assert!(app.cycle_machine_pane(&snap2, false));
        assert_eq!(app.selected, 1);
        // Flag beside the active tab label, focus or not
        // (refs #631); pane flag only with no tab bar.
        app.focus_pane = FocusPane::Pane;
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert_eq!(targets.iter().filter(|t| matches!(t.kind, ChromeKind::FlagTab(_))).count(), 1);
        assert!(!targets.iter().any(|t| matches!(t.kind, ChromeKind::PinPane(_))));
        app.focus_pane = FocusPane::Sidebar;
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        assert_eq!(targets.iter().filter(|t| matches!(t.kind, ChromeKind::FlagTab(_))).count(), 1,
            "flag visible with focus outside the pane");
        let no_bar = config::Config { show_tab_bar: false, ..cfg.clone() };
        app.focus_pane = FocusPane::Pane;
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &no_bar, &app, &snap, &layout);
        assert!(targets.iter().any(|t| t.kind == ChromeKind::PinPane(app.selected)),
            "pane flag returns with no tab bar");
    }

    #[test]
    fn flag_layout_copy_name_prompt_dedupe_unflag_persist_631() {
        // Refs #631: flag the layout, not the pane.
        // Copy tree+stack+selected to a named numbered
        // tab, name prompt first, already-flagged
        // switches, unflag keeps panes, single pins.
        let terminals: Vec<hc::Entry> = (1..=5)
            .map(|i| {
                let mut e = entry(&format!("t{i} shell{i}"), &format!("t{i}"));
                e.cwd = Some("/work/alpha".into());
                e
            })
            .collect();
        let mut snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals, machines: vec![],
            socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };
        let tree = PaneTree::Row(vec![
            (0.5, PaneTree::Column(vec![
                (0.5, PaneTree::leaf("t1")),
                (0.5, PaneTree::leaf("t2")),
            ])),
            (0.5, PaneTree::Column(vec![
                (0.5, PaneTree::leaf("t3")),
                (0.5, PaneTree::leaf("t4")),
            ])),
        ]);
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.split = Some(tree.clone());
        app.stack = false;
        app.selected = 2; // t3
        app.focus_pane = FocusPane::Sidebar; // focus outside pane
        app.tabs[0].split = Some(tree.clone());
        app.tabs[0].selected_address = Some("t3".into());
        // Honest wording everywhere, flag always visible.
        assert_eq!(app.flag_action_label(), "flag layout (4 panes)");
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app, &snap, &layout);
        let flag = targets.iter()
            .find(|t| matches!(t.kind, ChromeKind::FlagTab(_)))
            .expect("tab flag with focus outside pane");
        assert_eq!(flag.label, "flag layout (4 panes)");
        assert_eq!(flag.glyph, "\u{2691}");
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(l, _, k, _)| {
            l == "flag layout (4 panes)"
                && matches!(k, ChromeKind::FlagTab(_))
        }), "menu row names layout: {items:?}");
        // Name prompt first: prefilled, pre-selected.
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("type the name"), "{msg}");
        let prompt = app.space_rename.as_ref().expect("name prompt");
        assert_eq!(prompt.target, RenameTarget::FlagLayout);
        assert!(prompt.selected_all && !prompt.text.is_empty(),
            "prefilled suggestion: {prompt:?}");
        assert_eq!(app.tabs.len(), 1, "nothing flagged before Enter");
        // Empty name flags nothing.
        app.space_rename.as_mut().unwrap().text = "  ".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(msg.contains("empty name"), "{msg}");
        assert_eq!(app.tabs.len(), 1);
        // Typed name flags a copy and switches to it.
        app.toggle_flag(&snap);
        app.space_rename.as_mut().unwrap().text = "bronco".into();
        let msg = commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert_eq!(msg, "flagged bronco\u{b7}4p");
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0, "flagged tab left, switched to it");
        assert!(app.tabs[0].flagged && app.tabs[0].name == "bronco");
        assert_eq!(app.tabs[0].split, Some(tree.clone()));
        assert!(!app.tabs[0].stack, "stack mode copied");
        assert_eq!(app.tabs[0].selected_address.as_deref(), Some("t3"));
        assert_eq!(snap.terminals[app.selected].address, "t3");
        assert_eq!(app.tabs[1].name, "main");
        assert_eq!(app.tabs[1].split, Some(tree.clone()),
            "copy, not move: main keeps its layout");
        assert_eq!(tab_index_for_number(&app, 0), Some(0), "Alt+1 returns");
        let labels = tab_labels_snap(&app, Some(&snap), config::IconSet::Unicode);
        assert_eq!(labels[0], "\u{2691} \u{256d} 1 bronco\u{b7}4p \u{256e}", "{labels:?}");
        assert_eq!(app.flag_action_label(), "unflag layout (4 panes)");
        // Switch away in main (selection outside tree),
        // flag again: already-flagged switches, no dup.
        assert!(app.switch_tab(1, &snap));
        app.selected = 4; // t5, outside the tree
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("already flagged"), "{msg}");
        assert_eq!(app.tabs.len(), 2, "no duplicate");
        assert_eq!(app.active_tab, 0);
        assert!(app.space_rename.is_none(), "no prompt for a duplicate");
        assert_eq!(snap.terminals[app.selected].address, "t3",
            "flagged selected pane restored");
        // Persistence: flagged + tree + stack round-trip.
        let saved = app.layout_tabs(&snap);
        assert_eq!(saved.len(), 1);
        assert!(saved[0].flagged && saved[0].name == "bronco");
        let mut cfg2 = config::Config::default();
        cfg2.layout_tabs = saved;
        let mut app2 = App::default();
        app2.restore_layout_tabs(&cfg2);
        assert_eq!(app2.tabs.len(), 2);
        assert!(app2.tabs[0].flagged);
        assert_eq!(app2.tabs[0].split, Some(tree.clone()));
        assert_eq!(app2.active_tab, 0,
            "restart lands last active tab (refs #645)");
        let labels = tab_labels_snap(&app2, Some(&snap), config::IconSet::Unicode);
        assert!(labels[0].contains("bronco\u{b7}4p"),
            "active flagged full label: {labels:?}");
        let targets = chrome_targets(
            ratatui::layout::Rect::new(0, 0, 100, 24), &cfg, &app2, &snap, &layout);
        let hover = targets.iter()
            .find(|t| t.kind == ChromeKind::PinTab(0))
            .expect("flagged hover target");
        assert_eq!(hover.label, "bronco\u{b7}4p");
        // Unflag: tab removed, panes keep running, main.
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("unflagged bronco\u{b7}4p"), "{msg}");
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].name, "main");
        assert_eq!(app.active_tab, 0);
        assert_eq!(snap.terminals.len(), 5, "panes keep running");
        assert_eq!(snap.terminals[app.selected].address, "t3");
        // Stack mode copies too; a flagged tab named
        // "main" is still a flagged layout, not the anchor.
        app.stack = true;
        app.toggle_flag(&snap);
        app.space_rename.as_mut().unwrap().text = "main".into();
        commit_rename(&mut app, &mut snap, &cfg).unwrap();
        assert!(app.tabs[0].flagged && app.tabs[0].stack);
        assert!(!is_main_tab(&app, 0));
        assert_eq!(app.layout_tabs(&snap).len(), 1,
            "flagged main-named tab persists");
        // Single pane unchanged: pin, then unpin.
        let mut app3 = App::default();
        app3.selected = 0;
        assert_eq!(app3.flag_action_label(), "pin pane as tab");
        assert!(app3.toggle_flag(&snap).contains("pinned"));
        assert!(app3.tabs[0].pin.is_some() && !app3.tabs[0].flagged);
        assert!(app3.toggle_flag(&snap).contains("unpinned"));
        assert_eq!(app3.tabs.len(), 1);
        // A still-starting pane refuses honestly.
        let mut app4 = App::default();
        app4.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "pending-1"));
        app4.selected = 0;
        assert!(app4.toggle_flag(&snap).contains("still starting"));
        assert!(app4.space_rename.is_none());
    }

    #[test]
    fn read_failure_keeps_last_good_74() {
        let mut t = entry("t3 opencode", "t3");
        assert!(apply_read_result(&mut t, Ok(vec!["agent screen".into()])));
        assert_eq!(t.output, vec!["agent screen"]);
        assert!(t.read_error.is_none());
        // EAGAIN/timeout: screen kept, error surfaced.
        assert!(apply_read_result(
            &mut t,
            Err("terminal.read: reply timed out".into())
        ));
        assert_eq!(t.output, vec!["agent screen"], "never blanked");
        assert!(t.read_error.as_deref().unwrap().contains("timed out"));
        // Empty alt-screen read: also kept.
        assert!(apply_read_result(&mut t, Ok(vec![])));
        assert_eq!(t.output, vec!["agent screen"]);
        assert!(t.read_error.as_deref().unwrap().contains("alt-screen"));
        // Recovery clears the error.
        assert!(apply_read_result(&mut t, Ok(vec!["new screen".into()])));
        assert_eq!(t.output, vec!["new screen"]);
        assert!(t.read_error.is_none());
        // No last good: placeholder, not blank.
        let mut t = entry("t1", "t1");
        apply_read_result(&mut t, Err("boom".into()));
        assert!(t.output[0].contains("terminal.read failed: boom"));
        let mut t = entry("t1", "t1");
        apply_read_result(&mut t, Ok(vec![]));
        assert!(t.output[0].contains("empty screen"));
        // Backoff: 1s, then doubling capped at 8s.
        assert_eq!(read_poll_delay(0), Duration::from_secs(1));
        assert_eq!(read_poll_delay(1), Duration::from_secs(2));
        assert_eq!(read_poll_delay(2), Duration::from_secs(4));
        assert_eq!(read_poll_delay(9), Duration::from_secs(8));
    }

    #[test]
    fn read_poll_want_polls_shown_pty_panes_492() {
        // #492 design A: selected + split + shown mod
        // `pty_pane` terminals, deduped; unshown terminals
        // are not polled.
        let terminals = vec![
            entry("selterm", "t1"),
            entry("pinterm", "t2"),
            entry("agent claude", "t3"),
            entry("unshown", "t4"),
            entry("starting", "pending-1"),
        ];
        // Dock tree: pinned non-selected twice (string and
        // object forms both land here as the resolved
        // address), selected again, a label-prefix pane, an
        // unknown id, and a pending placeholder.
        let dock = ratatui_shell::v_flex(vec![
            ratatui_shell::pty_pane("t2", Vec::new()),
            ratatui_shell::div(vec![
                ratatui_shell::pty_pane("t2", Vec::new()),
                ratatui_shell::pty_pane("t1", Vec::new()),
            ]),
            ratatui_shell::pty_pane("agent", Vec::new()),
            ratatui_shell::pty_pane("t99", Vec::new()),
            ratatui_shell::pty_pane("pending-1", Vec::new()),
            ratatui_shell::text("not a pane"),
        ]);
        // Overlay tree naming the pinned terminal by label.
        let overlay = ratatui_shell::v_flex(vec![
            ratatui_shell::pty_pane("pinterm", Vec::new()),
        ]);
        let want = read_poll_want(
            Some("t1".into()),
            vec!["t3".into(), "t1".into()],
            &[&dock, &overlay],
            &terminals,
        );
        assert_eq!(want, vec!["t1", "t3", "t2"]);
        // No shown mod tree: selected + split only, as
        // before #492; the pinned terminal drops out.
        let want = read_poll_want(
            Some("t1".into()),
            vec!["t3".into()],
            &[],
            &terminals,
        );
        assert_eq!(want, vec!["t1", "t3"]);
        // Nothing selected/shown: nothing polled, even
        // though terminals exist.
        assert!(read_poll_want(None, Vec::new(), &[], &terminals).is_empty());
    }

    #[test]
    fn machine_select_filter_detail_71() {
        // #71/#349: hierarchy nodes local-first (local
        // synthesized, terminal-derived/listed after),
        // m cycles, f focuses by folding other machines.
        let mut remote = entry("box/t3 opencode", "box/t3");
        remote.machine = Some("box".into());
        remote.status = Some("working".into());
        let mut boxm = entry("box", "box");
        boxm.detail = "connected".into();
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![entry("t1 shell", "t1"), remote],
            machines: vec![boxm, entry("laptop", "laptop")],
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false, stale: false,
        };
        let nodes = machine_nodes(&snap);
        assert_eq!(
            nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            vec!["local", "box", "laptop"],
            "local first even when hc lists only remotes"
        );
        assert_eq!(
            nodes[0].terminals, 1,
            "unknown-machine terminal under local"
        );
        assert_eq!(nodes[2].terminals, 0, "empty machine still shown");
        let mut app = App::default();
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, Some(0));
        assert_eq!(app.selected_machine_key(&snap).as_deref(), Some("local"));
        assert!(app
            .machine_detail(&snap)
            .unwrap()
            .contains("not in machine.list"));
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine_key(&snap).as_deref(), Some("box"));
        assert_eq!(
            app.machine_detail(&snap).as_deref(),
            Some("connected \u{b7} 1 terminal")
        );
        // Focus: other machines fold, only box panes show;
        // j/k stay inside the unfolded machine.
        assert_eq!(app.toggle_machine_focus(&snap), Some(true));
        assert_eq!(app.visible_terminals(&snap), vec![1]);
        app.selected = 0;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1);
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1, "clamps inside focused machine");
        let rows = sidebar_rows(&snap, &app);
        assert!(
            rows.contains(&SidebarRow::Machine(0)),
            "folded local row stays"
        );
        assert!(rows.contains(&SidebarRow::Terminal(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(0)));
        assert!(rows.contains(&SidebarRow::MachineDetail));
        // f again unfolds all; m cycles then clears.
        assert_eq!(app.toggle_machine_focus(&snap), Some(false));
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, Some(2));
        app.cycle_machine(&snap);
        assert_eq!(app.selected_machine, None);
        assert!(!app.machine_focus);
    }

    #[test]
    fn spaces_sidebar_group_switch_filter_110() {
        // #110/#349: machine -> spaces -> panes hierarchy;
        // local synthesized when machine.list has only the
        // demo local entry / is empty.
        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        let spaces = app.spaces(&snap);
        assert_eq!(spaces.len(), 2);
        assert_eq!(spaces[0].id, SpaceId::new("local", "herdr-rtui"));
        assert_eq!(spaces[0].terminals, 2);
        assert_eq!(spaces[0].status.as_deref(), Some("blocked"));
        assert_eq!(spaces[1].name, "scratch");
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        assert_eq!(
            app.shown_space(&snap),
            Some(SpaceId::new("local", "herdr-rtui"))
        );
        let rows = sidebar_rows(&snap, &app);
        assert_eq!(
            rows,
            vec![
                SidebarRow::Machine(0),
                SidebarRow::Space(0),
                SidebarRow::Terminal(0),
                SidebarRow::Terminal(1),
                SidebarRow::Space(1),
                // scratch's plain idle shell collapses
                // into its space count (refs #768).
            ],
            "machine > spaces > panes, no flat sections"
        );
        // Switch space: select its first terminal; every
        // pane stays listed under its space.
        assert_eq!(
            app.cycle_space(&snap, true),
            Some(SpaceId::new("local", "scratch"))
        );
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        assert_eq!(app.selected, 2);
        assert_eq!(
            app.cycle_space(&snap, true),
            Some(SpaceId::new("local", "herdr-rtui"))
        );
        assert_eq!(app.selected, 0);
        // cwd folder grouping when the record has no space.
        let mut t = entry("t9 shell", "t9");
        t.cwd = Some("/home/u/projects/api".into());
        assert_eq!(terminal_space(&t), "api");
        t.cwd = None;
        assert_eq!(terminal_space(&t), "main");
        // No machines reported: local node synthesized,
        // hierarchy intact (never a flat/none section).
        let mut bare = snap.clone();
        bare.machines.clear();
        let nodes = machine_nodes(&bare);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].label, "local");
        assert_eq!(nodes[0].entry, None);
        assert_eq!(sidebar_rows(&bare, &app)[0], SidebarRow::Machine(0));
        // No terminals at all: local > main (0) placeholder.
        let mut empty = bare.clone();
        empty.terminals.clear();
        assert_eq!(
            sidebar_rows(&empty, &app),
            vec![
                SidebarRow::Machine(0),
                SidebarRow::Space(0),
                SidebarRow::Empty(4),
            ]
        );
        // #108: 30 terminals in a short sidebar: rows window to
        // the height and the selected row stays visible.
        let many: Vec<SidebarRow> = (0..30).map(SidebarRow::Terminal).collect();
        app.selected = 29;
        let window = sidebar_window(&many, &app, 10);
        assert_eq!(window.len(), 10);
        assert!(window.contains(&SidebarRow::Terminal(29)), "{window:?}");
        app.selected = 0;
        assert_eq!(sidebar_window(&many, &app, 10)[0], SidebarRow::Terminal(0));
        app.selected = 15;
        let window = sidebar_window(&many, &app, 10);
        assert!(window.contains(&SidebarRow::Terminal(15)), "{window:?}");
        assert_eq!(sidebar_window(&many, &app, 40).len(), 30);
        assert!(sidebar_window(&many, &app, 0).is_empty());
        let mut rows = many.clone();
        rows.push(SidebarRow::Machine(0));
        app.selected_machine = Some(0);
        let window = sidebar_window(&rows, &app, 10);
        assert!(window.contains(&SidebarRow::Machine(0)), "{window:?}");
        app.selected_machine = None;
    }

    #[test]
    fn sidebar_space_fold_rows_visible_and_hl_311() {
        // refs #311 A/B + h/l: folded space keeps its row
        // (count/status in draw), terminal rows hidden,
        // j/k skips them, selection inside a folded space
        // steps to the nearest visible neighbour.
        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        assert_eq!(
            app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch")),
            Some((1, true))
        );
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        let rows = sidebar_rows(&snap, &app);
        assert!(rows.contains(&SidebarRow::Space(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(2)), "{rows:?}");
        assert_eq!(app.visible_terminals(&snap), vec![0, 1]);
        // j from t2 (index 1) cannot enter folded scratch.
        app.selected = 1;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 1);
        // Marker toggle back: no switch, selection kept.
        assert_eq!(
            app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch")),
            Some((1, false))
        );
        assert_eq!(app.selected, 1);
        assert_eq!(app.visible_terminals(&snap), vec![0, 1, 2]);
        // h folds the selected terminal's space; the pane
        // selection stays, j steps out to the next visible.
        app.selected = 2;
        let (id, count, folded, changed) = app.set_selected_space_fold(&snap, true).unwrap();
        assert_eq!(
            (id.name.as_str(), count, folded, changed),
            ("scratch", 1, true, true)
        );
        assert_eq!(app.selected, 2, "folding keeps selection/pane");
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 1, "k from folded space -> nearest visible");
        // Folded first space: k clamps, j skips to scratch
        // (unfold scratch first — with every space folded
        // j/k correctly does nothing).
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        app.selected = 0;
        app.toggle_space_fold(&snap, &SpaceId::new("local", "herdr-rtui"));
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 0, "k at folded top clamps");
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 2, "j skips both folded terminals");
        app.toggle_space_fold(&snap, &SpaceId::new("local", "herdr-rtui"));
        app.selected = 1;
        // l unfolds (selected now in herdr-rtui: fold+unfold it).
        app.set_selected_space_fold(&snap, true);
        let (_, _, folded, changed) =
            app.set_selected_space_fold(&snap, false).unwrap();
        assert!(!folded && changed);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        // Switching to a folded space unfolds it.
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        assert_eq!(
            app.select_space(&snap, &SpaceId::new("local", "scratch"))
                .map(|id| id.name)
                .as_deref(),
            Some("scratch")
        );
        assert!(!app.is_folded(&SpaceId::new("local", "scratch")));
        assert_eq!(app.selected, 2);
    }

    #[test]
    fn sidebar_space_click_marker_vs_name_311() {
        // refs #311 A: marker zone folds only. Name click
        // enters the space stack (refs #556, supersedes
        // #311 B name-click fold).
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let rows = [SidebarRow::Space(0), SidebarRow::Terminal(0), SidebarRow::Space(1)];
        // No machines title (refs #487): first tree row
        // is the sidebar's top row.
        let y = geo.sidebar.y;
        // Bordered, padding 0: sidebar flush to the left
        // screen edge has no left border (refs #314), so
        // inner x = sidebar.x.
        let ix = geo.sidebar.x;
        // Space marker sits after the 2-cell hierarchy
        // indent (refs #349): cells ix+2..ix+4.
        assert_eq!(
            pane_at(&geo, &cfg, ix + 2, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 3, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 4, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );
        // Machine marker is the first two inner cells.
        let mrows = [SidebarRow::Machine(0), SidebarRow::Space(0)];
        assert_eq!(
            pane_at(&geo, &cfg, ix, y, &mrows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::MachineMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, ix + 2, y, &mrows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::Machine(0))))
        );
        // Padding shifts the marker zone with draw.
        let mut cfg2 = cfg.clone();
        cfg2.padding = 2;
        assert_eq!(
            pane_at(&geo, &cfg2, ix + 4, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg2, ix + 6, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );
        // Borderless: inner x = sidebar.x (+ padding).
        let mut cfg3 = cfg.clone();
        cfg3.border_style = ratatui_shell::BorderStyle::None;
        assert_eq!(
            pane_at(&geo, &cfg3, geo.sidebar.x + 2, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::SpaceMarker(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg3, geo.sidebar.x + 4, y, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::Space(0))))
        );

        let snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        // Shown space is herdr-rtui (selected t1): name
        // click enters its stack, never folds (refs #556).
        let (msg, refresh) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert_eq!(app.selected, 0);
        assert!(refresh);
        assert!(msg.unwrap().contains("space herdr-rtui stack (2 terminals)"));
        assert_eq!(
            app.space_stack.as_ref().map(|st| st.space.name.as_str()),
            Some("herdr-rtui")
        );
        // Name click again (slow click, not double):
        // still stacked, still not folded.
        app.last_space_click = None;
        let (msg, refresh) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(refresh);
        assert!(msg.unwrap().contains("space herdr-rtui stack (2 terminals)"));
        // #459: immediate second click on same space =
        // double-click rename (first click entered stack).
        let (msg, _) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(msg.unwrap().contains("rename space"));
        assert_eq!(
            app.space_rename.as_ref().map(|r| r.text.as_str()),
            Some("herdr-rtui")
        );
        app.space_rename = None;
        app.last_space_click = None;
        // Another space's name stacks that space instead,
        // keeping the original return pane (t1).
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(1));
        assert_eq!(app.selected, 2);
        assert_eq!(
            app.shown_space(&snap).map(|id| id.name).as_deref(),
            Some("scratch")
        );
        assert_eq!(
            app.space_stack
                .as_ref()
                .and_then(|st| st.return_address.as_deref()),
            Some("t1")
        );
        // Marker click on the other space folds only it,
        // never enters/leaves a stack.
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::SpaceMarker(0));
        assert!(app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert_eq!(app.selected, 2, "marker never switches");
        assert_eq!(
            app.space_stack.as_ref().map(|st| st.space.name.as_str()),
            Some("scratch")
        );
    }

    #[test]
    fn space_stack_members_cycle_join_leave_exit_556() {
        // refs #556: members = space's live panes in
        // sidebar order (not tab tree), ~ toggles, cycle
        // wraps, cd in joins / cd out + close leave,
        // exit restores exact tab+pane, 1-pane zero
        // title rows, large space +N more, zoom returns.
        let mk = |addr: &str, dir: &str| {
            let mut e = entry(&format!("{addr} shell"), addr);
            e.cwd = Some(dir.into());
            e.root_cwd = Some(dir.into());
            e
        };
        let mut snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                mk("t1", "/tmp/alpha"),
                mk("t2", "/tmp/beta"),
                mk("t3", "/tmp/alpha"),
                mk("t4", "/tmp/alpha"),
                mk("t5", "/tmp/gamma"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let alpha = terminal_space_id(&snap, &snap.terminals[0]);
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.tabs.push(TabState::new("two"));
        app.active_tab = 1;
        // Enter alpha from beta pane: last-used wins over
        // first; return point is beta pane on tab 1.
        app.space_last_used.insert(alpha.clone(), "t4".into());
        let msg = enter_space_stack(&mut app, &snap, &alpha).unwrap();
        assert!(msg.contains("stack (3 terminals)"), "{msg}");
        assert_eq!(app.selected, 3, "last-used expanded");
        assert_eq!(
            space_member_indices(&app, &snap, &alpha),
            vec![0, 2, 3],
            "sidebar order, beta/gamma excluded"
        );
        let output = ratatui::layout::Rect::new(0, 0, 100, 24);
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert_eq!(
            stack.titles.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            vec![0, 2]
        );
        assert_eq!(stack.expanded.0, 3);
        // Cycle wraps both ways (Alt+Up/Down, prefix+j/k).
        cycle_stack(&mut app, &snap, true);
        assert_eq!(app.selected, 0, "wrap to first");
        cycle_stack(&mut app, &snap, false);
        assert_eq!(app.selected, 3, "wrap back");
        // Zoom full-screen, back to space stack.
        app.zoom = Some(FocusPane::Pane);
        assert!(stack_layout(&app, &snap, output).is_none());
        app.zoom = None;
        assert!(stack_active(&app, &snap));
        // cd in joins: gamma pane cds into alpha.
        snap.terminals[4].root_cwd = Some("/tmp/alpha".into());
        snap.terminals[4].cwd = Some("/tmp/alpha".into());
        assert_eq!(space_member_indices(&app, &snap, &alpha), vec![0, 2, 3, 4]);
        // cd out of a collapsed pane leaves.
        snap.terminals[4].root_cwd = Some("/tmp/gamma".into());
        snap.terminals[4].cwd = Some("/tmp/gamma".into());
        assert_eq!(space_member_indices(&app, &snap, &alpha), vec![0, 2, 3]);
        // cd out of the expanded pane: neighbour at its
        // old position expands, stack stays.
        app.sync_active_space(&snap);
        snap.terminals[3].root_cwd = Some("/tmp/beta".into());
        snap.terminals[3].cwd = Some("/tmp/beta".into());
        app.sync_active_space(&snap);
        assert!(app.space_stack.is_some(), "expanded cd-out keeps stack");
        assert_eq!(app.selected, 2, "neighbour expanded");
        // Close the expanded pane: neighbour expands.
        snap.terminals.remove(2);
        app.sync_active_space(&snap);
        assert!(app.space_stack.is_some());
        assert_eq!(
            snap.terminals[app.selected].address, "t1",
            "close neighbour expanded"
        );
        // Selecting a pane outside exits to it.
        app.selected = 1;
        app.sync_active_space(&snap);
        assert!(app.space_stack.is_none(), "outside pick exits");
        assert_eq!(app.selected, 1);
        // ~ enters current pane's space, ~ again exits
        // restoring the exact return tab + pane.
        app.selected = 0;
        let msg = toggle_space_stack(&mut app, &snap);
        assert!(msg.contains("stack (1 terminal)"), "{msg}");
        // 1-pane space: zero title rows, expanded full.
        let stack = stack_layout(&app, &snap, output).unwrap();
        assert!(stack.titles.is_empty() && stack.more.is_none());
        assert_eq!(stack.expanded.1, output);
        assert!(cycle_stack(&mut app, &snap, true).is_none(), "1 pane no cycle");
        cycle_stack(&mut app, &snap, true);
        app.selected = 0;
        toggle_space_stack(&mut app, &snap);
        assert!(app.space_stack.is_none());
        assert_eq!(app.active_tab, 1, "return tab restored");
        assert_eq!(app.selected, 0, "return pane restored");
        // Large space: half-height cap + honest +N more.
        let mut big = snap.clone();
        big.terminals = (1..=8)
            .map(|i| mk(&format!("t{i}"), "/tmp/alpha"))
            .collect();
        let mut app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        enter_space_stack(&mut app, &big, &alpha).unwrap();
        let small = ratatui::layout::Rect::new(0, 0, 80, 12);
        let stack = stack_layout(&app, &big, small).unwrap();
        assert_eq!(stack.titles.len(), 5);
        assert_eq!(stack.more.map(|(_, n)| n), Some(2), "7 collapsed - 5");
        assert_eq!(stack.expanded.1.height, 6, "expanded keeps half");
        // Help names ~ + name click; marker folds only.
        let cfg = config::Config::default();
        let help = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(help.contains("~ / click name"), "{help}");
        assert!(help.contains("marker folds only"), "{help}");
        assert!(!help.contains("click again folds"), "{help}");
    }

    #[test]
    fn space_stack_split_refused_view_only_556() {
        // refs #556 blocker: explicit split beside/below
        // while space-stacked must not silently mutate
        // the tab split tree. Refused with feedback
        // naming the `~` exit (keys/menu/chrome share
        // split_refusal; drag edge + pane picker guard
        // too); after exit the same split is allowed.
        let mk = |addr: &str| {
            let mut e = entry(&format!("{addr} shell"), addr);
            e.cwd = Some("/tmp/alpha".into());
            e.root_cwd = Some("/tmp/alpha".into());
            e
        };
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![mk("t1"), mk("t2"), mk("t3")],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let alpha = terminal_space_id(&snap, &snap.terminals[0]);
        let mut app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t1", SplitDir::Vertical, "t2")),
            ..Default::default()
        };
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        let area = ratatui::layout::Rect::new(0, 0, 100, 28);
        for dir in [SplitDir::Vertical, SplitDir::Horizontal] {
            let msg = split_refusal(&app, "t1", dir, Some(area), true, "Ctrl+B")
                .expect("split refused while space-stacked");
            assert!(msg.contains("view-only"), "{msg}");
            assert!(msg.contains("~ exits"), "{msg}");
        }
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1".to_string(), "t2".to_string()],
            "tree untouched"
        );
        let msg = app.drop_drag(&snap, "t3", "t1", "right");
        assert!(msg.contains("~ exits"), "{msg}");
        app.pane_picker = Some((false, 3));
        let msg = app.activate_pane_picker(&snap, 3);
        assert!(msg.contains("~ exits"), "{msg}");
        assert_eq!(
            app.split.as_ref().unwrap().terminals(),
            vec!["t1".to_string(), "t2".to_string()],
            "drag/picker left tree untouched"
        );
        // After `~` exit the same split is allowed again.
        toggle_space_stack(&mut app, &snap);
        assert!(app.space_stack.is_none());
        assert_eq!(
            split_refusal(&app, "t1", SplitDir::Vertical, Some(area), true, "Ctrl+B"),
            None
        );
    }

    #[test]
    fn space_stack_exit_uniform_switch_paths_644() {
        // refs #644 F8: exit/restore lives in
        // switch_tab/close_tab/new_tab uniformly —
        // tab press (active included), Alt+digit,
        // prefix+digit, PinTab chrome, Alt+arrows,
        // menu/mod new/close, toggle pin/flag all exit
        // consistently; a failed cycle/press keeps the
        // stack; sidebar space-click on a pin tab
        // restores the return tab. Nothing persisted
        // wrongly: the return tab saves its return
        // pane, never the expanded member.
        let mk = |addr: &str, dir: &str| {
            let mut e = entry(&format!("{addr} shell"), addr);
            e.cwd = Some(dir.into());
            e.root_cwd = Some(dir.into());
            e
        };
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                mk("t1", "/tmp/alpha"),
                mk("t2", "/tmp/alpha"),
                mk("t3", "/tmp/beta"),
                mk("t4", "/tmp/beta"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let alpha = terminal_space_id(&snap, &snap.terminals[0]);
        // Stacked on main (return main/t3, expanded t2)
        // with a plain `work` tab saved on t4. Tabs
        // reorder work-first, main last.
        let stacked = |snap: &hc::Snapshot| {
            let mut app = App {
                selected: 2,
                focus_pane: FocusPane::Pane,
                ..Default::default()
            };
            let mut work = TabState::new("work");
            work.selected_address = Some("t4".into());
            app.tabs.push(work);
            app.reorder_tabs();
            app.active_tab = app
                .tabs
                .iter()
                .position(|t| t.name == "main")
                .unwrap();
            enter_space_stack(&mut app, snap, &alpha).unwrap();
            cycle_stack(&mut app, snap, true);
            assert_eq!(snap.terminals[app.selected].address, "t2");
            app
        };
        let addr = |app: &App| snap.terminals[app.selected].address.clone();

        // Tab press to another tab: exits, lands its
        // saved pane, main saved its return pane.
        let mut app = stacked(&snap);
        let work = app.tabs.iter().position(|t| t.name == "work").unwrap();
        assert!(app.switch_tab(work, &snap));
        assert!(app.space_stack.is_none());
        assert_eq!(addr(&app), "t4");
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert_eq!(
            app.tabs[main].selected_address.as_deref(),
            Some("t3"),
            "return tab saves return pane, not expanded t2"
        );
        // Active tab press exits restoring return pane.
        let mut app = stacked(&snap);
        assert!(app.switch_tab(app.active_tab, &snap));
        assert!(app.space_stack.is_none());
        assert_eq!(addr(&app), "t3");
        assert!(app.tab_switch_label().contains("stack off"));
        // Out-of-range press fails and keeps the stack.
        let mut app = stacked(&snap);
        assert!(!app.switch_tab(9, &snap));
        assert!(app.space_stack.is_some());
        assert_eq!(addr(&app), "t2");
        // Alt+1 / prefix+1 composition (tab_index_for_
        // number + switch_tab, both call sites) and
        // PinTab chrome (switch_tab on the pin index).
        let mut app = stacked(&snap);
        let idx = tab_index_for_number(&app, 0).unwrap();
        assert_eq!(app.tabs[idx].name, "work", "Alt+1 = work");
        assert!(app.switch_tab(idx, &snap));
        assert!(app.space_stack.is_none());
        assert_eq!(addr(&app), "t4");
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.toggle_pin(&snap); // pin t3, lands pin tab
        assert!(app.switch_tab(app.tabs.len() - 1, &snap), "to main");
        app.selected = 2;
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        let pin = app.tabs.iter().position(|t| t.pin.is_some()).unwrap();
        assert!(app.switch_tab(pin, &snap), "PinTab chrome press");
        assert!(app.space_stack.is_none());
        assert_eq!(addr(&app), "t3", "pin tab lands its pane");
        // Alt+arrows tab cycle exits; failed cycle
        // (1 tab) keeps the stack and the expanded pane.
        for action in [config::Action::TabNext, config::Action::TabPrev] {
            let mut app = stacked(&snap);
            let msg = apply_direction_action(&action, &mut app, &snap)
                .expect("tab cycle lands");
            assert!(app.space_stack.is_none(), "{msg}");
            assert_eq!(app.tabs[app.active_tab].name, "work");
            assert_eq!(addr(&app), "t4");
        }
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        assert!(
            apply_direction_action(&config::Action::TabNext, &mut app, &snap)
                .is_none(),
            "1 tab: nothing to cycle"
        );
        assert!(app.space_stack.is_some(), "failed cycle keeps stack");
        // Space cycle lands + leaves; 1-space machine
        // cycle fails and keeps it. Machine cycle with
        // one machine likewise.
        let mut app = stacked(&snap);
        let msg = apply_direction_action(
            &config::Action::SpaceNext,
            &mut app,
            &snap,
        )
        .expect("space cycle lands");
        assert!(app.space_stack.is_none(), "{msg}");
        assert_eq!(addr(&app), "t3", "beta first pane");
        let mut app = stacked(&snap);
        assert!(
            apply_direction_action(
                &config::Action::MachineNext,
                &mut app,
                &snap,
            )
            .is_none(),
            "1 machine: nothing to cycle"
        );
        assert!(app.space_stack.is_some(), "failed machine cycle keeps");
        let alpha_only = hc::Snapshot {
            terminals: snap.terminals[..2].to_vec(),
            ..snap.clone()
        };
        let mut app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        enter_space_stack(&mut app, &alpha_only, &alpha).unwrap();
        assert!(
            apply_direction_action(
                &config::Action::SpaceNext,
                &mut app,
                &alpha_only,
            )
            .is_none(),
            "1 space: nothing to cycle"
        );
        assert!(app.space_stack.is_some(), "failed space cycle keeps");
        // Menu/mod new tab (new_tab) exits restoring
        // the return tab first, so main saves t3.
        let mut app = stacked(&snap);
        app.new_tab("shell", &snap);
        assert!(app.space_stack.is_none());
        assert_eq!(app.tabs[app.active_tab].name, "shell");
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert_eq!(app.tabs[main].selected_address.as_deref(), Some("t3"));
        // Menu close (close_tab) leaves with the tab;
        // refused close on main keeps the stack.
        let mut app = stacked(&snap);
        assert!(!app.close_tab(&snap), "main anchor stays");
        assert!(app.space_stack.is_some(), "refused close keeps stack");
        let work = app.tabs.iter().position(|t| t.name == "work").unwrap();
        app.active_tab = work;
        app.load_tab(&snap);
        // Return tab is still main; closing work lands
        // the neighbour with the stack off.
        assert!(app.close_tab(&snap));
        assert!(app.space_stack.is_none());
        assert_eq!(app.tabs[app.active_tab].name, "main");
        // Persist while stacked: save/layout keep the
        // return pane, never the expanded member.
        let mut app = stacked(&snap);
        app.save_tab(&snap);
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert_eq!(app.tabs[main].selected_address.as_deref(), Some("t3"));
        let layouts = app.layout_tabs(&snap);
        assert_eq!(layouts.len(), 1, "work only, main exempt");
        assert_eq!(layouts[0].selected.as_deref(), Some("t4"));
        assert!(app.space_stack.is_some(), "saving does not exit");
    }

    #[test]
    fn space_stack_exit_pin_flag_and_pin_tab_click_644() {
        // refs #644: toggle pin/flag exit consistently
        // (no view-only refusal), and a sidebar space
        // click on a pin tab restores the return tab.
        let mk = |addr: &str, dir: &str| {
            let mut e = entry(&format!("{addr} shell"), addr);
            e.cwd = Some(dir.into());
            e.root_cwd = Some(dir.into());
            e
        };
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![
                mk("t1", "/tmp/alpha"),
                mk("t2", "/tmp/alpha"),
                mk("t3", "/tmp/beta"),
                mk("t4", "/tmp/beta"),
            ],
            machines: Vec::new(),
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let alpha = terminal_space_id(&snap, &snap.terminals[0]);
        let addr = |app: &App| snap.terminals[app.selected].address.clone();
        // Pin the expanded pane: stack off, pin tab
        // active, source tab saved its return pane.
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        cycle_stack(&mut app, &snap, true); // expanded t2
        let msg = app.toggle_flag(&snap); // single pane = pin
        assert!(msg.contains("pinned"), "{msg}");
        assert!(app.space_stack.is_none());
        assert_eq!(addr(&app), "t2", "pin acts on the expanded pane");
        assert!(app.tabs[app.active_tab].pin.is_some());
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert_eq!(app.tabs[main].selected_address.as_deref(), Some("t3"));
        // Already pinned: switch there, stack off.
        let mut app = App {
            selected: 1,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.toggle_pin(&snap); // pin t2
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert!(app.switch_tab(main, &snap));
        app.selected = 2;
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        cycle_stack(&mut app, &snap, true); // expanded t2
        let msg = app.toggle_pin(&snap);
        assert!(msg.contains("already pinned"), "{msg}");
        assert!(app.space_stack.is_none());
        assert!(app.tabs[app.active_tab].pin.is_some());
        // Unpin from the pin tab while stacked: tab
        // closes, stack off, main lands.
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        assert!(app.space_stack.is_some());
        let msg = app.toggle_pin(&snap);
        assert!(msg.contains("unpinned"), "{msg}");
        assert!(app.space_stack.is_none());
        assert_eq!(app.tabs[app.active_tab].name, "main");
        // Sidebar space click on a pin tab: enter
        // stacks alpha, force-leave lands main, `~`
        // exit restores the pin tab + its pane.
        let cfg = config::Config::default();
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            ..Default::default()
        };
        app.toggle_pin(&snap); // pin t3, active pin tab
        assert!(app.tabs[app.active_tab].pin.is_some());
        let (msg, _) =
            sidebar_click(&mut app, &snap, &cfg, SidebarHit::Space(0));
        assert!(msg.unwrap().contains("stack (2 terminals)"));
        assert!(app.space_stack.is_some());
        assert!(app.force_leave_pin_tab(&snap), "picked pane leaves pin");
        assert_eq!(app.tabs[app.active_tab].name, "main");
        assert_eq!(addr(&app), "t1", "expanded alpha pane on main");
        let msg = toggle_space_stack(&mut app, &snap);
        assert!(msg.contains("stack off"), "{msg}");
        assert!(app.space_stack.is_none());
        assert!(
            app.tabs[app.active_tab].pin.is_some(),
            "exit restores the return pin tab"
        );
        assert_eq!(addr(&app), "t3", "exit restores the return pane");
        // Flag a multi-pane layout while stacked: the
        // prompt keeps the stack (Esc cancels back),
        // commit lands flagged with the stack off and
        // the source tab saved on its return pane.
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t3", SplitDir::Vertical, "t4")),
            ..Default::default()
        };
        app.tabs[0].selected_address = Some("t3".into());
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("Enter flags"), "{msg}");
        assert!(app.space_rename.is_some());
        assert!(app.space_stack.is_some(), "prompt keeps stack");
        app.space_rename = None; // Esc cancel
        assert!(app.space_stack.is_some(), "cancel keeps stack");
        app.toggle_flag(&snap); // prompt again
        let msg = app.commit_flag_layout(&snap, "bronco");
        assert!(msg.contains("flagged bronco"), "{msg}");
        assert!(app.space_stack.is_none());
        assert!(app.tabs[app.active_tab].flagged);
        assert_eq!(addr(&app), "t3", "flagged tab in-tree selection");
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert_eq!(app.tabs[main].selected_address.as_deref(), Some("t3"));
        // Unflag while stacked: main lands, stack off.
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("unflagged bronco"), "{msg}");
        assert!(app.space_stack.is_none());
        assert_eq!(app.tabs[app.active_tab].name, "main");
        assert_eq!(addr(&app), "t3");
        // Already-flagged same layout while stacked:
        // switch there, stack off, no duplicate.
        let mut app = App {
            selected: 2,
            focus_pane: FocusPane::Pane,
            split: Some(PaneTree::pair("t3", SplitDir::Vertical, "t4")),
            ..Default::default()
        };
        app.commit_flag_layout(&snap, "bronco");
        let main = app.tabs.iter().position(|t| t.name == "main").unwrap();
        assert!(app.switch_tab(main, &snap));
        app.selected = 2;
        enter_space_stack(&mut app, &snap, &alpha).unwrap();
        let msg = app.toggle_flag(&snap);
        assert!(msg.contains("already flagged"), "{msg}");
        assert!(app.space_stack.is_none());
        assert!(app.tabs[app.active_tab].flagged);
        assert_eq!(
            app.tabs.iter().filter(|t| t.flagged).count(),
            1,
            "no duplicate flagged tab"
        );
    }

    #[test]
    fn spaces_cache_invalidates_566() {
        // Cached spaces() (refs #566) must never serve
        // stale rows: status, cwd and bookmark changes
        // are fingerprint inputs.
        let mut snap = hc::demo_snapshot("demo");
        let mut app = App::default();
        let before = app.spaces(&snap);
        assert_eq!(app.spaces(&snap), before, "cache hit same");
        for t in &mut snap.terminals {
            t.status = Some("blocked".into());
        }
        let blocked = app.spaces(&snap);
        assert_ne!(blocked, before, "status change invalidates");
        assert!(blocked.iter().all(|sp| sp.status.as_deref() == Some("blocked")));
        snap.terminals[0].root_cwd = Some("/tmp/elsewhere-566".into());
        snap.terminals[0].cwd = Some("/tmp/elsewhere-566".into());
        let moved = app.spaces(&snap);
        assert_ne!(moved, blocked, "cwd change invalidates");
        app.bookmarks
            .insert(("local".into(), "/tmp/bookmark-566".into()));
        let marked = app.spaces(&snap);
        assert!(
            marked.iter().any(|sp| sp.bookmark),
            "bookmark change invalidates: {marked:?}"
        );
    }

    #[test]
    fn strip_rows_len_cache_invalidates_566() {
        let mut snap = hc::demo_snapshot("demo");
        let app = App::default();
        let cfg = config::Config::default();
        let before = strip_rows_len(&snap, &app, &cfg);
        assert_eq!(strip_rows_len(&snap, &app, &cfg), before);
        snap.terminals[0].status = Some("blocked".into());
        let blocked = strip_rows_len(&snap, &app, &cfg);
        assert_eq!(
            blocked,
            strip_lines(&snap, &app, &cfg).len() as u16,
            "status change invalidates strip cache"
        );
    }

    #[test]
    fn sidebar_space_fold_accordion_311() {
        // refs #311 C: accordion keeps only the active
        // space expanded on switch, cycle, and j/k cross.
        let snap = hc::demo_snapshot("demo");
        let mut cfg = config::Config::default();
        cfg.space_fold = config::SpaceFold::Accordion;
        let mut app = App::default();
        app.apply_space_fold_cfg(&cfg, &snap);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(
            app.is_folded(&SpaceId::new("local", "scratch")),
            "accordion at startup"
        );
        // j/k crosses into the folded space and flips folds.
        app.selected = 1;
        app.select_visible(&snap, true);
        assert_eq!(app.selected, 2);
        assert!(!app.is_folded(&SpaceId::new("local", "scratch")));
        assert!(app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        app.select_visible(&snap, false);
        assert_eq!(app.selected, 1);
        assert!(!app.is_folded(&SpaceId::new("local", "herdr-rtui")));
        assert!(app.is_folded(&SpaceId::new("local", "scratch")));
        // s cycle + select_space fold the others too.
        assert_eq!(
            app.cycle_space(&snap, true).map(|id| id.name).as_deref(),
            Some("scratch")
        );
        assert!(
            app.is_folded(&SpaceId::new("local", "herdr-rtui"))
                && !app.is_folded(&SpaceId::new("local", "scratch"))
        );
        assert_eq!(
            app.select_space(&snap, &SpaceId::new("local", "herdr-rtui"))
                .map(|id| id.name)
                .as_deref(),
            Some("herdr-rtui")
        );
        assert!(
            !app.is_folded(&SpaceId::new("local", "herdr-rtui"))
                && app.is_folded(&SpaceId::new("local", "scratch"))
        );
        // Manual mode: switching folds nothing.
        let mut app = App::default();
        app.toggle_space_fold(&snap, &SpaceId::new("local", "scratch"));
        app.select_space(&snap, &SpaceId::new("local", "herdr-rtui"));
        assert!(
            app.is_folded(&SpaceId::new("local", "scratch")),
            "manual keeps other folds"
        );
    }

    #[test]
    fn hierarchy_same_space_two_machines_349() {
        // refs #349: same space name on two machines is
        // two spaces — fold/active/accordion keys are
        // machine+space qualified; machine fold hides its
        // spaces/panes; empty listed machine shows (0).
        let mut local_api = entry("t1 claude", "t1");
        local_api.space = Some("api".into());
        let mut remote_api = entry("box/t2 codex", "box/t2");
        remote_api.space = Some("api".into());
        remote_api.status = Some("blocked".into());
        let mut boxm = entry("box", "box");
        boxm.detail = "connected".into();
        let mut empty = entry("spare", "spare");
        empty.detail = "connected".into();
        let snap = hc::Snapshot {
            source: "hc connected (test)".into(),
            live: true,
            terminals: vec![local_api, remote_api],
            machines: vec![boxm, empty],
            socket: None,
            diagnostic: Vec::new(),
            hc_missing: false,
            stale: false,
        };
        let local_id = SpaceId::new("local", "api");
        let box_id = SpaceId::new("box", "api");
        let spaces = spaces_of(&snap);
        assert_eq!(
            spaces.iter().map(|sp| sp.id.clone()).collect::<Vec<_>>(),
            vec![local_id.clone(), box_id.clone()],
            "hierarchy order: local spaces before box spaces"
        );
        assert_eq!(box_id.label(), "box\u{00b7}api");
        assert_eq!(local_id.label(), "api");
        let mut app = App::default();
        // Folding box/api leaves local/api expanded.
        assert_eq!(app.toggle_space_fold(&snap, &box_id), Some((1, true)));
        assert!(app.is_folded(&box_id));
        assert!(!app.is_folded(&local_id));
        assert_eq!(app.visible_terminals(&snap), vec![0]);
        // Switching to box/api unfolds it + its machine,
        // selects its pane, active key is qualified.
        app.folded_machines.insert("box".into());
        assert_eq!(app.select_space(&snap, &box_id), Some(box_id.clone()));
        assert!(!app.is_folded(&box_id));
        assert!(!app.is_machine_folded("box"));
        assert_eq!(app.selected, 1);
        assert_eq!(
            app.active_space.as_ref().map(|id| id.key()).as_deref(),
            Some("box/api")
        );
        // Machine fold hides spaces/panes, row + count stay;
        // empty spare machine row + (no terminals) present.
        let cfg = config::Config::default();
        let (msg, _) = sidebar_click(&mut app, &snap, &cfg, SidebarHit::MachineMarker(1));
        assert!(app.is_machine_folded("box"));
        assert!(msg
            .unwrap()
            .contains("machine box folded (1 terminal hidden"));
        let rows = sidebar_rows(&snap, &app);
        assert!(rows.contains(&SidebarRow::Machine(1)));
        assert!(!rows.contains(&SidebarRow::Terminal(1)), "{rows:?}");
        assert!(rows.contains(&SidebarRow::Machine(2)), "empty spare shown");
        assert!(
            rows.contains(&SidebarRow::Empty(2)),
            "empty machine labelled"
        );
        assert_eq!(app.visible_terminals(&snap), vec![0]);
        // Name click on folded machine selects + unfolds;
        // name click again folds it (parallel to spaces).
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Machine(1));
        assert_eq!(app.selected_machine, Some(1));
        assert!(!app.is_machine_folded("box"));
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Machine(1));
        assert!(app.is_machine_folded("box"));
        // Pane click returns j/k to terminal selection.
        sidebar_click(&mut app, &snap, &cfg, SidebarHit::Terminal(0));
        assert_eq!(app.selected_machine, None);
        // Accordion across machines folds the other api.
        let mut cfg_acc = config::Config::default();
        cfg_acc.space_fold = config::SpaceFold::Accordion;
        let mut app = App::default();
        app.selected = 1;
        app.apply_space_fold_cfg(&cfg_acc, &snap);
        assert!(app.is_folded(&local_id));
        assert!(!app.is_folded(&box_id));
    }

    #[test]
    fn sidebar_wheel_scroll_window_and_clamp_311() {
        // refs #311/#104: wheel scrolls sidebar rows 3 per
        // notch, clamped, selection/focus untouched; the
        // manual offset overrides auto-window until a
        // selection change clears it.
        let mut snap = hc::demo_snapshot("demo");
        snap.terminals = (0..20)
            .map(|i| {
                let mut t = entry(&format!("t{i} shell"), &format!("t{i}"));
                t.space = Some(format!("sp{i}"));
                t
            })
            .collect();
        snap.machines.clear();
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 14);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let height = sidebar_inner_height(&geo, &App::default());
        // Scroll mechanics, not collapse: show every row.
        let mut app = App::default();
        app.sidebar_idle_panes = config::SidebarIdlePanes::Show;
        let rows = sidebar_rows(&snap, &app);
        assert_eq!(rows.len(), 41, "local machine + 20 spaces + 20 terminals");
        app.selected = 0;
        // Wheel over sidebar: +3 rows, selection kept.
        assert!(sidebar_wheel(&mut app, &snap, &geo, &cfg,
                              geo.sidebar.x + 3, geo.sidebar.y + 2, 3));
        assert_eq!(app.sidebar_scroll, Some(3));
        assert_eq!(app.selected, 0);
        assert_eq!(windowed_sidebar_rows(&snap, &app, height)[0], rows[3]);
        // Clamp at the bottom, then back to the top.
        assert!(sidebar_scroll_by(&mut app, &snap, height, 300));
        assert_eq!(app.sidebar_scroll, Some(rows.len() - height));
        assert!(!sidebar_scroll_by(&mut app, &snap, height, 3), "already at bottom");
        assert!(sidebar_scroll_by(&mut app, &snap, height, -300));
        assert_eq!(app.sidebar_scroll, Some(0));
        // Wheel outside the sidebar (pane) does not scroll it.
        app.sidebar_scroll = Some(6);
        assert!(!sidebar_wheel(&mut app, &snap, &geo, &cfg, 60, 5, 3));
        assert_eq!(app.sidebar_scroll, Some(6));
        // Manual offset wins over auto-window; j clears it.
        assert_eq!(sidebar_window_start(&rows, &app, height), 6);
        app.select_visible(&snap, true);
        assert_eq!(app.sidebar_scroll, None);
        assert_eq!(app.selected, 1);
        // No overflow: wheel is a no-op.
        let small = hc::demo_snapshot("demo");
        let mut app = App::default();
        assert!(!sidebar_scroll_by(&mut app, &small, 30, 3));
        assert_eq!(app.sidebar_scroll, None);
    }

    #[test]
    fn selection_and_focus_transitions() {
        let mut app = App::default();
        assert_eq!(app.selected, 0);
        app.select_next(3);
        app.select_next(3);
        app.select_next(3); // clamps at the end
        assert_eq!(app.selected, 2);
        app.select_prev();
        assert_eq!(app.selected, 1);
        assert!(app.focus(3));
        assert!(app.focused());
        assert!(!app.focus(3), "already focused");
        assert!(app.unfocus());
        assert!(!app.unfocus());
        // Tab cycles sidebar -> mod -> pane -> sidebar, and back.
        let mut app = App::default();
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus(true, 3);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        app.cycle_focus(false, 3);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus(false, 3);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        // No terminals: pane is skipped, cannot focus it.
        let mut app = App::default();
        app.cycle_focus(true, 0);
        app.cycle_focus(true, 0);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        assert!(!app.focus(0));
        // Hidden sidebar (Ctrl+B b): Tab skips it, Esc lands
        // on the mod pane, never on the invisible sidebar.
        let mut app = App::default();
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Mod);
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus_sidebar(true, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Mod, "cycle wraps Mod<->Pane");
        app.cycle_focus_sidebar(false, 3, false, true);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(app.unfocus_to(false, true));
        assert_eq!(app.focus_pane, FocusPane::Mod);
        assert!(!app.unfocus_to(false, true));
        // No mod dock (#195): Tab skips Mod entirely.
        let mut app = App::default();
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        app.cycle_focus_sidebar(true, 3, true, false);
        assert_eq!(app.focus_pane, FocusPane::Sidebar);
        // Selection clamps, pane focus drops with no terminals.
        let mut app = App { selected: 5, focus_pane: FocusPane::Pane, ..App::default() };
        app.clamp(0);
        assert_eq!(app.selected, 0);
        assert!(!app.focused());
    }

    #[test]
    fn focused_typing_and_demo_echo() {
        let mut snap = hc::demo_snapshot("test");
        let mut app = App::default();
        // Unfocused typing is ignored (q/r/j/k stay commands).
        app.type_char('q');
        assert!(app.input.is_empty());
        assert!(app.submit().is_none());

        assert!(app.focus(snap.terminals.len()));
        for c in "echo hi".chars() {
            app.type_char(c);
        }
        app.type_char('x');
        app.backspace();
        assert_eq!(app.input, "echo hi");
        let line = app.submit().unwrap();
        assert_eq!(line, "echo hi");
        assert!(app.input.is_empty());
        demo_echo(&mut snap, app.selected, &line);
        let output = &snap.terminals[0].output;
        assert!(output.iter().any(|l| l.ends_with("$ echo hi") || l.ends_with("# echo hi")), "{output:?}");
        assert!(output.iter().any(|l| l.contains("demo")), "{output:?}");
        // Other terminals untouched.
        assert!(!snap.terminals[1].output.iter().any(|l| l.contains("echo hi")));
    }

    #[test]
    fn input_editing_cursor_keys() {
        // #58: insert/delete at cursor, home/end, ctrl kills.
        let mut app = App::default();
        assert!(app.focus(3));
        for c in "echo hi".chars() { app.type_char(c); }
        assert_eq!(app.input_cursor, 7);
        app.move_cursor(-2);
        app.type_char('X');
        assert_eq!(app.input, "echo Xhi");
        app.backspace();
        assert_eq!(app.input, "echo hi");
        app.delete();
        assert_eq!(app.input, "echo i");
        app.cursor_home();
        app.delete_word_before(); // nothing before cursor
        assert_eq!(app.input, "echo i");
        app.cursor_end();
        app.delete_word_before();
        assert_eq!(app.input, "echo ");
        app.kill_to_end();
        app.type_char('x');
        app.cursor_home();
        app.kill_to_end();
        assert!(app.input.is_empty());
        for c in "ls -la".chars() { app.type_char(c); }
        app.kill_line();
        assert!(app.input.is_empty() && app.input_cursor == 0);
        // Unicode cursor moves by char, not byte.
        for c in "aé中".chars() { app.type_char(c); }
        app.move_cursor(-1);
        app.backspace();
        assert_eq!(app.input, "a中");
        assert_eq!(app.submit().unwrap(), "a中");
        assert_eq!(app.input_cursor, 0);
        // #108: CJK = 2 cells, combining = 0, in ellipsize and
        // the prompt/cursor math (cursor must not land in a glyph).
        assert_eq!(char_width('中'), 2);
        assert_eq!(char_width('a'), 1);
        let combining = char::from_u32(0x301).unwrap();
        assert_eq!(char_width(combining), 0);
        assert_eq!(display_width(&format!("e{combining}中")), 3);
        assert_eq!(ellipsize("你好世界", 5), "你好…");
        assert_eq!(ellipsize("你好世界", 4), "你…");
        assert_eq!(ellipsize("hello", 5), "hello");
        assert_eq!(truncate_left("你好世界> ", 5), "…界> ");
        let cfg = config::Config::default();
        let cursor_at = |app: &App, prompt: &str| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(20, 1)).unwrap();
            let mut cur = None;
            term.draw(|f| {
                cur = draw_input_row(
                    f,
                    ratatui::layout::Rect::new(0, 0, 20, 1),
                    app,
                    &cfg,
                    prompt,
                    true,
                );
            })
            .unwrap();
            cur
        };
        app.input = "你好".into();
        app.input_cursor = 2;
        assert_eq!(cursor_at(&app, "> "), Some((6, 0)), "prompt 2 + two wide glyphs");
        app.input = format!("e{combining}");
        app.input_cursor = 2;
        assert_eq!(cursor_at(&app, "> "), Some((3, 0)), "combining adds no cell");
        app.input = "a".into();
        app.input_cursor = 1;
        assert_eq!(cursor_at(&app, "你好> "), Some((7, 0)), "wide prompt");
    }

    #[test]
    fn input_row_no_whole_line_highlight_287() {
        // #287 shell-like row: focused or not, live prompt or
        // demo fallback, no cell of the input row carries the
        // selection background — prompt + text + cursor only,
        // like a plain shell. Wide row (242) is the field case.
        let cfg = config::Config::default();
        let selection_bg = color(&cfg.palette.selection);
        let plain_bg = color(&cfg.palette.background);
        assert_ne!(selection_bg, plain_bg, "test needs distinct palette colors");
        for focused in [true, false] {
            for prompt in ["user@host:~/work$ ", "demo$ "] {
                let mut app = App::default();
                app.focus_pane = if focused {
                    FocusPane::Pane
                } else {
                    FocusPane::Sidebar
                };
                app.input = "echo hi".into();
                app.input_cursor = app.input.chars().count();
                let mut term =
                    Terminal::new(ratatui::backend::TestBackend::new(242, 1)).unwrap();
                term.draw(|f| {
                    draw_input_row(
                        f,
                        ratatui::layout::Rect::new(0, 0, 242, 1),
                        &app,
                        &cfg,
                        prompt,
                        focused,
                    );
                })
                .unwrap();
                let buf = term.backend().buffer();
                for x in 0..242 {
                    assert_ne!(
                        buf[(x, 0)].bg, selection_bg,
                        "selection bg at x={x} focused={focused} prompt={prompt:?}"
                    );
                    assert_eq!(buf[(x, 0)].bg, plain_bg, "plain bg at x={x}");
                }
            }
        }
    }

    #[test]
    fn selection_clamped_to_starting_pane() {
        // #60: drag from sidebar across the border into the
        // mod pane: highlight/copy stay in sidebar interior.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Bottom, mod_size: 14, mod_name: Some("example-monitor".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let app = App::default();
        let snap = hc::demo_snapshot("test");
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, 5, 5, false);
        // Flush left edge is borderless (#314/#351):
        // sidebar interior starts at column 0.
        assert_eq!(bounds.x, 0);
        assert_eq!(bounds.x + bounds.width - 1, 26, "sidebar interior right edge");
        let sel = Selection { anchor: (5, 5), head: (90, 25), bounds: Some(bounds), terminal: false, cross_pane: false };
        let ((sx, sy), (ex, ey)) = sel.ordered();
        assert_eq!((sx, sy), (5, 5));
        assert!(ex <= 26 && ey < geo.pane_area.y + geo.pane_area.height, "clamped: {ex},{ey}");
        assert_eq!(sel.row_range(10, 100), Some((0, 26)), "middle rows = pane interior");
        let buffer = ratatui::buffer::Buffer::with_lines(
            (0..30).map(|_| "x".repeat(100)).collect::<Vec<_>>(),
        );
        let text = selection_text(&buffer, &sel, None, None);
        assert!(text.lines().all(|l| l.chars().count() <= 27), "{text}");
        // Drag starting in output pane clamps to its interior.
        let out = geo.output.unwrap();
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, 60, out.y + 2, false);
        assert_eq!(bounds.x, geo.main.x + 1);
        // Merged header (refs #487): output top row is
        // interior, so selection bounds start there.
        assert_eq!(bounds.y, out.y);
        let sel = Selection { anchor: (60, out.y + 2), head: (0, 0), bounds: Some(bounds), terminal: false, cross_pane: false };
        let ((sx, sy), _) = sel.ordered();
        assert_eq!((sx, sy), (bounds.x, bounds.y), "clamped up-left to interior");
    }

    #[test]
    fn selection_clamped_to_starting_split_pane() {
        // #304: with a split tree, drag from one sub-pane
        // across the shared border must not highlight or
        // copy the neighboring pane. Nested tree: t1 beside
        // (t2 above t3).
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::None, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        let snap = hc::demo_snapshot("test");
        let mut tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        assert!(tree.split("t2", SplitDir::Horizontal, "t3"));
        let app = App {
            selected: 0,
            focus_pane: FocusPane::Pane,
            split: Some(tree),
            ..Default::default()
        };
        let panes = visible_panes(&app, &snap, output, true).unwrap();
        assert_eq!(panes.len(), 3);
        let buffer = ratatui::buffer::Buffer::with_lines(
            (0..30).map(|_| "x".repeat(100)).collect::<Vec<_>>(),
        );
        for (_, rect) in &panes {
            // Press inside this sub-pane, drag to both far
            // corners: selection stays in its interior.
            let (px, py) = (rect.x + 2, rect.y + 2);
            let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, px, py, false);
            assert_eq!(
                bounds,
                ratatui::layout::Rect {
                    x: rect.x + 1,
                    y: rect.y + 1,
                    width: rect.width
                        - 1
                        - u16::from(
                            rect.x + rect.width
                                < geo.pane_area.x + geo.pane_area.width
                        ),
                    height: rect.height
                        - 1
                        - u16::from(
                            rect.y + rect.height
                                < geo.pane_area.y + geo.pane_area.height
                        ),
                },
                "bounds = starting sub-pane interior"
            );
            for head in [(0, 0), (99, 29)] {
                let sel = Selection { anchor: (px, py), head, bounds: Some(bounds), terminal: false, cross_pane: false };
                let ((sx, sy), (ex, ey)) = sel.ordered();
                assert!(sx >= bounds.x && ex < bounds.x + bounds.width, "x clamped {sx}..{ex}");
                assert!(sy >= bounds.y && ey < bounds.y + bounds.height, "y clamped {sy}..{ey}");
                let text = selection_text(&buffer, &sel, None, None);
                assert!(
                    text.lines().all(|l| l.chars().count() <= bounds.width as usize),
                    "copied text stays in pane: {text}"
                );
            }
        }
        // Shared border press: later pane wins, matching the
        // pane a click there focuses.
        let right = panes[1].1;
        let (bx, by) = (right.x, right.y + 2);
        assert_eq!(split_click_index(&geo, &cfg, &app, &snap, bx, by), Some(panes[1].0));
        let (bounds, _) = selection_bounds(&geo, &cfg, &app, &snap, bx, by, false);
        assert_eq!(bounds.x, right.x + 1, "border press selects the click pane");
        assert_eq!(bounds.y, right.y + 1);
    }

    #[test]
    fn check_fails_on_config_errors() {
        // #36: --check exits nonzero when config has errors.
        let mut cfg = config::Config::default();
        cfg.report.errors.push("theme \"nope\" not found".into());
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-json/mod.js")),
            pinned_cli: Vec::new(),
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
            headless_socket: None,
            desktop: crate::desktop::DesktopMode::Auto,
            tab_share_daemon: false,
            tab_share_listen: None,
            join_tab: None,
            join_tab_watch: false,
            report_issue: false,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
            overrides: config::Overrides::default(),
            cfg,
        };
        let err = check(&args).unwrap_err();
        assert!(err.contains("config error"), "{err}");
    }

    #[test]
    fn check_fails_on_explicit_missing_hc_socket() {
        // Verify-real: naming a socket means "that real core";
        // if it does not answer, --check must fail, not pass
        // on labelled demo data. --demo stays an explicit,
        // honest choice and still passes.
        let mut cfg = config::Config::default();
        cfg.socket = Some(PathBuf::from(
            "/tmp/herdr-rtui-verify-real-missing.sock",
        ));
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-json/mod.js")),
            pinned_cli: Vec::new(),
            demo: false,
            check: true,
            debug: false,
            snapshot: false,
            headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
            headless_socket: None,
            desktop: crate::desktop::DesktopMode::Auto,
            tab_share_daemon: false,
            tab_share_listen: None,
            join_tab: None,
            join_tab_watch: false,
            report_issue: false,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: cfg.clone(),
        };
        let err = check(&args).unwrap_err();
        assert!(err.contains("explicit hc socket"), "{err}");
        assert!(err.contains("not answering"), "{err}");
        let demo_args = Args { demo: true, cfg, ..args };
        check(&demo_args).unwrap();
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn check_and_snapshot_async_mod_terminate() {
        // Render-function mod with a 1s interval: --check and
        // --snapshot evaluate once, never wait for timers.
        let args = Args {
            mod_path: Some(PathBuf::from("../../mods/example-async/mod.js")),
            pinned_cli: Vec::new(),
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
            headless_socket: None,
            desktop: crate::desktop::DesktopMode::Auto,
            tab_share_daemon: false,
            tab_share_listen: None,
            join_tab: None,
            join_tab_watch: false,
            report_issue: false,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: config::Config::default(),
        };
        check(&args).unwrap();
        snapshot(&args).unwrap();
    }

    #[test]
    fn embedded_example_mod_fallback_loads() {
        // #62: no mods/ anywhere -> embedded source, no error,
        // and set_data (static re-evaluate) keeps working.
        let mut w = ModWatcher::new_embedded(
            PathBuf::from("mods/herdr/mod.js (embedded)"),
            EMBEDDED_EXAMPLE_MOD,
            HerdrData::default(),
        )
        .unwrap();
        assert!(w.node.count() > 1, "{}", w.node.kind);
        assert!(w.watched_files().is_empty());
        assert!(w.set_data(HerdrData::default()));
        assert!(w.last_error.is_none(), "{:?}", w.last_error);
    }

    #[cfg(not(feature = "quickjs"))]
    #[test]
    fn no_quickjs_default_import_mod_falls_back_embedded() {
        // CI smoke regression: --check --demo from a checkout
        // finds mods/example/mod.js (import syntax) on disk;
        // the no-QuickJS build must fall back to the embedded
        // JSON-tree example, not exit 1. Explicit --mod errors.
        let example = PathBuf::from("../../mods/example/mod.js");
        assert!(example.exists(), "{example:?}");
        let mut cfg = config::Config::default();
        cfg.default_mod = Some(example.clone());
        let args = Args {
            mod_path: None,
            pinned_cli: Vec::new(),
            demo: true,
            check: true,
            debug: false,
            snapshot: false,
            headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
            headless_socket: None,
            desktop: crate::desktop::DesktopMode::Auto,
            tab_share_daemon: false,
            tab_share_listen: None,
            join_tab: None,
            join_tab_watch: false,
            report_issue: false,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg,
        };
        let w = args.watcher(HerdrData::default(), false).unwrap();
        assert!(w.node.count() > 1, "{}", w.node.kind);
        assert!(w.watched_files().is_empty(), "embedded fallback");
        check(&args).unwrap();

        let explicit = Args {
            mod_path: Some(example),
            ..Args {
                mod_path: None,
                pinned_cli: Vec::new(),
                demo: true,
                check: true,
                debug: false,
                snapshot: false,
                headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
                headless_socket: None,
                desktop: crate::desktop::DesktopMode::Auto,
                tab_share_daemon: false,
                tab_share_listen: None,
                join_tab: None,
                join_tab_watch: false,
                report_issue: false,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
                overrides: config::Overrides {
                    no_config: true,
                    ..Default::default()
                },
                cfg: config::Config::default(),
            }
        };
        let err = explicit.watcher(HerdrData::default(), false).err().unwrap();
        assert!(err.contains("import syntax needs the quickjs"), "{err}");
    }

    #[test]
    fn help_has_grouped_sections_and_examples() {
        let help = usage();
        for needle in [
            "USAGE:",
            "RUN:",
            "MODS:",
            "--install-mod",
            "--list-mods",
            "--force",
            "--dry-run",
            "CONFIG:",
            "DIAGNOSTICS:",
            "KEYS:",
            "EXAMPLES:",
            "--check",
            "--snapshot",
            "--changelog",
            "mods/changelog/mod.js",
            "--skill",
            "--mod",
            "--config",
            "--no-config",
            "--demo",
            "docs/user-guide.md",
            "convert-mod",
        ] {
            assert!(help.contains(needle), "help missing {needle}:\n{help}");
        }
    }

    #[test]
    fn mod_title_is_short_name_not_full_path() {
        // #75: pane title was the full installed path.
        assert_eq!(
            mod_short_name(&PathBuf::from("/home/x/.config/herdr-rtui/mods/hello/mod.js")),
            "hello"
        );
        assert_eq!(
            mod_short_name(&PathBuf::from("mods/legacy/main.js")),
            "legacy"
        );
        assert_eq!(mod_short_name(&PathBuf::from("solo.js")), "solo");
        assert_eq!(
            mod_short_name(&PathBuf::from("mods/herdr/mod.js (embedded)")),
            "herdr (embedded)"
        );
    }

    #[test]
    fn changelog_flag_text_is_embedded_changelog() {
        // --changelog prints exactly this (via print_text, so
        // broken-pipe safe like --help/--skill).
        let md = ratatui_shell::changelog::CHANGELOG_MD;
        assert!(md.starts_with("# Changelog"));
        // Changelog tracks the base release, not a dev stamp
        // (VERSION may be 0.2.10-pr111-12122229 in dev builds).
        // Released base has its section; a version switched
        // ahead of release (0.3.0 dev) has Unreleased instead.
        assert!(
            md.contains(&format!("## {BASE_VERSION}"))
                || md.contains("## Unreleased"),
            "changelog has current or Unreleased section"
        );
        let entries = ratatui_shell::changelog::entries();
        // Unreleased, or the next patch's release-prep section
        // (version lines sync only after it ships), may precede
        // the current release entry.
        let next_patch = {
            let mut parts = BASE_VERSION.split('.');
            let (major, minor, patch) = (
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0"),
                parts.next().unwrap_or("0").parse::<u64>().unwrap_or(0),
            );
            format!("{major}.{minor}.{}", patch + 1)
        };
        assert!(
            entries[0].version == BASE_VERSION
                || entries[0].version == "Unreleased"
                || entries[0].version == next_patch,
            "{entries:?}"
        );
        assert!(entries.iter().any(|e| {
            e.current && (e.version == BASE_VERSION || e.version == "Unreleased")
        }));
    }

    #[test]
    fn report_issue_markdown_and_url() {
        // Demo snapshot with a home path in diagnostics: report
        // carries version/platform/hc reason/counts, redacts
        // home, and never includes terminal output.
        let args = Args {
            mod_path: Some(PathBuf::from("mods/report-issue/mod.js")),
            pinned_cli: Vec::new(),
            demo: false,
            check: false,
            debug: false,
            snapshot: false,
            headless: false,
            codemode_proof: false,
            durable_proof: None, durable_ask: None, setup_pi: None,
            brain_package: None,
            headless_socket: None,
            desktop: crate::desktop::DesktopMode::Auto,
            tab_share_daemon: false,
            tab_share_listen: None,
            join_tab: None,
            join_tab_watch: false,
            report_issue: true,
            join_invite: None,
            install_mod: None,
            list_mods: false,
            run_mod: None,
            run_args: Vec::new(),
            x_window: None,
            force: false,
            dry_run: false,
            overrides: config::Overrides { no_config: true, ..Default::default() },
            cfg: config::Config::default(),
        };
        let snap = hc::Snapshot {
            source: "demo (hc not found — start hc or set HC_SOCKET)".into(),
            live: false,
            terminals: vec![hc::Entry {
                label: "t1".into(),
                detail: "shell".into(),
                address: "t1".into(),
                output: vec!["SECRET-TERMINAL-OUTPUT".into()],
                cwd: None,
                root_cwd: None,
                name_override: None,
                status: None,
                machine: None,
                space: None,
        space_id: None,
        read_error: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
            }],
            machines: vec![],
            socket: None,
            diagnostic: vec!["/home/someone/.local/state/herdr-core/default/default.sock — not found".into()],
            hc_missing: true, stale: false,
        };
        let md = report_markdown(&args, &snap, Some("/home/someone"));
        assert!(md.contains(&format!("herdr-rtui: {VERSION}")), "{md}");
        assert!(md.contains("hc: demo —"), "{md}");
        assert!(md.contains("~/.local/state/herdr-core"), "{md}");
        assert!(!md.contains("/home/someone"), "{md}");
        assert!(!md.contains("SECRET-TERMINAL-OUTPUT"), "{md}");
        assert!(md.contains("terminals: 1"), "{md}");
        assert!(md.contains("mod: mods/report-issue/mod.js"), "{md}");

        let url = report_issue_url(&md);
        assert!(url.starts_with("https://github.com/jshawnwang/herdr-rtui/issues/new?title="), "{url}");
        assert!(url.contains("&body="), "{url}");
        assert!(!url.contains(' '), "URL must be encoded: {url}");
        assert!(url.contains("%23%23%20Diagnostics"), "{url}");

        // Long bodies truncate with a paste-full-output note.
        let long = "x".repeat(10_000);
        let url = report_issue_url(&long);
        assert!(url.len() < 6_000, "{}", url.len());
        assert!(url.contains("truncated"), "{url}");

        assert_eq!(url_encode("a b/c?d=e&f"), "a%20b%2Fc%3Fd%3De%26f");
        assert!(usage().contains("--report-issue"));
    }

    #[test]
    fn skill_text_covers_key_commands() {
        for needle in [
            "name: herdr-rtui",
            "--check",
            "--snapshot",
            "--demo",
            "--mod",
            "--config",
            "--skill",
            "--changelog",
            "changelog()",
            "convert-mod",
            "settings.json",
            "keys.json",
            "hc connected",
            "demo data",
            "Not supported",
            "docs/user-guide.md",
        ] {
            assert!(SKILL.contains(needle), "skill missing {needle}");
        }
    }

    #[test]
    fn mouse_selection_extracts_text() {
        let buffer = ratatui::buffer::Buffer::with_lines([
            "hello world   ",
            "second line   ",
            "third         ",
        ]);
        // Single row, partial.
        let sel = Selection { anchor: (6, 0), head: (10, 0), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(selection_text(&buffer, &sel, None, None), "world");
        // Multi-row: partial first/last, full middle, trailing
        // spaces trimmed per line.
        let sel = Selection { anchor: (6, 0), head: (4, 2), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "world\nsecond line\nthird"
        );
        // Dragging up/left selects the same text.
        let sel = Selection { anchor: (4, 2), head: (6, 0), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "world\nsecond line\nthird"
        );
        // Head past the frame edge clamps instead of panicking.
        let sel = Selection { anchor: (0, 2), head: (99, 99), bounds: None, terminal: false, cross_pane: false };
        assert_eq!(selection_text(&buffer, &sel, None, None), "third");
    }

    #[test]
    fn mouse_selection_wrapped_rows_copy_original_line() {
        // One logical line soft-wrapped over rows 0-1, then a
        // hard break, then a short line. Copy must reproduce
        // the original: no newline at the wrap seam, exactly
        // one at the hard break.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "WRAPSTART-AAAA",
            "AAAA-WRAPEND  ",
            "HARDONE       ",
            "HARDTWO       ",
        ]);
        let wrap = SelectionWrap {
            area: ratatui::layout::Rect::new(0, 0, 14, 4),
            wrapped: vec![true, false, false, false],
        };
        let sel = Selection {
            anchor: (0, 0),
            head: (13, 3),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-AAAAAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Without wrap metadata (attach repaint / split
        // reflow lost the flags) the full-width-row heuristic
        // still joins in a terminal pane.
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "WRAPSTART-AAAAAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Non-terminal surfaces keep one newline per visual
        // row: a full sidebar/mod row is a label, not a wrap.
        let sel_chrome = Selection { terminal: false, ..sel };
        assert_eq!(
            selection_text(&buffer, &sel_chrome, None, None),
            "WRAPSTART-AAAA\nAAAA-WRAPEND\nHARDONE\nHARDTWO"
        );
        // Partial first/last rows across the seam still join:
        // the selected span is one contiguous original span.
        let sel = Selection {
            anchor: (10, 0),
            head: (3, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(selection_text(&buffer, &sel, Some(&wrap), None), "AAAAAAAA");
        // Borderless screen edge: bounds inset one column
        // more than the grid area still joins (no grid cell
        // unselected at the seam).
        let sel = Selection {
            anchor: (0, 0),
            head: (12, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 13, 4)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-AAAAAAA-WRAPEND"
        );
        // Seam not covered (selection bounds narrower than the
        // wrapped pane, no heuristic): no invented contiguity,
        // newline stays.
        let sel = Selection {
            anchor: (0, 0),
            head: (9, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 10, 4)),
            terminal: false,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, Some(&wrap), None),
            "WRAPSTART-\nAAAA-WRAPE"
        );
        // Heuristic needs a filled edge: a row ending in
        // space (hard break or space at the seam) keeps its
        // newline without wrap flags.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "short line    ",
            "next line     ",
        ]);
        let sel = Selection {
            anchor: (0, 0),
            head: (13, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 14, 2)),
            terminal: true,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "short line\nnext line"
        );
    }

    #[test]
    fn mouse_selection_wide_char_no_invented_space() {
        // Wide glyph + skip continuation cell (as the VT grid
        // paints it): copy is the glyphs only, no space after
        // each wide char.
        let mut buffer = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 6, 1));
        buffer.set_stringn(
            0,
            0,
            "\u{4e2d}\u{6587}ab",
            6,
            ratatui::style::Style::default(),
        );
        // Grid render marks continuations skip with a space
        // symbol left behind; extraction must ignore them.
        buffer[(1, 0)].set_symbol(" ");
        buffer[(1, 0)].set_skip(true);
        buffer[(3, 0)].set_symbol(" ");
        buffer[(3, 0)].set_skip(true);
        let sel = Selection {
            anchor: (0, 0),
            head: (5, 0),
            bounds: None,
            terminal: false,
            cross_pane: false,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, None),
            "\u{4e2d}\u{6587}ab"
        );
    }

    #[test]
    fn shift_drag_cross_pane_selection() {
        // #350: Shift at press in the output area spans all
        // split panes; plain press and Shift in the sidebar
        // do not.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 22, mod_dock: ModDock::None, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        let app = App::default();
        let snap = hc::demo_snapshot("test");
        let (bounds, cross) =
            selection_bounds(&geo, &cfg, &app, &snap, 60, output.y + 2, true);
        assert!(cross, "shift in output = cross-pane");
        assert_eq!(bounds.x, output.x + 1);
        assert_eq!(bounds.x + bounds.width, output.x + output.width);
        let (_, cross) =
            selection_bounds(&geo, &cfg, &app, &snap, 60, output.y + 2, false);
        assert!(!cross, "plain press stays in starting pane");
        let (_, cross) = selection_bounds(&geo, &cfg, &app, &snap, 5, 5, true);
        assert!(!cross, "shift in sidebar is not cross-pane");

        // Beside split: border column dropped, segments join
        // with one space, trailing padding trimmed.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "LLLL\u{2502}RRRR",
            "LL  \u{2502}RR  ",
        ]);
        let interiors = [
            ratatui::layout::Rect::new(0, 0, 4, 2),
            ratatui::layout::Rect::new(5, 0, 4, 2),
        ];
        let sel = Selection {
            anchor: (0, 0),
            head: (8, 1),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 9, 2)),
            terminal: true,
            cross_pane: true,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, Some(&interiors)),
            "LLLL RRRR\nLL RR"
        );
        // Below split: pane title/border row adds no line.
        let buffer = ratatui::buffer::Buffer::with_lines([
            "AAAA",
            "\u{2500}t2\u{2500}",
            "BBBB",
        ]);
        let interiors = [
            ratatui::layout::Rect::new(0, 0, 4, 1),
            ratatui::layout::Rect::new(0, 2, 4, 1),
        ];
        let sel = Selection {
            anchor: (0, 0),
            head: (3, 2),
            bounds: Some(ratatui::layout::Rect::new(0, 0, 4, 3)),
            terminal: true,
            cross_pane: true,
        };
        assert_eq!(
            selection_text(&buffer, &sel, None, Some(&interiors)),
            "AAAA\nBBBB"
        );
    }

    #[test]
    fn mouse_drag_vs_click_threshold() {
        // Same cell down/up is a click (button dispatch).
        let click = Selection { anchor: (5, 5), head: (5, 5), bounds: None, terminal: false, cross_pane: false };
        assert!(!click.is_drag());
        // One-cell drift is still a click (#59: real mice
        // move between press and release; that must focus).
        assert!(!Selection { anchor: (5, 5), head: (6, 5), bounds: None, terminal: false, cross_pane: false }.is_drag());
        assert!(!Selection { anchor: (5, 5), head: (5, 6), bounds: None, terminal: false, cross_pane: false }.is_drag());
        // Beyond one cell is a drag-select.
        assert!(Selection { anchor: (5, 5), head: (7, 5), bounds: None, terminal: false, cross_pane: false }.is_drag());
        assert!(Selection { anchor: (5, 5), head: (5, 7), bounds: None, terminal: false, cross_pane: false }.is_drag());
    }

    #[test]
    fn open_url_validation() {
        assert!(open_url("http://example.com/").is_err());
        assert!(open_url("https://exa mple.com/").is_err());
        // #87: shell-injection shapes never reach the opener.
        assert!(open_url("https://example.com/&calc.exe").is_err());
        assert!(open_url("https://example.com/?x=1^&calc.exe").is_err());
    }

    #[test]
    fn osc52_and_base64_encoding() {
        // RFC 4648 test vectors, incl. padding.
        assert_eq!(graphics::base64_encode(b""), "");
        assert_eq!(graphics::base64_encode(b"f"), "Zg==");
        assert_eq!(graphics::base64_encode(b"fo"), "Zm8=");
        assert_eq!(graphics::base64_encode(b"foo"), "Zm9v");
        assert_eq!(graphics::base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(osc52_copy("foo"), "\x1b]52;c;Zm9v\x07");
        // Non-ASCII copies as UTF-8 bytes.
        assert_eq!(osc52_copy("é"), "\x1b]52;c;w6k=\x07");
    }

    #[test]
    fn help_overlay_lines_and_draw_152() {
        // #152: Ctrl+B ? (configurable legacy prefix, default
        // ctrl+b) shows grouped shortcuts; the configured
        // prefix and the user's own bindings are named.
        let prefix = config::parse_chord("ctrl+b").unwrap();
        assert_eq!(prefix_label(&prefix), "Ctrl+B");
        let alt = config::parse_chord("ctrl+a").unwrap();
        assert_eq!(prefix_label(&alt), "Ctrl+A");
        // #398 status short form: ^B? not Ctrl+B ?; other
        // chords keep the full honest label.
        assert_eq!(prefix_short_label(&prefix), "^B");
        assert_eq!(prefix_short_label(&alt), "^A");
        let shift = config::parse_chord("ctrl+shift+b").unwrap();
        assert_eq!(prefix_short_label(&shift), prefix_label(&shift));
        let mut cfg = config::Config::default();
        cfg.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Global,
            chord: config::parse_chord("alt-j").unwrap(),
            action: config::Action::SelectNext,
            raw: "agent.next".into(),
        });
        let lines = help_lines(&cfg, &std::collections::BTreeMap::new());
        let text = lines.join("\n");
        assert!(text.contains("Prefix: Ctrl+B COMMAND, then"), "{text}");
        assert!(text.contains("this help (toggle)"), "{text}");
        assert!(text.contains("alt-j"), "{text}");
        assert!(text.contains("select_next"), "{text}");
        // Dynamic table: user config changes the rows, not
        // just the last section. Binding override, remap, and
        // disable each replace the default claim.
        let mut cfg = config::Config::default();
        for spec in ["prefix+c", "r"] {
            cfg.key_bindings.push(config::KeyBinding {
                scope: config::KeyScope::Global,
                chord: config::parse_chord(spec).unwrap(),
                action: config::Action::Quit,
                raw: "quit".into(),
            });
        }
        cfg.hotkey_remap.insert("prefix+n".into(), "refresh".into());
        cfg.hotkey_remap.insert("prefix+,".into(), String::new());
        let dyn_text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(dyn_text.contains("quit (your global binding)"), "{dyn_text}");
        assert!(!dyn_text.contains("new tab / close"), "{dyn_text}");
        assert!(
            dyn_text.contains("refresh (remapped in settings)"),
            "{dyn_text}"
        );
        assert!(dyn_text.contains("disabled in settings"), "{dyn_text}");
        assert!(!dyn_text.contains("new space at pane path"), "{dyn_text}");
        assert!(!dyn_text.contains("rename space"), "{dyn_text}");
        // Hotkeys off + remapped prefix: prefix rows say so.
        let mut cfg = config::Config::default();
        cfg.prefix = alt.clone();
        cfg.hotkeys_enabled = false;
        let off = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(off.contains("Prefix: Ctrl+A COMMAND, then (optional keys off"), "{off}");
        assert!(off.contains("disabled (hotkeys: false; essential keys still work)"), "{off}");
        // Essential rows never claim disabled (#163 PR2).
        assert!(off.contains("quit"), "{off}");
        assert!(off.contains("(none)"), "{off}");
        // Drawn overlay covers the frame centre with its title.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-help-overlay-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"header"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let app = App { help: Some(lines), ..App::default() };
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        let cfg = config::Config::default();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let frame = (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(frame.contains("keyboard shortcuts"), "{frame}");
        assert!(frame.contains("Esc/q close"), "{frame}");
        assert!(frame.contains("Mode / move (COMMAND)"), "{frame}");
        // Status hint names the configured prefix too.
        assert!(frame.contains("^B? help") || frame.contains("keyboard"), "{frame}");
    }

    #[test]
    fn selection_highlight_reverses_cells_only() {
        let mut buffer = ratatui::buffer::Buffer::with_lines(["abc", "def"]);
        let sel = Selection { anchor: (1, 0), head: (1, 1), bounds: None, terminal: false, cross_pane: false };
        highlight_selection(&mut buffer, &sel);
        assert!(!buffer[(0, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(1, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(2, 0)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(0, 1)].modifier.contains(Modifier::REVERSED));
        assert!(buffer[(1, 1)].modifier.contains(Modifier::REVERSED));
        assert!(!buffer[(2, 1)].modifier.contains(Modifier::REVERSED));
        // Symbols untouched: extraction still plain text.
        assert_eq!(selection_text(&buffer, &sel, None, None), "bc\nde");
    }

    #[test]
    fn zellij_chrome_tab_status_and_connected_frame() {
        // Issue #21: tab bar on top, Focus status/help bar at
        // the bottom, sidebar+mod+inner panes one connected
        // frame with tee junctions and no double borders.
        let snap = hc::demo_snapshot("demo data (--demo)");
        // JSON-tree mod so this also runs in no-QuickJS builds:
        // header text, then two bordered panes stacked gap-0.
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-zellij-chrome-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"v_flex","children":[
              {"type":"text","text":"header"},
              {"type":"div","title":" inner ","children":[{"type":"text","text":"body"}]},
              {"type":"list","title":" next ","items":["test"]}
            ]};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let draw_text_layout = |cfg: &config::Config, app: &App, layout: &LayoutState| -> String {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, app, "events: demo", cfg, None, layout, &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| {
                    (0..buf.area.width)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let draw_text = |cfg: &config::Config, app: &App| -> String {
            draw_text_layout(cfg, app, &LayoutState::from_cfg(cfg))
        };
        let cfg = config::Config::default();
        let text = draw_text(&cfg, &App::default());
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].contains("+") && lines[0].contains("t1\u{b7}local\u{b7}claude"), "main identity full left of fixed icons (#627): {}", lines[0]);
        assert!(!lines[0].contains(" lc "), "no folded ls/lc main: {}", lines[0]);
        // Report issue tab button removed (#398): marker
        // alone at the right; report lives in the menu/CLI.
        assert!(!lines[0].contains("Report issue"), "tab bar: {}", lines[0]);
        assert!(lines[0].trim_end().ends_with("○ demo"), "marker right: {}", lines[0]);
        // Needs-you strip (#398): demo codex blocked, so one
        // reserved row above the status bar; pane shrinks.
        assert!(lines[28].contains("! 1 needs you: codex"), "strip: {}", lines[28]);
        assert!(lines[28].contains("Ctrl+j next"), "strip hint: {}", lines[28]);
        assert!(!lines[0].contains("terminals"), "no label tabs: {}", lines[0]);
        // Merged top row (refs #487): no pane header, no
        // machines title — sidebar tree and pane content
        // both start on row 1, divider between them.
        assert!(!text.contains("machines"), "no machines header:\n{text}");
        assert!(lines[1].contains("\u{25be} local"), "tree at top: {}", lines[1]);
        assert!(lines[1].contains("(demo output"), "content at top: {}", lines[1]);
        // Borderless bottom edge (#351): no ┴ junction
        // row; the sidebar divider continues into the
        // reclaimed interior row above the status bar.
        assert!(!lines[27].contains('┴'), "no bottom junction: {}", lines[27]);
        assert!(lines[27].contains('┃'), "glow divider continues (#398): {}", lines[27]);
        // Docked mod: inner bordered panes share tee junctions.
        let docked = draw_text_layout(
            &cfg,
            &App::default(),
            &LayoutState { sidebar_width: 22, mod_dock: ModDock::Right, mod_size: 40, mod_name: Some("test".into()) },
        );
        assert!(docked.contains("mod:"), "docked mod title:\n{docked}");
        // #314: inner pane flush to the far-right edge omits
        // that side (no ┤ tee there); its title line runs
        // flush to the edge instead.
        assert!(!docked.contains('┤'), "no outer tee:\n{docked}");
        assert!(docked.contains(" inner "), "inner pane title:\n{docked}");
        assert!(docked.lines().nth(1).unwrap().contains("mod:"), "dock header row 1:\n{docked}");
        assert!(!text.contains("││"), "no double verticals:\n{text}");
        assert!(lines[29].starts_with("COMMAND \u{b7} sidebar"), "status bar: {}", lines[29]);
        assert!(lines[29].contains("j/k"), "{}", lines[29]); // short hints at 100 with chrome icons (#301)
        assert!(lines[29].contains("│3 terms"), "{}", lines[29]);
        // Pane COMMAND: pill names mode + pane;
        // the input line itself is the last row inside the
        // output pane (#58), not in the status bar.
        let app = App { selected: 0, focus_pane: FocusPane::Pane, input: "ls".into(), input_cursor: 2, split: None, ..Default::default() };
        let text = draw_text(&cfg, &app);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[29].starts_with("COMMAND \u{b7} "), "{text}");
        assert!(lines[29].contains("i or click pane to type"), "{}", lines[29]);
        assert!(!lines[29].contains("$ ls"), "input not in status bar: {}", lines[29]);
        // #195 default: no mod strip/pane; the terminal pane
        // starts at the top border row and takes the full
        // main height. Input directly under the demo output
        // lines, no blank gap (#58).
        assert!(!text.contains("mod:"), "no mod pane by default:\n{text}");
        // Merged (refs #487): icons in the tab row, pane
        // content from row 1; demo still labelled in the
        // tab-row marker + prompt (#90).
        assert!(lines[0].contains("\u{2691}") && lines[0].contains("\u{25a1}"), "merged icons: {}", lines[0]);
        assert!(lines[1].contains("(demo output"), "content row 1: {}", lines[1]);
        assert!(lines[18].contains("not sent anywhere"), "last output: {}", lines[18]);
        assert!(lines[19].contains("demo$ ls"), "labelled demo prompt under output: {}", lines[19]);
        assert!(!lines[27].contains("$ ls"), "not at pane bottom: {}", lines[27]);
        assert!(!lines[27].contains('┴'), "borderless bottom (#351): {}", lines[27]);
        // Empty input: normal shell PS1 + cursor, no
        // placeholder text (#96).
        let app = App { selected: 0, focus_pane: FocusPane::Pane, input: String::new(), input_cursor: 0, split: None, ..Default::default() };
        let text = draw_text(&cfg, &app);
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[19].contains("$ ") || lines[19].contains("# "),
            "PS1 under output: {}", lines[19]
        );
        assert!(!text.contains("type command"), "no placeholder:\n{text}");
        // Bars off: frame fills the height, no chrome rows.
        let cfg = config::Config {
            show_tab_bar: false,
            show_status_bar: false,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(!text.contains("╭ main ╮") && !text.contains("COMMAND \u{b7} sidebar"), "{text}");
        // #314: no outer corner at the far-left edge.
        // No tab bar: pane header stays, sidebar tree
        // still starts at the top (refs #487).
        assert!(text.lines().next().unwrap().contains("\u{25be} local"), "{text}");
        assert!(text.lines().next().unwrap().contains("t1 claude"), "{text}");
        // Borderless still draws chrome + titles, no pane glyphs.
        let cfg = config::Config {
            border_style: ratatui_shell::BorderStyle::None,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(
            text.contains("COMMAND \u{b7} sidebar") && !text.contains("machines"),
            "{text}"
        );
        assert!(!text.contains('┬') && !text.contains('├'), "{text}");
        // Sidebar hidden (show_sidebar false / Ctrl+B b):
        // no spaces/machines column, main pane takes the
        // full width from column 0, status hints say how to
        // bring it back.
        let cfg = config::Config {
            sidebar_visible: false,
            ..config::Config::default()
        };
        let text = draw_text(&cfg, &App::default());
        assert!(!text.contains("machines"), "sidebar hidden:\n{text}");
        assert!(
            text.lines().nth(1).unwrap().starts_with("(demo output"),
            "main pane full width from row 1, merged header (#487): {}",
            text.lines().nth(1).unwrap()
        );
        // No sidebar and no pane header: main identity
        // left of the fixed icons + demo content still
        // identify the frame (refs #627).
        assert!(text.lines().next().unwrap().contains("t1\u{b7}local\u{b7}claude \u{25a1} | - \u{2197} \u{d7} \u{25cb} demo"), "{text}");
        assert!(text.contains("hello from t1"), "{text}");
    }

    #[test]
    fn report_issue_menu_and_effects() {
        // Tab button removed (#398); menu row + effects stay.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let app = App::default();
        let layout = LayoutState::from_cfg(&cfg);
        let items = menu_items(&cfg, &app, &snap, &layout);
        assert!(items.iter().any(|(label, _, k, e)| {
            label == "report issue" && *k == ChromeKind::ReportIssue && *e
        }), "menu report row");
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        assert!(!chrome_targets(frame, &cfg, &app, &snap, &layout)
            .iter().any(|t| t.kind == ChromeKind::ReportIssue),
            "no tab-bar report target");
        let args = Args { demo: true, ..Args::default() };
        let effects = report_issue_effects(&args, &snap);
        assert_eq!(effects.len(), 2);
        match &effects[1] {
            ratatui_shell::HostEffect::OpenUrl(url) => assert!(
                url.starts_with("https://github.com/jshawnwang/herdr-rtui/issues/new"),
                "{url}"
            ),
            other => panic!("expected OpenUrl, got {other:?}"),
        }
    }

    #[test]
    fn needs_you_strip_geometry_click_and_next_action() {
        // Demo: codex blocked -> strip; spaces non-empty,
        // live-ish demo -> no next-action line.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let strip = needs_you_strip(&snap, &cfg).expect("blocked strip");
        assert!(strip.starts_with("! 1 needs you: codex"), "{strip}");
        assert!(strip.contains("Ctrl+j next") && strip.contains("click"), "{strip}");
        // Geometry: strip reserves a row, pane shrinks,
        // calm reserves nothing.
        let layout = LayoutState::from_cfg(&cfg);
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let geo = pane_geometry_strips(frame, &cfg, &layout, 1);
        let calm_geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.strips.height, 1);
        assert_eq!(geo.strips.y, geo.status_bar.y - 1);
        assert_eq!(geo.pane_area.height, calm_geo.pane_area.height - 1);
        assert_eq!(calm_geo.strips.height, 0);
        // Click strip row jumps; other rows do not.
        assert!(needs_you_strip_at(&geo, &snap, 5, geo.strips.y));
        assert!(!needs_you_strip_at(&geo, &snap, 5, geo.strips.y - 1));
        assert!(!needs_you_strip_at(&calm_geo, &snap, 5, calm_geo.status_bar.y - 1));
        // Alt cycle wraps both ways.
        let blocked = blocked_indices(&snap);
        assert_eq!(blocked_jump(&snap, *blocked.last().unwrap(), 1), blocked.first().copied());
        assert_eq!(blocked_jump(&snap, blocked[0], -1), blocked.last().copied());
        assert_eq!(blocked_jump(&snap, 0, 1), blocked_indices(&snap).first().copied());
        assert!(next_action_line(&snap, &App::default(), &cfg).is_none());
        // No blocked -> no strip, no jump.
        let mut calm = snap.clone();
        for t in &mut calm.terminals { t.status = Some("idle".into()); }
        assert!(needs_you_strip(&calm, &cfg).is_none());
        assert_eq!(blocked_jump(&calm, 0, 1), None);
        // Empty live -> next action.
        let mut empty = snap.clone();
        empty.live = true; empty.hc_missing = false; empty.terminals.clear();
        let line = next_action_line(&empty, &App::default(), &cfg).unwrap();
        assert!(line.contains("no panes") && line.contains("Enter"), "{line}");
        // No hc -> next action with remedy.
        let mut missing = snap.clone();
        missing.hc_missing = true;
        assert!(next_action_line(&missing, &App::default(), &cfg)
            .unwrap().contains("hc_path"));
    }

    #[test]
    fn herdr_data_carries_selection_and_output() {
        let snap = hc::demo_snapshot("test");
        let mut app = App::default();
        app.select_next(snap.terminals.len());
        assert!(app.enter_type(&snap));
        let args = Args { demo: true, cfg: config::Config::default(), ..Args::default() };
        let data = herdr_data(&snap, &app, &args);
        assert!(data.report_url.starts_with("https://github.com/"), "{}", data.report_url);
        assert!(data.report_markdown.contains("Diagnostics"));
        assert_eq!(data.selected.as_deref(), Some("t2"));
        assert!(data.focused);
        assert_eq!(data.terminals[0].address, "t1");
        assert!(!data.terminals[0].output.is_empty());
        // #152: default prefix + host help sections for mods.
        assert_eq!(data.prefix, "ctrl+b");
        assert_eq!(data.prefix_label, "Ctrl+B");
        assert!(data
            .help_sections
            .iter()
            .any(|s| s.title == "Prefix: Ctrl+B COMMAND, then"));
    }

    #[test]
    fn herdr_data_help_follows_configured_prefix_152() {
        // Remapped prefix: mod-facing help names Ctrl+A and
        // never claims Ctrl+B (example-help hard-coded it).
        let snap = hc::demo_snapshot("test");
        let app = App::default();
        let mut cfg = config::Config::default();
        cfg.prefix = config::parse_chord("ctrl+a").unwrap();
        let args = Args { demo: true, cfg, ..Args::default() };
        let data = herdr_data(&snap, &app, &args);
        assert_eq!(data.prefix, "ctrl+a");
        assert_eq!(data.prefix_label, "Ctrl+A");
        let titles: Vec<&str> =
            data.help_sections.iter().map(|s| s.title.as_str()).collect();
        assert!(
titles.contains(&"Prefix: Ctrl+A COMMAND, then"),
            "{titles:?}"
        );
        assert!(!titles.iter().any(|t| t.contains("Ctrl+B")), "{titles:?}");
    }
    #[test]
    fn resize_hit_test_and_clamps() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        // Shared sidebar/terminal border is column 27; the
        // border + one outside cell grab it, the sidebar
        // interior (26) stays clickable content.
        for x in [27, 28] {
            assert_eq!(resize_hit(&geo, &cfg, x, 10), Some(ResizeKind::Sidebar), "x={x}");
        }
        assert_eq!(resize_hit(&geo, &cfg, 26, 10), None, "sidebar interior: click");
        assert_eq!(resize_hit(&geo, &cfg, 25, 10), None, "outside tolerance: select/click");
        // Docked mod: first inner column/row is content (a
        // Button label starts there), never a resize grab.
        for (dock, size) in [(ModDock::Right, 32), (ModDock::Bottom, 12), (ModDock::Left, 32), (ModDock::Top, 12)] {
            let layout = LayoutState { sidebar_width: 28, mod_dock: dock, mod_size: size, mod_name: Some("m".into()) };
            let geo = pane_geometry(frame, &cfg, &layout);
            let (ix, iy) = match dock {
                ModDock::Right => (geo.main.x + 1, geo.main.y + 5),
                ModDock::Left => (geo.main.x + geo.main.width - 2, geo.main.y + 5),
                ModDock::Bottom => (geo.main.x + 5, geo.main.y + 1),
                _ => (geo.main.x + 5, geo.main.y + geo.main.height - 2),
            };
            assert_eq!(resize_hit(&geo, &cfg, ix, iy), None, "{dock:?} interior click");
            let (bx, by) = match dock {
                ModDock::Right => (geo.main.x, geo.main.y + 5),
                ModDock::Left => (geo.main.x + geo.main.width - 1, geo.main.y + 5),
                ModDock::Bottom => (geo.main.x + 5, geo.main.y),
                _ => (geo.main.x + 5, geo.main.y + geo.main.height - 1),
            };
            assert_eq!(resize_hit(&geo, &cfg, bx, by), Some(ResizeKind::Split), "{dock:?} border grabs");
        }
        assert_eq!(resize_hit(&geo, &cfg, 60, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, 27, 0), None, "tab bar row is not a separator");
        assert_eq!(resize_hit(&geo, &cfg, 27, 29), None, "status bar row neither");
        // Hidden sidebar: no separator to grab, main is full width.
        let cfg = config::Config { sidebar_visible: false, ..config::Config::default() };
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.sidebar.width, 0);
        assert_eq!(geo.output.unwrap().x, 0);
        assert_eq!(geo.output.unwrap().width, 100, "terminal full width, no mod");
        assert_eq!(resize_hit(&geo, &cfg, 0, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, 27, 10), None);
        // Sidebar clamp: floor 16, cap 60% of frame.
        assert_eq!(clamp_sidebar_width(4, 100), 16);
        assert_eq!(clamp_sidebar_width(34, 100), 34);
        assert_eq!(clamp_sidebar_width(90, 100), 50);
        assert_eq!(clamp_sidebar_width(90, 40), 20);
        assert_eq!(clamp_sidebar_width(90, 20), 16, "tiny frame keeps floor");
        // Dragging the separator moves the width live, clamped.
        let mut layout = layout;
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 39, 10);
        assert_eq!(layout.sidebar_width, 40);
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 99, 10);
        assert_eq!(layout.sidebar_width, 50);
        apply_resize_drag(&mut layout, ResizeDrag{kind:ResizeKind::Sidebar,offset:0}, &geo, frame, 0, 10);
        assert_eq!(layout.sidebar_width, 16);
    }

    #[test]
    fn click_focuses_pane_and_selects_terminal() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        // Default (#195): sidebar rows select, main area is
        // the terminal (no mod pane to click).
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Hidden, mod_size: 0, mod_name: None };
        let geo = pane_geometry(frame, &cfg, &layout);
        // Terminal row click selects in Sidebar COMMAND
        // (refs #525; i/Enter/click pane enters TYPE).
        let rows = [
            SidebarRow::Terminal(0),
            SidebarRow::Terminal(1),
            SidebarRow::Terminal(2),
            SidebarRow::Machine(0),
            SidebarRow::Space(0),
        ];
        // Tree starts at the sidebar top (refs #487).
        assert_eq!(pane_at(&geo, &cfg, 5, geo.sidebar.y, &rows, 0),
                   Some((FocusPane::Sidebar, Some(SidebarHit::Terminal(0)))));
        assert_eq!(pane_at(&geo, &cfg, 5, geo.sidebar.y + 2, &rows, 0),
                   Some((FocusPane::Sidebar, Some(SidebarHit::Terminal(2)))));
        // #71: machine row click selects the machine, sidebar focus.
        assert_eq!(
            pane_at(&geo, &cfg, 5, geo.sidebar.y + 3, &rows, 0),
            Some((FocusPane::Sidebar, Some(SidebarHit::Machine(0))))
        );
        assert_eq!(
            pane_at(&geo, &cfg, 5, geo.sidebar.y + 9, &rows, 0),
            Some((FocusPane::Sidebar, None))
        );
        assert_eq!(
            pane_at(&geo, &cfg, 60, 10, &rows, 0),
            Some((FocusPane::Pane, None))
        );
        assert_eq!(pane_at(&geo, &cfg, 60, 0, &rows, 0), None, "tab bar");
        // Right dock: dock click focuses Mod, terminal click Pane.
        let layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Right, mod_size: 32, mod_name: Some("braille-clock".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let out = geo.output.unwrap();
        assert_eq!(pane_at(&geo, &cfg, out.x + 5, out.y + 2, &rows, 0),
                   Some((FocusPane::Pane, None)));
        assert_eq!(pane_at(&geo, &cfg, geo.main.x + 5, geo.main.y + 2, &rows, 0),
                   Some((FocusPane::Mod, None)));
        // #59: shared border column focuses the terminal side.
        assert_eq!(pane_at(&geo, &cfg, out.x, out.y + 2, &rows, 0),
                   Some((FocusPane::Pane, None)), "sidebar/terminal border -> pane");
        assert_eq!(pane_at(&geo, &cfg, geo.main.x, geo.main.y + 2, &rows, 0),
                   Some((FocusPane::Pane, None)), "dock border -> pane (output first)");
        assert_eq!(pane_at(&geo, &cfg, 5, out.y + 9, &rows, 0),
                   Some((FocusPane::Sidebar, None)), "sidebar body -> sidebar");
    }

    fn dock_layout(dock: ModDock, size: u16) -> LayoutState {
        LayoutState {
            sidebar_width: 22,
            mod_dock: dock,
            mod_size: size,
            mod_name: Some("test-mod".into()),
        }
    }

    #[test]
    fn default_no_mod_geometry_195() {
        // #195 acceptance 1: sidebar + terminal full main
        // height, no mod strip/pane, terminal largest.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let layout = LayoutState::from_cfg(&cfg);
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Hidden);
        assert_eq!(geo.main.width, 0, "no mod pane");
        let output = geo.output.expect("terminal pane");
        assert_eq!(output.height, geo.pane_area.height, "full main height");
        assert_eq!(output.y, geo.pane_area.y);
        assert!(output.width > geo.sidebar.width, "terminal largest");
        assert_eq!(resize_hit(&geo, &cfg, 60, 10), None, "no dock separator");
    }

    #[test]
    fn right_bottom_main_none_placement_195() {
        // #195 acceptance 2: manifest place decides geometry.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        // Right: new right split at size cols (clock 32).
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Right, 32));
        assert_eq!(geo.dock, ModDock::Right);
        assert_eq!(geo.main.width, 32);
        assert_eq!(geo.main.x + geo.main.width, 120, "flush right");
        assert_eq!(geo.main.height, geo.pane_area.height);
        let output = geo.output.unwrap();
        assert!(output.width >= MIN_TERMINAL_WIDTH, "terminal usable: {}", output.width);
        assert_eq!(output.x + output.width - 1, geo.main.x, "shared border col");
        // Bottom: bottom split at size rows (monitor 14).
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Bottom, 14));
        assert_eq!(geo.dock, ModDock::Bottom);
        assert_eq!(geo.main.height, 14);
        assert_eq!(geo.main.y + geo.main.height, geo.pane_area.y + geo.pane_area.height);
        let output = geo.output.unwrap();
        assert_eq!(output.y + output.height - 1, geo.main.y, "shared border row");
        assert!(output.height >= MIN_TERMINAL_HEIGHT);
        // Main: layout preset replaces the main area.
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::Main, 0));
        assert_eq!(geo.dock, ModDock::Main);
        assert!(geo.output.is_none(), "no separate terminal pane");
        assert_eq!(geo.main.height, geo.pane_area.height);
        // None: enabled, no pane, terminal full area.
        let geo = pane_geometry(frame, &cfg, &dock_layout(ModDock::None, 0));
        assert_eq!(geo.dock, ModDock::None);
        assert_eq!(geo.main.width, 0);
        assert_eq!(geo.output.unwrap().height, geo.pane_area.height);
        // Manifest mapping + size conversion (cells vs px).
        assert_eq!(ModDock::from_place(Some("right")), ModDock::Right);
        assert_eq!(ModDock::from_place(Some("bottom")), ModDock::Bottom);
        assert_eq!(ModDock::from_place(Some("main")), ModDock::Main);
        assert_eq!(ModDock::from_place(Some("none")), ModDock::None);
        assert_eq!(ModDock::from_place(None), ModDock::Right);
        assert_eq!(dock_size_cells(Some(32.0), ModDock::Right), 32);
        assert_eq!(dock_size_cells(Some(320.0), ModDock::Right), 32, "upstream px");
        assert_eq!(dock_size_cells(Some(14.0), ModDock::Bottom), 14);
        assert_eq!(dock_size_cells(None, ModDock::Right), 36);
    }

    #[test]
    fn toggle_off_restores_full_terminal_195() {
        // #195 acceptance 3: closing the mod (picker None /
        // re-select) restores the full-width terminal.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        let mut layout = dock_layout(ModDock::Right, 32);
        let docked = pane_geometry(frame, &cfg, &layout).output.unwrap();
        layout.close_mod();
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        assert!(layout.mod_name.is_none());
        let geo = pane_geometry(frame, &cfg, &layout);
        let output = geo.output.unwrap();
        assert_eq!(geo.main.width, 0);
        assert!(output.width > docked.width, "terminal regains dock width");
        assert_eq!(output.height, geo.pane_area.height);
    }

    #[test]
    fn narrow_fallback_bottom_split_195() {
        // #195 acceptance 5: sidebar 22 + clock 32 on an
        // 80-col frame would leave a 26-col terminal, under
        // the 40-col minimum, so the dock falls back to a
        // bottom split; widening restores the right split
        // with the saved size untouched.
        let cfg = config::Config::default();
        let layout = dock_layout(ModDock::Right, 32);
        let narrow = ratatui::layout::Rect::new(0, 0, 80, 30);
        let geo = pane_geometry(narrow, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Bottom, "fallback dock");
        assert_eq!(geo.main.height, NARROW_FALLBACK_HEIGHT);
        let output = geo.output.unwrap();
        assert!(output.width >= MIN_TERMINAL_WIDTH, "terminal width kept: {}", output.width);
        assert!(output.height >= MIN_TERMINAL_HEIGHT, "terminal height kept");
        assert_eq!(layout.mod_size, 32, "saved right size untouched");
        let wide = ratatui::layout::Rect::new(0, 0, 120, 30);
        let geo = pane_geometry(wide, &cfg, &layout);
        assert_eq!(geo.dock, ModDock::Right, "right split restored");
        assert_eq!(geo.main.width, 32);
    }

    #[test]
    fn dock_resize_hit_drag_and_step_195() {
        // #195 acceptance 4: separator hit, drag and {/}
        // stepping resize the dock in cells, clamped.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 120, 40);
        let mut layout = dock_layout(ModDock::Right, 32);
        let geo = pane_geometry(frame, &cfg, &layout);
        for x in [geo.main.x - 1, geo.main.x] {
            assert_eq!(resize_hit(&geo, &cfg, x, 10), Some(ResizeKind::Split), "x={x}");
        }
        // First inner column is mod content, not a grab.
        assert_eq!(resize_hit(&geo, &cfg, geo.main.x + 1, 10), None);
        assert_eq!(resize_hit(&geo, &cfg, geo.main.x + 5, 10), None);
        // Drag left grows the dock, right shrinks it.
        let drag = start_resize_drag(&geo, ResizeKind::Split, geo.main.x, 10);
        apply_resize_drag(&mut layout, drag, &geo, frame, geo.main.x - 8, 10);
        assert_eq!(layout.mod_size, 40);
        apply_resize_drag(&mut layout, drag, &geo, frame, geo.main.x + 8, 10);
        assert_eq!(layout.mod_size, 24);
        apply_resize_drag(&mut layout, drag, &geo, frame, 119, 10);
        assert_eq!(layout.mod_size, 16, "clamped floor");
        // Bottom dock drag + keyboard steps.
        let mut layout = dock_layout(ModDock::Bottom, 14);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(resize_hit(&geo, &cfg, 60, geo.main.y), Some(ResizeKind::Split));
        let drag = start_resize_drag(&geo, ResizeKind::Split, 60, geo.main.y);
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, geo.main.y - 4);
        assert_eq!(layout.mod_size, 18);
        assert_eq!(step_dock_size(32, true, ModDock::Right), 34);
        assert_eq!(step_dock_size(32, false, ModDock::Right), 30);
        assert_eq!(step_dock_size(80, true, ModDock::Right), 80);
        assert_eq!(step_dock_size(16, false, ModDock::Right), 16);
        assert_eq!(step_dock_size(14, true, ModDock::Bottom), 15);
        assert_eq!(step_dock_size(5, false, ModDock::Bottom), 5);
    }

    #[test]
    fn resize_drag_both_directions_no_jump() {
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        // Grab sidebar at tolerance edge x=28 (sep 27): no jump,
        // one cell left shrinks, back right grows again.
        let mut layout = LayoutState { sidebar_width: 28, mod_dock: ModDock::Bottom, mod_size: 14, mod_name: Some("example-monitor".into()) };
        let geo = pane_geometry(frame, &cfg, &layout);
        let drag = start_resize_drag(&geo, ResizeKind::Sidebar, 28, 10);
        apply_resize_drag(&mut layout, drag, &geo, frame, 28, 10);
        assert_eq!(layout.sidebar_width, 28, "grab must not jump");
        apply_resize_drag(&mut layout, drag, &geo, frame, 27, 10);
        assert_eq!(layout.sidebar_width, 27, "drag left shrinks");
        apply_resize_drag(&mut layout, drag, &geo, frame, 30, 10);
        assert_eq!(layout.sidebar_width, 30, "drag right grows");
        apply_resize_drag(&mut layout, drag, &geo, frame, 26, 10);
        assert_eq!(layout.sidebar_width, 26, "and back left");
        // Dock: grab one row below separator, move up/down.
        let geo = pane_geometry(frame, &cfg, &layout);
        let sep = geo.main.y;
        let drag = start_resize_drag(&geo, ResizeKind::Split, 60, sep + 1);
        let before = layout.mod_size;
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep + 1);
        assert_eq!(layout.mod_size, before, "dock grab must not jump");
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep - 2);
        assert!(layout.mod_size > before, "drag up grows bottom dock");
        apply_resize_drag(&mut layout, drag, &geo, frame, 60, sep + 4);
        assert!(layout.mod_size < before, "drag down shrinks bottom dock");
        // Stored width beyond this frame: keyboard both ways
        // move from the effective width immediately.
        assert_eq!(step_sidebar_width(60, -2, 60), 28);
        assert_eq!(step_sidebar_width(60, 2, 60), 30);
        assert_eq!(step_sidebar_width(16, 2, 100), 18);
        assert_eq!(step_sidebar_width(18, -2, 100), 16);
        let mut l = LayoutState { sidebar_width: 60, mod_dock: ModDock::Right, mod_size: 32, mod_name: None };
        l.normalize(60);
        assert_eq!(l.sidebar_width, 30);
    }

    #[test]
    fn shell_prompt_ps1_from_output() {
        // #96: normal PS1, extracted from the terminal's own
        // last prompt line; that line is not duplicated.
        assert_eq!(parse_shell_prompt("$").as_deref(), Some("$ "));
        assert_eq!(parse_shell_prompt("~ #").as_deref(), Some("~ # "));
        assert_eq!(
            parse_shell_prompt("user@host:~$").as_deref(),
            Some("user@host:~$ ")
        );
        assert_eq!(
            parse_shell_prompt("[root@host /work]#").as_deref(),
            Some("[root@host /work]# ")
        );
        assert_eq!(parse_shell_prompt("hello from t1"), None);
        assert_eq!(parse_shell_prompt("total 100$"), None);
        assert_eq!(parse_shell_prompt("$ echo hi"), None, "history, not current prompt");
        let out = vec!["echo REAL".into(), "REAL".into(), "~ # ".into(), "".into()];
        assert_eq!(shell_prompt(&out), ("~ # ".into(), 2));
        let (fallback, len) = shell_prompt(&["working".into()]);
        assert!(fallback == "$ " || fallback == "# ", "{fallback:?}");
        assert_eq!(len, 1);
    }

    #[test]
    fn long_shell_prompt_cursor_at_end() {
        // #284: an 84-char prompt (user@host + versioned dir)
        // was rejected by the old 80-char cap, so the prompt
        // stayed in output and the cursor sat on a synthetic
        // `$ ` row below it instead of at the prompt's end.
        let long = "jshawnwang@cloudshell:~/herdr-rtui-v0.2.10-pr283-12142339-x86_64-unknown-linux-musl$";
        assert_eq!(long.chars().count(), 84);
        assert_eq!(
            parse_shell_prompt(long).as_deref(),
            Some(format!("{long} ").as_str())
        );
        // Still longer prompts, up to the hc screen width.
        let longer = format!("user@host:~/{}$", "deep-dir/".repeat(16));
        assert!(longer.chars().count() > 140, "{}", longer.len());
        assert_eq!(
            parse_shell_prompt(&longer).as_deref(),
            Some(format!("{longer} ").as_str())
        );
        // Past the cap, and the false positives, stay rejected.
        let too_long = format!("user@host:~/{}$", "a".repeat(220));
        assert_eq!(parse_shell_prompt(&too_long), None);
        assert_eq!(parse_shell_prompt("the total price is 100$"), None, "sentence/price");
        assert_eq!(parse_shell_prompt("$ echo a very long history line here"), None);
        // The long prompt line becomes the input row: output
        // above it only, no duplicated prompt, no fallback.
        let out = vec!["echo hi".into(), "hi".into(), long.into()];
        assert_eq!(shell_prompt(&out), (format!("{long} "), 2));

        // Drawn row: full prompt + cursor at its end when it
        // fits with typing room (100 cols: 85 prompt + 15
        // typing; the old half-pane cap showed only 50).
        let cfg = config::Config::default();
        let row = |app: &App, width: u16, prompt: &str| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 1)).unwrap();
            let mut cur = None;
            term.draw(|f| {
                cur = draw_input_row(
                    f,
                    ratatui::layout::Rect::new(0, 0, width, 1),
                    app,
                    &cfg,
                    prompt,
                    true,
                );
            })
            .unwrap();
            let buf = term.backend().buffer().clone();
            let text: String = (0..width).map(|x| buf[(x, 0)].symbol()).collect();
            (cur, text)
        };
        let prompt = format!("{long} ");
        let mut app = App::default();
        assert!(app.focus(1));
        let (cur, text) = row(&app, 100, &prompt);
        assert_eq!(cur, Some((85, 0)), "cursor right after the full prompt");
        assert!(text.starts_with(&prompt), "{text:?}");
        // Typing lands after the prompt on the same row.
        for c in "echo hi".chars() {
            app.type_char(c);
        }
        let (cur, text) = row(&app, 100, &prompt);
        assert_eq!(cur, Some((92, 0)));
        assert!(text.starts_with(&format!("{prompt}echo hi")), "{text:?}");
        // Narrow pane: left-truncate, tail ($ + space) and
        // cursor visible, typing room kept.
        let (cur, text) = row(&app, 60, &prompt);
        assert_eq!(prompt_budget(60), 48);
        assert!(text.starts_with('…'), "{text:?}");
        assert!(text.contains("$ echo hi"), "{text:?}");
        assert_eq!(cur, Some((55, 0)), "48 prompt + 7 typed");
        // Long typing on a narrow pane scrolls, cursor stays
        // in the row instead of running off the edge.
        app.input = "echo hello world again".into();
        app.input_cursor = app.input.chars().count();
        let (cur, text) = row(&app, 60, &prompt);
        let (cx, _) = cur.expect("focused cursor");
        assert!(cx < 60, "cursor {cx} inside the 60-cell row");
        assert!(text.contains('$'), "{text:?}");
    }

    #[test]
    fn new_pane_demo_split_draw_and_click() {
        // #78: demo new pane is labelled, unique, split shows
        // both terminals with input in the selected (new) one.
        let mut snap = hc::demo_snapshot("test");
        let idx = demo_new_terminal(&mut snap);
        assert_eq!(snap.terminals.len(), 4);
        assert!(snap.terminals[idx].label.contains("(demo)"));
        assert!(snap.terminals[idx].detail.contains("new pane"));
        let idx2 = demo_new_terminal(&mut snap);
        assert_ne!(snap.terminals[idx].address, snap.terminals[idx2].address);

        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let geo = pane_geometry(ratatui::layout::Rect::new(0, 0, 100, 30), &cfg, &layout);
        let output = geo.output.unwrap();
        let pair = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        let rects = pair.rects(output, true);
        assert!(rects[0].1.width >= 10 && rects[1].1.width >= 10);
        assert!(rects[1].1.x > rects[0].1.x);
        let pair = PaneTree::pair("t1", SplitDir::Horizontal, "t2");
        let rects = pair.rects(output, true);
        assert!(rects[0].1.height >= 5 && rects[1].1.height >= 5);
        assert!(rects[1].1.y > rects[0].1.y);

        let mut app = App { selected: idx, focus_pane: FocusPane::Pane, ..App::default() };
        app.split = Some(PaneTree::pair(
            &snap.terminals[0].address.clone(),
            SplitDir::Vertical,
            &snap.terminals[idx].address.clone(),
        ));
        // Clicking the first sub-pane selects terminal 0.
        let first = app.split.as_ref().unwrap().rects(output, true)[0].1;
        assert_eq!(
            split_click_index(&geo, &cfg, &app, &snap, first.x + 2, first.y + 2),
            Some(0)
        );
        // Draw: both pane titles visible, PS1 input, no placeholder.
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-split-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| { let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app,
            "events: demo", &cfg, None, &layout,
            &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX); }).unwrap();
        let buf = term.backend().buffer();
        let text = (0..buf.area.height).map(|y| (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>().join("\n");
        assert!(text.contains("claude") && text.contains("t1"), "first pane:\n{text}");
        assert!(!text.contains("click to select"), "no hint phrases in titles:\n{text}");
        assert!(!text.contains("typing here"), "no hint phrases in titles:\n{text}");
        assert!(!text.contains("type command"), "no placeholder:\n{text}");
    }

    fn picker_entry(
        name: &str,
        source: config::ModSourceKind,
        main: Option<PathBuf>,
    ) -> config::ModInfo {
        config::ModInfo {
            name: name.into(),
            source,
            dir: PathBuf::from(format!("/mods/{name}")),
            main,
            ..Default::default()
        }
    }

    #[test]
    fn picker_filter_and_navigation_175() {
        // #175: grouped rows, current preselected, filter
        // narrows + resets selection, navigation clamps,
        // scroll window follows the selected row.
        use config::ModSourceKind::{Bundled, Installed};
        let entries = vec![
            picker_entry("braille-clock", Bundled, None),
            picker_entry("example-counter", Bundled, None),
            picker_entry("herdr", Bundled, None),
            picker_entry("my-mod", Installed, None),
        ];
        let mut picker = ModPicker::new(entries, "herdr", true);
        assert_eq!(picker.selected_entry().unwrap().name, "herdr");
        assert_eq!(
            picker.rows(),
            vec![
                PickerRow::NoneEntry,
                PickerRow::Header(Bundled),
                PickerRow::Entry(0),
                PickerRow::Entry(1),
                PickerRow::Entry(2),
                PickerRow::Header(Installed),
                PickerRow::Entry(3),
            ]
        );
        picker.move_sel(1);
        assert_eq!(picker.selected_entry().unwrap().name, "my-mod");
        picker.move_sel(5);
        assert_eq!(picker.selected_entry().unwrap().name, "my-mod", "clamps at end");
        // #195: moving to the top lands on None/close.
        picker.move_sel(-99);
        assert!(picker.selected_is_none());
        assert!(picker.selected_entry().is_none());
        picker.move_sel(1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        for c in "clock".chars() {
            picker.push_filter(c);
        }
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        picker.push_filter('z');
        assert_eq!(picker.rows(), vec![PickerRow::Empty]);
        assert!(picker.selected_entry().is_none());
        picker.pop_filter();
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        // #213: the pre-rename name still finds it.
        for _ in 0.."clock".len() {
            picker.pop_filter();
        }
        for c in "example-clock".chars() {
            picker.push_filter(c);
        }
        assert_eq!(picker.filtered().len(), 1);
        assert_eq!(picker.selected_entry().unwrap().name, "braille-clock");
        // Scroll: many entries, small window.
        let many: Vec<config::ModInfo> = (0..30)
            .map(|i| picker_entry(&format!("mod-{i:02}"), Bundled, None))
            .collect();
        let mut picker = ModPicker::new(many, "mod-00", true);
        picker.move_sel(29);
        picker.ensure_visible(10);
        assert!(picker.scroll > 0, "window followed selection");
        assert!(picker.scroll + 10 >= 32, "selected row visible: scroll {}", picker.scroll);
        picker.move_sel(-29);
        picker.ensure_visible(10);
        assert_eq!(picker.scroll, 0);
    }

    #[test]
    fn picker_rows_show_static_verdict_60_80_100_772() {
        // Refs #772: compact uni verdict on the row,
        // colour-coded, visible (not truncated) at
        // 60/80/100, discovery order unchanged.
        let root = std::env::temp_dir().join(format!(
            "herdr-rtui-picker-verdict-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let fixture = |name: &str, files: &[(&str, &str)]| {
            let dir = root.join("mods").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            for (file, text) in files {
                std::fs::write(dir.join(file), text).unwrap();
            }
            config::ModInfo {
                name: name.into(),
                source: config::ModSourceKind::Bundled,
                dir: dir.clone(),
                main: Some(dir.join("mod.js")),
                ..Default::default()
            }
        };
        let entries = vec![
            fixture(
                "decl-mod",
                &[("mod.js", "export default text(\"hi\");")],
            ),
            fixture(
                "rtui-only-mod",
                &[(
                    "mod.js",
                    "import { username } from \"herdr\";\
                     export default text(username());",
                )],
            ),
            fixture(
                "broken-mod",
                &[
                    ("mod.js", "export default text(\"hi\");"),
                    ("mod.json", "{nope"),
                ],
            ),
        ];
        let picker = ModPicker::new(entries, "decl-mod", true);
        assert_eq!(
            picker
                .entries
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            vec!["decl-mod", "rtui-only-mod", "broken-mod"],
            "rows never reorder"
        );
        let cfg = config::Config::default();
        for width in [60u16, 80, 100] {
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(width, 24),
            )
            .unwrap();
            term.draw(|f| {
                crate::picker::draw_picker(
                    f,
                    &cfg,
                    &picker,
                    "decl-mod",
                    &[],
                )
            })
            .unwrap();
            let buffer = term.backend().buffer().clone();
            let mut text = String::new();
            for y in 0..buffer.area.height {
                for x in 0..buffer.area.width {
                    text.push_str(buffer[(x, y)].symbol());
                }
                text.push('\n');
            }
            for want in [
                "decl-mod",
                "uni:Compatible",
                "rtui-only-mod",
                "uni:Partial",
                "broken-mod",
                "uni:—",
            ] {
                assert!(
                    text.contains(want),
                    "width {width} missing {want}:\n{text}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn picker_switch_success_and_failure_keeps_old_175() {
        // #175: switch replaces the watcher only on success;
        // a broken mod keeps the old one running (path +
        // node untouched), never a blank pane.
        let dir = std::env::temp_dir().join(format!(
            "herdr-rtui-picker-switch-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("good")).unwrap();
        std::fs::create_dir_all(dir.join("bad")).unwrap();
        std::fs::create_dir_all(dir.join("next")).unwrap();
        std::fs::write(
            dir.join("good/mod.js"),
            r#"export default {"type":"text","text":"good mod"};"#,
        )
        .unwrap();
        std::fs::write(dir.join("bad/mod.js"), "export default {{{").unwrap();
        std::fs::write(
            dir.join("next/mod.js"),
            r#"export default {"type":"text","text":"next mod"};"#,
        )
        .unwrap();
        let mut watcher = ModWatcher::new_with(
            dir.join("good/mod.js"),
            HerdrData::default(),
        )
        .unwrap();
        let bad = picker_entry(
            "bad",
            config::ModSourceKind::Installed,
            Some(dir.join("bad/mod.js")),
        );
        let err = switch_mod(&mut watcher, &bad, HerdrData::default())
            .expect_err("broken mod must fail");
        assert!(err.contains("bad failed to load"), "{err}");
        assert_eq!(watcher.path, dir.join("good/mod.js"), "old mod kept");
        // No entry file: honest error, old mod kept.
        let no_entry = picker_entry("ghost", config::ModSourceKind::Bundled, None);
        assert!(switch_mod(&mut watcher, &no_entry, HerdrData::default()).is_err());
        assert_eq!(watcher.path, dir.join("good/mod.js"));
        // Success swaps path + tree.
        let next = picker_entry(
            "next",
            config::ModSourceKind::Bundled,
            Some(dir.join("next/mod.js")),
        );
        assert_eq!(
            switch_mod(&mut watcher, &next, HerdrData::default()).unwrap(),
            "next"
        );
        assert_eq!(watcher.path, dir.join("next/mod.js"));
        assert_eq!(watcher.node.text.as_deref(), Some("next mod"));
    }

    #[test]
    fn layout_switch_in_help_sections_194() {
        // #194: prefix+Shift+l is a core table entry, so the
        // overlay + helpSections() list it dynamically;
        // prefix+l spatial row is untouched; disable changes
        // the claim instead of lying.
        let cfg = config::Config::default();
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("Shift+l"), "{text}");
        assert!(text.contains("switch layout (next; session only)"), "{text}");
        assert!(text.contains("spatial focus left/down/up/right"), "{text}");
        let mut cfg = config::Config::default();
        cfg.hotkey_remap
            .insert("prefix+shift+l".into(), String::new());
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("disabled in settings"), "{text}");
        assert!(
            !text.contains("switch layout (next; session only)"),
            "{text}"
        );
    }

    #[test]
    fn layout_switch_docks_by_place_194_195() {
        // #194 x #195: prefix+L enabling a layout's mod docks
        // it by manifest place/size like the picker (the
        // handler builds LayoutState::docked from the switched
        // entry), replacing whatever dock was open; picker
        // None afterwards closes back to the full terminal.
        let cfg = config::Config::default();
        let frame = ratatui::layout::Rect::new(0, 0, 160, 36);
        let entry = |name: &str, place: &str, size: f64| config::ModInfo {
            name: name.into(),
            place: Some(place.into()),
            size: Some(size),
            ..Default::default()
        };
        // Right dock open (clock), then layout switch to a
        // place:main preset: dock replaced, main area filled.
        let mut layout =
            LayoutState::docked(&cfg, "braille-clock", &entry("braille-clock", "right", 32.0));
        assert_eq!(layout.mod_dock, ModDock::Right);
        assert_eq!(layout.mod_size, 32);
        layout =
            LayoutState::docked(&cfg, "layout-board", &entry("layout-board", "main", 64.0));
        assert_eq!(layout.mod_dock, ModDock::Main);
        assert_eq!(layout.mod_name.as_deref(), Some("layout-board"));
        let geo = pane_geometry(frame, &cfg, &layout);
        assert!(geo.output.is_none(), "preset fills main area");
        assert_eq!(geo.main.x + geo.main.width, frame.width, "flush right");
        // Layout referencing a right mod opens its right dock
        // at manifest size (saved mod_sizes would win).
        layout = LayoutState::docked(&cfg, "herdr", &entry("herdr", "right", 52.0));
        assert_eq!(layout.mod_dock, ModDock::Right);
        assert_eq!(layout.mod_size, 52);
        assert_eq!(layout.dock_label(), "herdr right 52 cols");
        // Picker None after a layout switch: full terminal.
        layout.close_mod();
        assert_eq!(layout.mod_dock, ModDock::Hidden);
        let geo = pane_geometry(frame, &cfg, &layout);
        assert_eq!(geo.main.width, 0);
        assert_eq!(geo.output.unwrap().height, geo.pane_area.height);
    }

    #[test]
    fn picker_in_help_sections_and_draw_175() {
        // #175: prefix+m is a core table entry, so help
        // overlay + helpSections() list it; remap/disable
        // change the claim like every other core key.
        let cfg = config::Config::default();
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("mod picker (re-select or none turns mod off)"), "{text}");
        let mut cfg = config::Config::default();
        cfg.hotkey_remap.insert("prefix+m".into(), String::new());
        let text = help_lines(&cfg, &std::collections::BTreeMap::new()).join("\n");
        assert!(text.contains("disabled in settings"), "{text}");
        assert!(!text.contains("mod picker (dock or float"), "{text}");
        // Drawn overlay: groups, current marker, footer.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_dir = std::env::temp_dir().join(format!(
            "herdr-rtui-picker-draw-test-{}/herdr",
            std::process::id()
        ));
        std::fs::create_dir_all(&mod_dir).unwrap();
        let mod_path = mod_dir.join("mod.js");
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"header"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let entries = vec![
            picker_entry("braille-clock", config::ModSourceKind::Bundled, None),
            picker_entry("herdr", config::ModSourceKind::Bundled, None),
            picker_entry("my-mod", config::ModSourceKind::Installed, None),
        ];
        let app = App {
            picker: Some(ModPicker::new(entries, "herdr", true)),
            ..App::default()
        };
        let cfg = config::Config::default();
        let mut term =
            Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        let mut hitboxes = Vec::new();
        term.draw(|f| {
            let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &LayoutState::from_cfg(&cfg), &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
        })
        .unwrap();
        let buf = term.backend().buffer();
        let frame = (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width)
                    .map(|x| buf[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(frame.contains("mods — Enter open/close, none turns all off"), "{frame}");
        assert!(frame.contains("(none — turn off mods)"), "none row: {frame}");
        assert!(frame.contains("Bundled"), "{frame}");
        assert!(frame.contains("Installed"), "{frame}");
        assert!(frame.contains("herdr ●"), "current marked: {frame}");
        assert!(frame.contains("Shift+S default"), "{frame}");
        assert!(frame.contains("COMMAND \u{b7} picker"), "status pill: {frame}");
    }


    #[test]
    fn mod_input_keys_and_cycle() {
        // #413: pane-line editing chords, plain typing is
        // insert, unknown chords swallow; Tab cycle wraps
        // in render order.
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let op = |c, m| mod_input_op(&KeyEvent::new(c, m), false);
        let top = |c, m| mod_input_op(&KeyEvent::new(c, m), true);
        assert_eq!(op(KeyCode::Char('x'), KeyModifiers::NONE),
            Some(("insert", "x".into())));
        assert_eq!(op(KeyCode::Char('\u{4e2d}'), KeyModifiers::NONE),
            Some(("insert", "\u{4e2d}".into())));
        assert_eq!(op(KeyCode::Enter, KeyModifiers::NONE).unwrap().0, "submit");
        assert_eq!(op(KeyCode::Char('a'), KeyModifiers::CONTROL).unwrap().0, "home");
        assert_eq!(op(KeyCode::Char('u'), KeyModifiers::CONTROL).unwrap().0, "kill_line");
        assert_eq!(op(KeyCode::Char('w'), KeyModifiers::CONTROL).unwrap().0, "delete_word");
        assert_eq!(op(KeyCode::Char('q'), KeyModifiers::CONTROL), None);
        assert_eq!(op(KeyCode::Char('q'), KeyModifiers::ALT), None);
        assert_eq!(op(KeyCode::Up, KeyModifiers::NONE), None);
        // Textarea: Enter newline, Ctrl/Alt+Enter + Ctrl+J
        // submit, Up/Down move.
        assert_eq!(top(KeyCode::Enter, KeyModifiers::NONE).unwrap().0, "newline");
        assert_eq!(top(KeyCode::Enter, KeyModifiers::CONTROL).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Enter, KeyModifiers::ALT).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Char('j'), KeyModifiers::CONTROL).unwrap().0, "submit");
        assert_eq!(top(KeyCode::Up, KeyModifiers::NONE).unwrap().0, "up");
        assert_eq!(top(KeyCode::Down, KeyModifiers::NONE).unwrap().0, "down");
        let node = ratatui_shell::v_flex(vec![
            ratatui_shell::input("input-1", ""),
            ratatui_shell::input("input-2", ""),
        ]);
        assert_eq!(mod_input_cycle(&node, "input-1", true).as_deref(), Some("input-2"));
        assert_eq!(mod_input_cycle(&node, "input-2", true).as_deref(), Some("input-1"));
        assert_eq!(mod_input_cycle(&node, "input-1", false).as_deref(), Some("input-2"));
    }

    #[test]
    fn close_nothing_hint_names_mod_picker_route() {
        // prefix+x semantics kept (split, else tab, never the
        // mod dock); only the nothing-to-close hint changes.
        assert_eq!(
            close_nothing_hint(true, "Ctrl+B"),
            "last tab · x won't close mod — Ctrl+B m → None"
        );
        assert_eq!(
            close_nothing_hint(false, "Ctrl+B"),
            "last tab — Ctrl+B c opens another"
        );
        // Configured prefix is named, never hard-coded Ctrl+B.
        assert_eq!(
            close_nothing_hint(true, "Ctrl+A"),
            "last tab · x won't close mod — Ctrl+A m → None"
        );
        // Feedback segment order: detail (last action first)
        // right after the mode pill; idle order unchanged.
        let seg = |feedback: bool| {
            status_line_segments(
                "Mod".into(),
                " hints".into(),
                "│3 terms".into(),
                "│detail".into(),
                None,
                feedback,
            )
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
        };
        assert_eq!(seg(true), ["Mod", "│detail", "│3 terms", " hints"]);
        assert_eq!(seg(false), ["Mod", " hints", "│3 terms", "│detail"]);
    }

    #[test]
    fn close_nothing_hint_readable_at_100_and_80_cols() {
        // Rendered status bar (not just the string): docked
        // mod, Mod focus, last-tab hint as last action. The
        // full hint must survive at 100 cols (it truncated to
        // `last tab — pre…` before) and at a narrow 80 cols.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-ctrlbx-hint-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"clock"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let app = App { focus_pane: FocusPane::Mod, ..Default::default() };
        let layout = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 32,
            mod_name: Some("paint-clock".into()),
        };
        let hint = close_nothing_hint(true, "Ctrl+B");
        for width in [100u16, 80] {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| {
                let _ = draw(
                    f,
                    &snap,
                    &watcher,
                    &mut hitboxes,
                    Some(&hint),
                    &app,
                    "events: demo",
                    &cfg,
                    None,
                    &layout,
                    &mut overlay::OverlayStack::default(),
                    None,
                    &mod_graphics::FrameImages::default(),
                    ratatui_shell::FALLBACK_CELL_PX,
                );
            })
            .unwrap();
            let buf = term.backend().buffer();
            let status: String = (0..buf.area.width)
                .map(|x| buf[(x, 29)].symbol())
                .collect();
            assert!(
                status.contains(&hint),
                "full hint at {width} cols, status: {status}"
            );
        }
    }

    #[test]
    fn cm_indicator_states_active_and_fixed_slot() {
        use config::IconSet::{Ascii, Unicode};
        // Text: fixed 3 cells in every state and icon set.
        for (state, uni, asc) in [
            (CmState::Off, "CM○", "CMo"),
            (CmState::On, "CM○", "CMo"),
            (CmState::Blocked, "CM!", "CM!"),
            (CmState::Error, "CM×", "CMx"),
            (CmState::HandoverRunning, "CM●", "CM*"),
            (CmState::HandoverWaiting, "CM⇅", "CMv"),
        ] {
            assert_eq!(cm_indicator(state, Unicode), uni);
            assert_eq!(cm_indicator(state, Ascii), asc);
            assert_eq!(display_width(&cm_indicator(state, Unicode)), 3);
            assert_eq!(display_width(&cm_indicator(state, Ascii)), 3);
        }
        // State: off wins, then error, then not-live blocked.
        assert_eq!(cm_state(false, true, true), CmState::Off);
        assert_eq!(cm_state(true, true, true), CmState::Error);
        assert_eq!(cm_state(true, false, false), CmState::Blocked);
        assert_eq!(cm_state(true, false, true), CmState::On);
        // Handover hint only when on + live; error/blocked win.
        assert_eq!(
            cm_state_handover(true, false, true, 1),
            CmState::HandoverRunning
        );
        assert_eq!(
            cm_state_handover(true, false, true, 2),
            CmState::HandoverWaiting
        );
        assert_eq!(
            cm_state_handover(true, false, false, 1),
            CmState::Blocked
        );
        assert_eq!(
            cm_state_handover(false, false, true, 2),
            CmState::Off
        );
        // Handover error: red CM× even when hc not live.
        assert_eq!(
            cm_state_handover(true, false, false, 3),
            CmState::Error
        );
        // Idle-on brighter than off.
        assert_ne!(
            cm_style(CmState::On, &config::Config::default()),
            cm_style(CmState::Off, &config::Config::default())
        );
        // Active: docked herdr-cm (incl. embedded label) or
        // overlay; hidden dock / other mods do not count.
        assert!(cm_active(false, Some("herdr-cm"), "herdr-cm", &[]));
        assert!(cm_active(false, None, "herdr-cm (embedded)", &[]));
        assert!(cm_active(true, None, "paint-clock", &["herdr-cm".into()]));
        assert!(!cm_active(true, None, "herdr-cm", &[]));
        assert!(!cm_active(false, Some("paint-clock"), "paint-clock", &[]));
        // Rendered bar at 60/80/100: indicator pinned to the
        // last 3 cells, off (demo, no mod) and blocked (cm
        // docked, demo) alike — the rest never shifts into it.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-cm-indicator-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"cm"};"#)
            .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let cfg = config::Config::default();
        let app = App::default();
        for (layout, want) in [
            (LayoutState::from_cfg(&cfg), "CM○"),
            (
                LayoutState {
                    sidebar_width: 22,
                    mod_dock: ModDock::Right,
                    mod_size: 32,
                    mod_name: Some("herdr-cm".into()),
                },
                "CM!",
            ),
        ] {
            for width in [60u16, 80, 100] {
                let mut term =
                    Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
                let mut hitboxes = Vec::new();
                term.draw(|f| {
                    let _ = draw(
                        f,
                        &snap,
                        &watcher,
                        &mut hitboxes,
                        None,
                        &app,
                        "events: demo",
                        &cfg,
                        None,
                        &layout,
                        &mut overlay::OverlayStack::default(),
                        None,
                        &mod_graphics::FrameImages::default(),
                        ratatui_shell::FALLBACK_CELL_PX,
                    );
                })
                .unwrap();
                let buf = term.backend().buffer();
                let status: String = (0..buf.area.width)
                    .map(|x| buf[(x, 29)].symbol())
                    .collect();
                assert_eq!(display_width(&status), width as usize, "{width}: {status}");
                assert!(
                    status.ends_with(want),
                    "{want} pinned at {width} cols, status: {status}"
                );
            }
        }
    }

    #[test]
    fn outer_borders_only_internal_dividers() {
        // #314/#351: far-left/far-right/bottom flush panes
        // omit that side (space is expensive; the bottom
        // row above the status bar is interior); internal
        // split leaves keep their dividers.
        let area = ratatui::layout::Rect { x: 0, y: 1, width: 100, height: 20 };
        let r = |x, w| ratatui::layout::Rect { x, y: 1, width: w, height: 20 };
        assert_eq!(
            outer_borders(r(0, 22), area),
            Borders::ALL - Borders::LEFT - Borders::BOTTOM
        );
        assert_eq!(
            outer_borders(r(60, 40), area),
            Borders::ALL - Borders::RIGHT - Borders::BOTTOM
        );
        // Internal leaf not touching the bottom: all sides.
        let leaf = ratatui::layout::Rect { x: 22, y: 1, width: 38, height: 10 };
        assert_eq!(outer_borders(leaf, area), Borders::ALL);
        // Full-area pane: top title line only.
        assert_eq!(outer_borders(r(0, 100), area), Borders::TOP);
        // pane_inner matches the drawn interior: bottom
        // row reclaimed, flush sides not inset.
        let inner = pane_inner(r(22, 78), area, true);
        assert_eq!(
            inner,
            ratatui::layout::Rect { x: 23, y: 2, width: 77, height: 19 }
        );
        assert_eq!(pane_inner(r(0, 100), area, false), r(0, 100));
    }

    #[test]
    fn status_symbols_both_sets_and_vivid_colors() {
        use config::IconSet::{Ascii, Unicode};
        let kinds = [
            (StatusKind::Live, "●", "*"),
            (StatusKind::Working, "●", "*"),
            (StatusKind::Idle, "○", "o"),
            (StatusKind::Demo, "○", "o"),
            (StatusKind::Blocked, "!", "!"),
            (StatusKind::Error, "×", "x"),
            (StatusKind::Done, "✓", "+"),
            (StatusKind::Unknown, "?", "?"),
        ];
        for (kind, uni, asc) in kinds {
            assert_eq!(status_symbol(kind, Unicode), uni, "{kind:?}");
            assert_eq!(status_symbol(kind, Ascii), asc, "{kind:?}");
        }
        assert_eq!(status_kind(Some("working")), Some(StatusKind::Working));
        assert_eq!(status_kind(Some("blocked")), Some(StatusKind::Blocked));
        assert_eq!(status_kind(Some("idle")), Some(StatusKind::Idle));
        assert_eq!(status_kind(Some("done")), Some(StatusKind::Done));
        assert_eq!(status_kind(Some("running")), Some(StatusKind::Working));
        assert_eq!(status_kind(Some("live")), Some(StatusKind::Live));
        assert_eq!(status_kind(Some("weird")), Some(StatusKind::Unknown));
        // #314: needs-you (blocked) is distinct from error in
        // symbol, color, and word; every kind has a word.
        assert_ne!(status_symbol(StatusKind::Blocked, Unicode),
                   status_symbol(StatusKind::Error, Unicode));
        assert_ne!(status_color_hex(StatusKind::Blocked, false),
                   status_color_hex(StatusKind::Error, false));
        for (kind, word) in [
            (StatusKind::Working, "working"),
            (StatusKind::Blocked, "blocked"),
            (StatusKind::Idle, "idle"),
            (StatusKind::Done, "done"),
            (StatusKind::Demo, "demo"),
            (StatusKind::Error, "error"),
            (StatusKind::Unknown, "unknown"),
        ] {
            assert_eq!(status_word(kind), word, "{kind:?}");
        }
        assert_eq!(status_kind(None), None);
        // Vivid state colors keep >=3:1 contrast against the
        // background and chrome of every bundled theme; idle
        // stays dim (energy contrast reads as state).
        let lum = |hex: &str| {
            let v = u32::from_str_radix(&hex[1..], 16).unwrap();
            let lin = |c: u32| {
                let c = c as f32 / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
        };
        for theme in ["graphite", "ink", "moss", "paper"] {
            let palette = config::preset_palette(theme).unwrap();
            let cfg = config::Config { palette: palette.clone(), ..Default::default() };
            let light = palette_is_light(&cfg);
            assert_eq!(light, theme == "paper", "{theme}");
            for kind in [StatusKind::Live, StatusKind::Blocked, StatusKind::Error, StatusKind::Done] {
                let fg = lum(status_color_hex(kind, light).unwrap());
                for bg_hex in [&palette.background, &palette.chrome] {
                    let bg = lum(bg_hex);
                    let ratio = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
                    assert!(ratio >= 3.0, "{theme} {kind:?} vs {bg_hex}: {ratio:.2}");
                }
                assert!(status_style(kind, &cfg).add_modifier.contains(Modifier::BOLD));
            }
            assert_eq!(status_color_hex(StatusKind::Idle, light), None);
        }
    }

    #[test]
    fn energy_motion_spinner_pulse_and_pause() {
        // refs #450: one-icon motion, resting phase 0,
        // motion-off still, pause when nothing active.
        let cfg = config::Config::default();
        assert!(cfg.motion, "motion on by default");
        // Phase 0 = resting deterministic snapshot frame.
        assert_eq!(motion_symbol(StatusKind::Working, &cfg, 0), "\u{25cf}");
        assert_eq!(motion_symbol(StatusKind::Blocked, &cfg, 0), "!");
        // Working spins in the same cell, cycles.
        let frames: Vec<_> = (1..=10)
            .map(|ph| motion_symbol(StatusKind::Working, &cfg, ph))
            .collect();
        assert_eq!(frames[0], "\u{280b}");
        assert!(frames.iter().all(|f| display_width(f) == 1));
        assert_eq!(
            motion_symbol(StatusKind::Working, &cfg, 11),
            frames[0],
            "spinner cycles"
        );
        // Blocked/idle/done/error never change shape.
        for kind in [
            StatusKind::Blocked,
            StatusKind::Idle,
            StatusKind::Done,
            StatusKind::Error,
            StatusKind::Live,
        ] {
            for ph in 0..12 {
                assert_eq!(
                    motion_symbol(kind, &cfg, ph),
                    status_symbol(kind, cfg.icons),
                    "{kind:?} phase {ph}"
                );
            }
        }
        // Ascii spinner.
        let mut ascii = cfg.clone();
        ascii.icons = config::IconSet::Ascii;
        assert_eq!(motion_symbol(StatusKind::Working, &ascii, 1), "-");
        assert_eq!(motion_symbol(StatusKind::Working, &ascii, 2), "\\");
        assert_eq!(motion_symbol(StatusKind::Working, &ascii, 5), "-");
        // Pulse: dim on even phases past resting only.
        assert!(!pulse_dim(&cfg, 0));
        assert!(!pulse_dim(&cfg, 1));
        assert!(pulse_dim(&cfg, 2));
        assert!(!pulse_dim(&cfg, 3));
        // Motion off: still symbol, no pulse, no wake.
        let mut off = cfg.clone();
        off.motion = false;
        assert_eq!(motion_symbol(StatusKind::Working, &off, 3), "\u{25cf}");
        assert!(!pulse_dim(&off, 2));
        // Active only with working/blocked; idle pauses.
        let mut snap = hc::demo_snapshot("demo");
        assert!(motion_active(&snap, &cfg));
        assert_eq!(motion_wake(&snap, &cfg), Some(MOTION_FRAME));
        assert_eq!(motion_wake(&snap, &off), None);
        for t in &mut snap.terminals {
            t.status = Some("idle".into());
        }
        assert!(!motion_active(&snap, &cfg));
        assert_eq!(motion_wake(&snap, &cfg), None, "paused idle");
        snap.terminals[0].status = Some("blocked".into());
        assert!(motion_active(&snap, &cfg));
        // status_span follows phase; restore resting after.
        set_motion_phase(1);
        assert_eq!(status_span(StatusKind::Working, &cfg).content, "\u{280b}");
        set_motion_phase(2);
        let blocked = status_span(StatusKind::Blocked, &cfg);
        assert_eq!(blocked.content, "!");
        assert!(blocked.style.add_modifier.contains(Modifier::DIM));
        assert!(!blocked.style.add_modifier.contains(Modifier::BOLD));
        set_motion_phase(0);
        assert_eq!(status_span(StatusKind::Working, &cfg).content, "\u{25cf}");
    }

    #[test]
    fn idle_frame_skip_guards_564() {
        // Time deadlines dirty a frame once, when they
        // pass after the last draw — never repeatedly.
        let t0 = std::time::Instant::now();
        let due = t0 + Duration::from_millis(350);
        assert!(!time_deadline_dirty(
            &[due],
            Some(t0),
            t0 + Duration::from_millis(349)
        ));
        assert!(time_deadline_dirty(
            &[due],
            Some(t0),
            t0 + Duration::from_millis(350)
        ));
        assert!(!time_deadline_dirty(
            &[due],
            Some(t0 + Duration::from_millis(400)),
            t0 + Duration::from_millis(500)
        ));
        assert!(time_deadline_dirty(&[due], None, due));
        // Foreground-only events coalesce to the cd
        // budget; other kinds refresh at once.
        assert!(event_refresh_now(None, t0, true));
        assert!(!event_refresh_now(
            Some(t0),
            t0 + Duration::from_millis(499),
            true
        ));
        assert!(event_refresh_now(
            Some(t0),
            t0 + Duration::from_millis(500),
            true
        ));
        assert!(event_refresh_now(Some(t0), t0, false));
        // Unchanged snapshot detection: display fields
        // count, stale bookkeeping does not.
        let snap = hc::demo_snapshot("demo");
        let mut same = snap.clone();
        same.stale = !same.stale;
        assert!(snapshot_same(&snap, &same));
        let mut moved = snap.clone();
        moved.terminals[0].root_cwd = Some("/tmp/elsewhere".into());
        assert!(!snapshot_same(&snap, &moved));
        let mut status = snap.clone();
        status.terminals[0].status = Some("working".into());
        if snap.terminals[0].status.as_deref() == Some("working") {
            status.terminals[0].status = Some("idle".into());
        }
        assert!(!snapshot_same(&snap, &status));
    }

    #[test]
    fn cjk_tab_regions_use_display_width() {
        let mut app = App::default();
        app.tabs[0].name = "你好世界".into(); // 8 cells, 4 chars
        app.tabs.push(TabState::new("shell"));
        let labels = tab_labels(&app);
        assert_eq!(display_width(&labels[0]), 16); // ⚑ ╭ 1 你好世界 ╮
        let regions = tab_regions(100, &app, 10);
        // Left tabs start after `>_ + ` (refs #487).
        assert_eq!(regions[0], (5, 21, 0), "CJK tab spans its cells");
        assert_eq!(regions[1].0, 22, "next tab after one gap");
        assert_eq!(tab_at(100, &app, 10, 20), Some(0));
        assert_eq!(tab_at(100, &app, 10, 22), Some(1));
    }

    #[test]
    fn sidebar_word_and_count_policy() {
        // Space audit 5: sidebar word only working/blocked.
        for kind in [
            StatusKind::Live,
            StatusKind::Idle,
            StatusKind::Done,
            StatusKind::Error,
            StatusKind::Unknown,
            StatusKind::Demo,
        ] {
            assert!(!sidebar_word_allowed(kind), "{kind:?}");
        }
        assert!(sidebar_word_allowed(StatusKind::Working));
        assert!(sidebar_word_allowed(StatusKind::Blocked));
        // Drawn sidebar rows: live/idle icon+color only,
        // short working/blocked names keep the word whole.
        let cfg = config::Config::default();
        let text = |line: &Line| {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect::<String>()
        };
        let row = |kind, name| {
            text(&sidebar_status_line("    ", Some(kind), None, None, name, 16, Style::default(), &cfg))
        };
        assert_eq!(row(StatusKind::Live, "a1"), "    \u{25cf} a1");
        assert_eq!(row(StatusKind::Idle, "a1"), "    \u{25cb} a1");
        assert_eq!(row(StatusKind::Working, "a1"), "    \u{25cf} a1 working");
        assert_eq!(row(StatusKind::Blocked, "a1"), "    ! a1 blocked");
        // Long name: word does not fit whole at 17-wide
        // sidebar, icon+color still pop (known tradeoff).
        assert_eq!(row(StatusKind::Blocked, "claude"), "    ! claude");
        // Space audit 6: count only when folded.
        assert_eq!(count_label("alpha", 2, 1, false, cfg.icons), "alpha");
        assert_eq!(count_label("alpha", 2, 0, true, cfg.icons), "alpha (2)");
        assert_eq!(count_label("local", 0, 0, true, cfg.icons), "local (0)");
        // Default sidebar width 17 (22 -> 17, item 5).
        assert_eq!(cfg.sidebar_width, 17);
    }

    #[test]
    fn machine_rows_state_count_and_budget() {
        // refs #349: one icon per line (fold marker),
        // identity color on marker+name, unreachable
        // dim/red, needs-you marker amber.
        let cfg = config::Config::default();
        let style = Style::default();
        let text = |line: &Line| {
            line.spans.iter().map(|sp| sp.content.as_ref()).collect::<String>()
        };
        let node = |id: &str, label: &str, state: MachineState, terminals: usize| MachineInfo {
            id: id.into(),
            label: label.into(),
            entry: Some(0),
            terminals,
            agents: 0,
            status: None,
            state,
            local: id == "local",
        };
        let box_node = node("box", "box", MachineState::Connected, 2);
        let line = machine_row_line(&box_node, false, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25be} box");
        assert_eq!(
            line.spans[0].style.fg, line.spans[1].style.fg,
            "marker + name share identity color"
        );
        assert!(machine_color_hex("box", &cfg).is_some());
        assert_eq!(
            machine_color_hex("box", &cfg),
            machine_color_hex("box", &cfg),
            "same machine, same color"
        );
        let mut down = node("box", "box", MachineState::Unreachable, 0);
        let line = machine_row_line(&down, true, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25b8} box (0)");
        assert_eq!(
            line.spans[0].style.fg,
            status_style(StatusKind::Error, &cfg).fg
        );
        assert_eq!(line.spans[1].style.fg, Some(color(&cfg.palette.dim)));
        down.state = MachineState::Connected;
        down.status = Some("blocked".into());
        let line = machine_row_line(&down, true, 20, style, &cfg);
        assert_eq!(
            line.spans[0].style.fg,
            status_style(StatusKind::Blocked, &cfg).fg,
            "needs-you inside: marker amber even folded"
        );
        // Space row: indent + marker only, no status symbol.
        let sp = SpaceInfo {
            id: SpaceId::new("box", "api"),
            name: "api".into(),
            terminals: 1,
            agents: 0,
            status: Some("blocked".into()),
            bookmark: false,
            unavailable: false,
            groups: Vec::new(),
        };
        let line = space_row_line_rename(&sp, false, true, 20, &cfg, None, None);
        assert_eq!(text(&line), "  \u{25be} api");
        assert_eq!(
            line.spans[1].style.fg,
            status_style(StatusKind::Blocked, &cfg).fg
        );
        // Same space name, two machines: different identity
        // seed; qualified override wins over bare name.
        let mut cfg2 = cfg.clone();
        cfg2.space_colors.insert("api".into(), "#111111".into());
        cfg2.space_colors.insert("box/api".into(), "#222222".into());
        assert_eq!(
            space_color_hex_id(&SpaceId::new("box", "api"), &cfg2).as_deref(),
            Some("#222222")
        );
        assert_eq!(
            space_color_hex_id(&SpaceId::new("local", "api"), &cfg2).as_deref(),
            Some("#111111")
        );
        // 22-cell sidebar budget: ellipsized, never over.
        let long = node(
            "a-very-long-machine-name",
            "a-very-long-machine-name",
            MachineState::Unknown,
            12,
        );
        let line = machine_row_line(&long, false, 20, style, &cfg);
        assert!(display_width(&text(&line)) <= 20, "{}", text(&line));
        assert!(text(&line).contains('\u{2026}'));
        // Empty machine.list: local synthesized, count
        // includes machine-less terminals.
        let mut snap = hc::demo_snapshot("demo");
        snap.machines.clear();
        let nodes = machine_nodes(&snap);
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].terminals, 3);
        assert_eq!(
            sidebar_rows(&snap, &App::default())[0],
            SidebarRow::Machine(0)
        );
        // Unconnected machine (refs #349): name only in the
        // sidebar, dim/unreachable state — never the
        // token-like core id or member key (decode-side
        // guarantee tested in hc.rs; here the rendered row).
        let mut snap = hc::demo_snapshot("demo");
        snap.machines = vec![hc::Entry {
            label: "build-box".into(),
            detail: "unconnected".into(),
            address: "build-box".into(),
            output: Vec::new(),
            cwd: None,
            root_cwd: None,
            name_override: None,
            status: Some("unconnected".into()),
            machine: Some("build-box".into()),
            space: None,
            space_id: None,
            read_error: None,
            foreground_name: None,
            foreground_is_root: false,
            root_pid: None,
            foreground_pid: None,
            agent_name: None,
        }];
        let nodes = machine_nodes(&snap);
        let remote = nodes.iter().find(|n| n.id == "build-box").unwrap();
        assert_eq!(remote.label, "build-box");
        assert_eq!(remote.state, MachineState::Unreachable);
        let line = machine_row_line(remote, false, 20, style, &cfg);
        assert_eq!(text(&line), "\u{25be} build-box");
        assert_eq!(line.spans[1].style.fg, Some(color(&cfg.palette.dim)));
        assert!(!text(&line).contains("core-"));
    }

    #[test]
    fn chrome_fits_widths_60_80_100_120() {
        // Stability contract: fixed budgets, defined shrink
        // (hints long->short, names
        // ellipsize), right marker + mode pill never pushed
        // off, nothing jams the border.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-chrome-widths-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config, width: u16| -> Vec<String> {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(width, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let app = App::default();
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", cfg, None, &layout, &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            let buf = term.backend().buffer();
            (0..buf.area.height)
                .map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect())
                .collect()
        };
        let cfg = config::Config::default();
        for width in [60u16, 80, 100, 120] {
            let lines = frame(&cfg, width);
            let top = &lines[0];
            assert!(top.contains("○ demo"), "{width} marker: {top}");
            assert!(!top.contains("Report issue") && !top.contains("report"),
                "{width} no report tab button (#398): {top}");
            // Needs-you strip reserved above status (#398).
            let strip = &lines[lines.len() - 2];
            assert!(strip.contains("needs you: codex"), "{width} strip: {strip}");
            // Merged top row (refs #487): pane icons in
            // the tab row at every width incl. 60 (flag
            // hidden while sidebar-focused, slot kept);
            // pane content + sidebar tree start row 1.
            assert!(top.contains("\u{25a1} | - \u{2197} \u{00d7}"),
                "{width} merged icons: {top}");
            assert!(lines[1].contains("\u{25be} local"),
                "{width} tree at top: {}", lines[1]);
            assert!(lines[1].contains("(demo output"),
                "{width} content at top: {}", lines[1]);
            let all = lines.join("\n");
            assert!(!all.contains("[working]") && !all.contains("[blocked]"), "{width}:\n{all}");
            assert!(all.contains("claude"), "{width} name visible:\n{all}");
            // Expanded machine/space rows: no count (audit 6).
            assert!(
                all.contains("\u{25be} local") && !all.contains("local (3)"),
                "{width} machine row:\n{all}"
            );
            assert!(
                !all.contains("Enter new · y copy"),
                "{width} no actions row:\n{all}"
            );
            // #314: far-left/far-right outer edges borderless
            // (top/bottom lines flush), internal divider intact.
            for line in &lines[1..lines.len() - 1] {
                let first = line.chars().next().unwrap();
                let last = line.chars().last().unwrap();
                assert!(!"│╭╰├".contains(first), "{width} left edge: {line}");
                assert!(!"│╮╯┤".contains(last), "{width} right edge: {line}");
            }
            assert!(lines[2].contains('┃'), "{width} glow divider (#398): {}", lines[2]);
            // Sidebar at default 17: icon+color, word only
            // where it fits whole for working/blocked —
            // claude/codex names leave no room (audit 5).
            assert!(all.contains("\u{25c6} claude"), "{width} sidebar:\n{all}");
            assert!(all.contains("\u{25c6} codex"), "{width} sidebar:\n{all}");
            assert!(all.contains("scratch \u{25cb}"), "{width} shell collapsed to count:\n{all}");
            assert!(!all.contains("○ shell idle"), "{width} sidebar:\n{all}");
            // Status: pill + short hints + count fit whole.
            let status = lines.last().unwrap();
            assert!(status.starts_with("COMMAND \u{b7} sidebar"), "{width}: {status}");
            // Status chrome icons (#301) before CM slot.
            assert!(status.contains(" \u{2261}   \u{25c0}  CM"),
                "{width} status touch icons: {status}");
            assert!(status.contains("│3 terms"), "{width}: {status}");
            if width < 100 {
                assert!(status.contains("^B?"), "{width} short hints: {status}");
                assert!(!status.contains("Ctrl+B"), "{width} no long prefix in status: {status}");
            }
            if width >= 110 {
                // Status-bar icon+word segment, demo labelled.
                assert!(status.contains("○ demo"), "{width} status seg: {status}");
            }
            // Deterministic: same inputs, identical frame.
            assert_eq!(lines, frame(&cfg, width), "{width} deterministic");
        }
        // ASCII icons: same geometry, ASCII symbols only.
        let ascii = config::Config { icons: config::IconSet::Ascii, ..cfg.clone() };
        let lines = frame(&ascii, 80);
        let all = lines.join("\n");
        assert!(lines[0].contains("o demo"), "ascii marker: {}", lines[0]);
        assert!(lines[0].contains("o | - ^ x"), "ascii merged icons: {}", lines[0]);
        assert!(all.contains("t1"), "ascii pill:\n{all}");
        assert!(all.contains("@ claude"), "ascii sidebar:\n{all}");
        assert!(all.contains("@ codex"), "ascii sidebar:\n{all}");
        assert!(all.contains("scratch o"), "ascii shell collapsed to count:\n{all}");
        assert!(!all.contains('●') && !all.contains('○'), "no unicode symbols:\n{all}");
        // Geometry identical across icon sets (hue/shape only).
        let uni = frame(&cfg, 80);
        for (a, b) in uni.iter().zip(&lines) {
            assert_eq!(display_width(a), display_width(b));
        }
    }

    #[test]
    fn space_base_color_deterministic_override_off_geometry() {
        let cfg = config::Config::default();
        // Deterministic: same name, same hue, every call.
        assert_eq!(space_color_hex("api", &cfg), space_color_hex("api", &cfg));
        assert!(SPACE_HUES_DARK.contains(&space_color_hex("api", &cfg).unwrap().as_str()));
        // Override wins; off disables even overrides.
        let mut cfg2 = cfg.clone();
        cfg2.space_colors.insert("api".into(), "#ff8800".into());
        assert_eq!(space_color_hex("api", &cfg2).as_deref(), Some("#ff8800"));
        cfg2.space_color = false;
        assert_eq!(space_color_hex("api", &cfg2), None);
        // Every curated hue keeps >=3:1 vs bundled bg/chrome.
        let lum = |hex: &str| {
            let v = u32::from_str_radix(&hex[1..], 16).unwrap();
            let lin = |c: u32| {
                let c = c as f32 / 255.0;
                if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * lin(v >> 16 & 255) + 0.7152 * lin(v >> 8 & 255) + 0.0722 * lin(v & 255)
        };
        for theme in ["graphite", "ink", "moss", "paper"] {
            let palette = config::preset_palette(theme).unwrap();
            let hues = if theme == "paper" { SPACE_HUES_LIGHT } else { SPACE_HUES_DARK };
            for hue in hues {
                for bg_hex in [&palette.background, &palette.chrome] {
                    let (fg, bg) = (lum(hue), lum(bg_hex));
                    let ratio = (fg.max(bg) + 0.05) / (fg.min(bg) + 0.05);
                    assert!(ratio >= 3.0, "{theme} {hue} vs {bg_hex}: {ratio:.2}");
                }
            }
        }
        // fg_on picks readable text on fills.
        assert_eq!(fg_on(Color::Rgb(0xf4, 0x72, 0xb6)), Color::Rgb(0x17, 0x19, 0x1d));
        assert_eq!(fg_on(Color::Rgb(0x25, 0x63, 0xeb)), Color::Rgb(0xff, 0xff, 0xff));
        // Frame: two spaces, different name colors in buffer;
        // geometry identical with space colors off.
        let snap = hc::demo_snapshot("demo");
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-space-color-test-{}.js",
            std::process::id()
        ));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let frame = |cfg: &config::Config| {
            let mut term =
                Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
            let mut hitboxes = Vec::new();
            let app = App::default();
            let layout = LayoutState::from_cfg(cfg);
            term.draw(|f| {
                let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", cfg, None, &layout, &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
            })
            .unwrap();
            term.backend().buffer().clone()
        };
        let buf = frame(&cfg);
        let row_text = |buf: &ratatui::buffer::Buffer, y: u16| -> String {
            (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
        };
        // Hierarchy rows (refs #349/#487): local machine
        // (row 1), herdr-rtui space (row 2), scratch (row 5).
        assert!(row_text(&buf, 1).contains("\u{25be} local"), "{}", row_text(&buf, 1));
        assert!(row_text(&buf, 2).contains("herdr-rtui"), "{}", row_text(&buf, 2));
        assert!(row_text(&buf, 5).contains("scratch"), "{}", row_text(&buf, 5));
        // Expanded rows carry no count (audit 6).
        assert!(!row_text(&buf, 1).contains("(3)"), "{}", row_text(&buf, 1));
        assert!(!row_text(&buf, 2).contains("(2)"), "{}", row_text(&buf, 2));
        let fg_at = |buf: &ratatui::buffer::Buffer, y: u16, needle: &str| {
            let row = row_text(buf, y);
            let x = row.find(needle).unwrap() as u16;
            buf[(x, y)].fg
        };
        let c1 = fg_at(&buf, 2, "herdr-rtui");
        let c2 = fg_at(&buf, 5, "scratch");
        assert_ne!(c1, c2, "different spaces, different base colors");
        assert_eq!(
            c1,
            color(&space_color_hex_id(&SpaceId::new("local", "herdr-rtui"), &cfg).unwrap())
        );
        // Machine name in its identity color; space marker
        // (the line's one icon, after the 2-cell indent)
        // takes the aggregate blocked color, not identity.
        assert_eq!(
            fg_at(&buf, 1, "local"),
            color(&machine_color_hex("local", &cfg).unwrap())
        );
        assert_eq!(buf[(2, 2)].symbol(), "\u{25be}");
        assert_eq!(Some(buf[(2, 2)].fg), status_style(StatusKind::Blocked, &cfg).fg);
        let off = config::Config { space_color: false, ..cfg.clone() };
        let buf_off = frame(&off);
        for y in 0..24 {
            assert_eq!(row_text(&buf, y), row_text(&buf_off, y), "geometry row {y}");
        }
    }

    #[test]
    fn alt_direction_452() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
        let key = |c, m| KeyEvent::new(c, m);
        // Exact modifiers: Alt-only vs Alt+Shift distinct,
        // Ctrl/Super/Meta/extra Shift never stolen.
        for (code, mods, want) in [
            (KeyCode::Down, KeyModifiers::ALT, Some(AltDir::StackNext)),
            (KeyCode::Up, KeyModifiers::ALT, Some(AltDir::StackPrev)),
            (KeyCode::Right, KeyModifiers::ALT, Some(AltDir::TabNext)),
            (KeyCode::Left, KeyModifiers::ALT, Some(AltDir::TabPrev)),
            (KeyCode::PageDown, KeyModifiers::ALT, None),
            (KeyCode::PageUp, KeyModifiers::ALT, None),
            (KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SHIFT, Some(AltDir::SpaceNext)),
            (KeyCode::Up, KeyModifiers::ALT | KeyModifiers::SHIFT, Some(AltDir::SpacePrev)),
            (KeyCode::Right, KeyModifiers::ALT | KeyModifiers::SHIFT, Some(AltDir::MachineNext)),
            (KeyCode::Left, KeyModifiers::ALT | KeyModifiers::SHIFT, Some(AltDir::MachinePrev)),
            (KeyCode::Down, KeyModifiers::ALT | KeyModifiers::CONTROL, None),
            (KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SUPER, None),
            (KeyCode::Down, KeyModifiers::ALT | KeyModifiers::META, None),
            (KeyCode::Right, KeyModifiers::ALT | KeyModifiers::CONTROL, None),
            (KeyCode::PageDown, KeyModifiers::ALT | KeyModifiers::SHIFT, None),
            (KeyCode::Down, KeyModifiers::NONE, None),
            (KeyCode::PageDown, KeyModifiers::NONE, None),
        ] {
            assert_eq!(alt_direction(&key(code, mods)), want, "{code:?} {mods:?}");
        }
        // Fallback key names carry modifiers (pass-through
        // must not degrade to the plain key).
        assert_eq!(hc_key_name(&key(KeyCode::Up, KeyModifiers::ALT)).as_deref(), Some("alt+up"));
        assert_eq!(
            hc_key_name(&key(KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SHIFT)).as_deref(),
            Some("alt+shift+down")
        );
        assert_eq!(
            hc_key_name(&key(KeyCode::PageDown, KeyModifiers::ALT)).as_deref(),
            Some("alt+pagedown")
        );
        assert_eq!(hc_key_name(&key(KeyCode::PageUp, KeyModifiers::NONE)).as_deref(), Some("pageup"));

        let mk = |label: &str, addr: &str, machine: Option<&str>, space: &str, status: &str| {
            let mut e = entry(label, addr);
            e.machine = machine.map(|m| m.to_string());
            e.space = Some(space.to_string());
            e.status = Some(status.to_string());
            e
        };
        let snap = hc::Snapshot {
            source: "test".into(), live: true,
            terminals: vec![
                mk("t1 a1", "t1", None, "alpha", "idle"),
                mk("t2 a2", "t2", None, "alpha", "blocked"),
                mk("box/t3 b1", "box/t3", Some("box"), "api", "idle"),
                mk("box/t4 b2", "box/t4", Some("box"), "api", "blocked"),
                mk("t5 a3", "t5", None, "beta", "idle"),
                mk("box/t6 b3", "box/t6", Some("box"), "web", "idle"),
            ],
            machines: vec![], socket: None, diagnostic: vec![],
            hc_missing: false, stale: false,
        };

        // Stack: on + 2 panes switches/wraps/focuses;
        // off, 1 pane, zoomed pass through (Pane) or hint
        // (Sidebar). Alt+Down never blocked-jumps.
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        let mut app = App {
            selected: 0, focus_pane: FocusPane::Pane,
            split: Some(tree), stack: true, ..Default::default()
        };
        assert_eq!(alt_direction_outcome(AltDir::StackNext, &app, &snap), AltOutcome::Switch);
        let msg = apply_direction_action(&config::Action::StackNext, &mut app, &snap).unwrap();
        assert_eq!(app.selected, 1, "stack next, not blocked jump target order");
        assert!(msg.contains("stack 2/2"), "{msg}");
        apply_direction_action(&config::Action::StackNext, &mut app, &snap);
        assert_eq!(app.selected, 0, "wraps");
        apply_direction_action(&config::Action::StackPrev, &mut app, &snap);
        assert_eq!(app.selected, 1, "prev wraps back");
        app.stack = false;
        assert!(app.enter_type(&snap));
        assert_eq!(alt_direction_outcome(AltDir::StackNext, &app, &snap), AltOutcome::PassToProgram);
        app.focus_pane = FocusPane::Sidebar;
        assert_eq!(alt_direction_outcome(AltDir::StackNext, &app, &snap), AltOutcome::NothingToSwitch);
        app.focus_pane = FocusPane::Pane;
        app.stack = true;
        app.split = None;
        assert!(app.enter_type(&snap));
        assert_eq!(alt_direction_outcome(AltDir::StackNext, &app, &snap), AltOutcome::PassToProgram, "1 pane");
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        app.zoom = Some(FocusPane::Pane);
        assert_eq!(alt_direction_outcome(AltDir::StackNext, &app, &snap), AltOutcome::PassToProgram, "zoomed");
        app.zoom = None;

        // Tabs: pins -> other -> main -> pins, remembered
        // pane, focus lands in pane; 1 tab passes through.
        let mut app = App { selected: 0, focus_pane: FocusPane::Pane, ..Default::default() };
        assert!(app.enter_type(&snap));
        assert_eq!(alt_direction_outcome(AltDir::TabNext, &app, &snap), AltOutcome::PassToProgram, "1 tab");
        app.new_tab("work", &snap);
        app.selected = 2;
        app.save_tab(&snap);
        // Display order: work, then main anchored right.
        assert_eq!(app.tabs[1].name, "main");
        assert!(app.switch_tab(1, &snap));
        app.selected = 0;
        app.toggle_pin(&snap); // pin t1 left, then work, main right
        assert_eq!(app.tabs.len(), 3);
        assert!(app.tabs[0].pin.is_some());
        assert_eq!(app.tabs[2].name, "main");
        app.focus_pane = FocusPane::Sidebar;
        let msg = apply_direction_action(&config::Action::TabNext, &mut app, &snap).unwrap();
        assert_eq!(app.active_tab, 1, "pin -> work: {msg}");
        assert_eq!(app.selected, 2, "tab remembers its pane");
        assert_eq!(app.focus_pane, FocusPane::Pane);
        apply_direction_action(&config::Action::TabNext, &mut app, &snap);
        assert_eq!(app.active_tab, 2, "work -> main");
        apply_direction_action(&config::Action::TabNext, &mut app, &snap);
        assert_eq!(app.active_tab, 0, "main wraps to pin");
        apply_direction_action(&config::Action::TabPrev, &mut app, &snap);
        assert_eq!(app.active_tab, 2, "prev wraps to main");

        // Spaces: within current machine only, wrap,
        // unfold, first terminal, machine·space status,
        // leave pin tab; 1 space in machine passes even
        // when another machine has spaces.
        let mut app = App { selected: 0, focus_pane: FocusPane::Sidebar, ..Default::default() };
        app.folded_spaces.insert(SpaceId::new("local", "beta"));
        let msg = apply_direction_action(&config::Action::SpaceNext, &mut app, &snap).unwrap();
        assert_eq!(msg, "space local\u{b7}beta");
        assert_eq!(app.selected, 4, "first terminal of target space");
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(!app.folded_spaces.contains(&SpaceId::new("local", "beta")), "space unfolded");
        let msg = apply_direction_action(&config::Action::SpaceNext, &mut app, &snap).unwrap();
        assert_eq!(msg, "space local\u{b7}alpha", "wraps within machine, never box");
        let msg = apply_direction_action(&config::Action::SpacePrev, &mut app, &snap).unwrap();
        assert_eq!(msg, "space local\u{b7}beta", "prev wraps within machine");
        // Machines: hierarchy order, wrap, land first
        // space of target machine, unfold, focus pane.
        app.folded_machines.insert("box".into());
        app.folded_spaces.insert(SpaceId::new("box", "api"));
        let msg = apply_direction_action(&config::Action::MachineNext, &mut app, &snap).unwrap();
        assert_eq!(msg, "space box\u{b7}api", "first space of box");
        assert_eq!(app.selected, 2);
        assert_eq!(app.focus_pane, FocusPane::Pane);
        assert!(!app.folded_machines.contains("box"), "machine unfolded");
        assert!(!app.folded_spaces.contains(&SpaceId::new("box", "api")));
        // Space cycle now stays on box.
        let msg = apply_direction_action(&config::Action::SpaceNext, &mut app, &snap).unwrap();
        assert_eq!(msg, "space box\u{b7}web");
        let msg = apply_direction_action(&config::Action::MachineNext, &mut app, &snap).unwrap();
        assert_eq!(msg, "space local\u{b7}alpha", "machine wraps to local first space");
        let msg = apply_direction_action(&config::Action::MachinePrev, &mut app, &snap).unwrap();
        assert_eq!(msg, "space box\u{b7}api", "machine prev wraps");
        // On a pin tab, space/machine landing outside leaves it.
        let mut app = App { selected: 0, focus_pane: FocusPane::Pane, ..Default::default() };
        app.toggle_pin(&snap);
        assert!(app.tabs[app.active_tab].pin.is_some());
        apply_direction_action(&config::Action::SpaceNext, &mut app, &snap);
        assert!(app.tabs[app.active_tab].pin.is_none(), "left pin tab");
        assert_eq!(app.selected, 4);
        let one_each = hc::Snapshot {
            terminals: vec![snap.terminals[0].clone(), snap.terminals[2].clone()],
            ..snap.clone()
        };
        let mut app = App { selected: 0, focus_pane: FocusPane::Pane, ..Default::default() };
        assert!(app.enter_type(&one_each));
        assert_eq!(alt_direction_outcome(AltDir::SpaceNext, &app, &one_each), AltOutcome::PassToProgram, "1 space in machine");
        assert_eq!(alt_direction_outcome(AltDir::MachineNext, &app, &one_each), AltOutcome::Switch, "2 machines");
        let one = hc::Snapshot {
            terminals: vec![snap.terminals[0].clone()], ..snap.clone()
        };
        assert_eq!(alt_direction_outcome(AltDir::MachineNext, &app, &one), AltOutcome::PassToProgram, "1 machine");
        assert!(apply_direction_action(&config::Action::SpaceNext, &mut App::default(), &one).is_none());
        assert!(apply_direction_action(&config::Action::MachineNext, &mut App::default(), &one).is_none());

        // Blocked action (Ctrl+j / remap): next/prev wrap,
        // leave pin, focus pane; nobody blocked = None.
        let mut app = App { selected: 0, focus_pane: FocusPane::Sidebar, ..Default::default() };
        let msg = apply_direction_action(&config::Action::BlockedNext, &mut app, &snap).unwrap();
        assert_eq!(app.selected, 1);
        assert!(msg.contains("needs you"), "{msg}");
        assert_eq!(app.focus_pane, FocusPane::Pane);
        apply_direction_action(&config::Action::BlockedNext, &mut app, &snap);
        assert_eq!(app.selected, 3);
        apply_direction_action(&config::Action::BlockedNext, &mut app, &snap);
        assert_eq!(app.selected, 1, "wraps");
        apply_direction_action(&config::Action::BlockedPrev, &mut app, &snap);
        assert_eq!(app.selected, 3, "prev wraps");
        let calm = hc::Snapshot {
            terminals: snap.terminals.iter().map(|t| {
                let mut t = t.clone();
                t.status = Some("idle".into());
                t
            }).collect(),
            ..snap.clone()
        };
        // Pass-through hint names chord + reason, never
        // silent (refs #452 follow-up).
        let key = |code, mods| crossterm::event::KeyEvent::new(code, mods);
        assert_eq!(
            alt_pass_hint(AltDir::SpaceNext, &key(KeyCode::Down, KeyModifiers::ALT | KeyModifiers::SHIFT), &app, &one),
            "Alt+Shift+\u{2193} \u{2192} program (1 space)"
        );
        assert_eq!(
            alt_pass_hint(AltDir::MachineNext, &key(KeyCode::Right, KeyModifiers::ALT | KeyModifiers::SHIFT), &app, &one),
            "Alt+Shift+\u{2192} \u{2192} program (1 machine)"
        );
        assert_eq!(alt_pass_reason(AltDir::TabNext, &app, &snap), "1 tab");
        let mut off = App { stack: false, ..Default::default() };
        assert_eq!(alt_pass_reason(AltDir::StackNext, &off, &snap), "no focused stack");
        off.stack = true;
        off.zoom = Some(FocusPane::Pane);
        assert_eq!(alt_pass_reason(AltDir::StackNext, &off, &snap), "zoomed");
        assert!(apply_direction_action(&config::Action::BlockedNext, &mut app, &calm).is_none());
    }

    #[test]
    fn alt_direction_config_help_strip_452() {
        // Action names both spellings.
        for (cmd, action) in [
            ("stack.next", config::Action::StackNext),
            ("stack_prev", config::Action::StackPrev),
            ("blocked.next", config::Action::BlockedNext),
            ("blocked_prev", config::Action::BlockedPrev),
            ("machine.next", config::Action::MachineNext),
            ("machine_prev", config::Action::MachinePrev),
            ("space.next", config::Action::SpaceNext),
        ] {
            assert_eq!(config::action_for_command(cmd), action, "{cmd}");
        }
        assert_eq!(config::Action::StackNext.name(), "stack_next");
        assert_eq!(config::Action::BlockedPrev.name(), "blocked_prev");
        assert_eq!(config::Action::MachineNext.name(), "machine_next");
        // Chord parsing for defaults.
        for spec in ["alt-down", "alt-shift-down", "alt-shift-right", "ctrl-j"] {
            assert!(config::parse_chord(spec).is_ok(), "{spec}");
        }
        let snap = hc::demo_snapshot("demo");
        let cfg = config::Config::default();
        // Strip: Ctrl+j default hint fits 60 cols.
        let strip = needs_you_strip(&snap, &cfg).expect("blocked strip");
        assert!(strip.contains("Ctrl+j next \u{b7} click"), "{strip}");
        assert!(!strip.contains("Alt+Shift"), "{strip}");
        assert!(display_width(&strip) <= 60, "{} cols: {strip}", display_width(&strip));
        // Ctrl+j disabled in keys.json: not claimed.
        let mut cfg_off = cfg.clone();
        cfg_off.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Global,
            chord: config::parse_chord("ctrl-j").unwrap(),
            action: config::Action::Disabled,
            raw: String::new(),
        });
        cfg_off.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Global,
            chord: config::parse_chord("alt-shift-down").unwrap(),
            action: config::Action::Disabled,
            raw: String::new(),
        });
        let strip = needs_you_strip(&snap, &cfg_off).unwrap();
        assert!(!strip.contains("Ctrl+j"), "{strip}");
        assert!(strip.contains("click next"), "{strip}");
        // User chord for blocked.next is named too.
        let mut cfg_remap = cfg.clone();
        cfg_remap.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Global,
            chord: config::parse_chord("ctrl-alt-down").unwrap(),
            action: config::Action::BlockedNext,
            raw: String::new(),
        });
        let strip = needs_you_strip(&snap, &cfg_remap).unwrap();
        assert!(strip.contains("Ctrl+j"), "{strip}");
        assert!(strip.contains("click"), "{strip}");
        // Help names all layers; disabled default replaced.
        let help = help_lines(&cfg, &Default::default()).join("\n");
        for needle in ["Alt+Down/Up", "Alt+Right/Left", "Alt+Shift+Down/Up", "Alt+Shift+Right/Left", "Ctrl+j"] {
            assert!(help.contains(needle), "help missing {needle}:\n{help}");
        }
        let help_off = help_lines(&cfg_off, &Default::default()).join("\n");
        assert!(help_off.contains("disabled"), "{help_off}");
        // Which-key never claims Alt defaults; a direction
        // action remapped to a prefix chord shows its key.
        let entries = which_key_entries(&cfg, &Default::default());
        assert!(!entries.iter().any(|r| r[0].contains("Alt")), "{entries:?}");
        let mut cfg_prefix = cfg.clone();
        cfg_prefix.key_bindings.push(config::KeyBinding {
            scope: config::KeyScope::Prefix,
            chord: config::parse_chord("prefix+j").unwrap(),
            action: config::Action::BlockedNext,
            raw: String::new(),
        });
        let entries = which_key_entries(&cfg_prefix, &Default::default());
        assert!(
            entries.iter().any(|r| r[0] == "j" && r[1] == "blocked_next"),
            "{entries:?}"
        );
        // --check effective table lists Alt core + shadow.
        let table = cfg.effective_key_table(&Default::default(), &[]);
        assert!(table.contains("alt-down -> stack_next (core)"), "{table}");
        assert!(table.contains("alt-shift-down -> space_next (core)"), "{table}");
        assert!(table.contains("alt-shift-right -> machine_next (core)"), "{table}");
        assert!(!table.contains("pagedown"), "{table}");
        let table_off = cfg_off.effective_key_table(&Default::default(), &[]);
        assert!(table_off.contains("alt-shift-down -> disabled (user"), "{table_off}");
        // Frames at 60/80/100: strip hint whole, no line
        // overflows; help overlay renders at each width.
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-alt452-test-{}.js",
            std::process::id()
        ));
        std::fs::write(
            &mod_path,
            r#"export default {"type":"text","text":"hi"};"#,
        )
        .unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        for width in [60u16, 80, 100] {
            for help in [false, true] {
                let mut app = App::default();
                if help {
                    app.help = Some(help_lines(&cfg, &Default::default()));
                }
                let layout = LayoutState::from_cfg(&cfg);
                let mut term =
                    Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();
                let mut hitboxes = Vec::new();
                term.draw(|f| {
                    let _ = draw(f, &snap, &watcher, &mut hitboxes, None, &app, "events: demo", &cfg, None, &layout, &mut overlay::OverlayStack::default(), None, &mod_graphics::FrameImages::default(), ratatui_shell::FALLBACK_CELL_PX);
                })
                .unwrap();
                let buf = term.backend().buffer();
                let lines: Vec<String> = (0..buf.area.height)
                    .map(|y| {
                        (0..buf.area.width)
                            .map(|x| buf[(x, y)].symbol())
                            .collect::<String>()
                    })
                    .collect();
                for line in &lines {
                    assert!(
                        display_width(line.trim_end()) <= width as usize,
                        "{width} overflow: {line:?}"
                    );
                }
                if !help {
                    assert!(
                        lines.iter().any(|l| l.contains("Ctrl+j next")),
                        "{width} strip hint whole:\n{}",
                        lines.join("\n")
                    );
                }
            }
        }
    }


    #[test]
    fn tab_bar_overflow_menu_hover_646() {
        // F12 (refs #646): windowing shows +N, the menu
        // lists every tab, hover names the full tab,
        // close x only in reserved cells, the merged
        // suffix reserves its cells, and the active tab
        // never vanishes at 40/60/80/100.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.tabs = (1..=12)
            .map(|n| TabState::new(&format!("tab{n:02}")))
            .collect();
        app.tabs.push(TabState::new("main"));
        app.active_tab = 10; // number 11, past Alt+9
        app.focus_pane = FocusPane::Pane;
        for width in [40u16, 60, 80, 100] {
            let frame = ratatui::layout::Rect::new(0, 0, width, 24);
            let geo = pane_geometry(frame, &cfg, &layout);
            let cluster = merged_cluster_x(&geo, &cfg, &app, &snap);
            let bar = tab_bar_layout(
                width, &app, tab_bar_right_len(&snap, &cfg),
                Some(&snap), cluster, true, cfg.icons, 0,
            );
            assert!(
                bar.regions.iter().any(|(_, _, i)| *i == app.active_tab),
                "{width} active tab visible: {bar:?}"
            );
            let mut sorted = bar.regions.clone();
            sorted.sort();
            assert!(
                sorted.windows(2).all(|w| w[0].1 <= w[1].0),
                "{width} regions never overlap: {bar:?}"
            );
            assert!(
                bar.regions.iter().all(|(x0, x1, _)| x0 < x1 && *x1 <= width),
                "{width} regions inside bar: {bar:?}"
            );
            let (mx0, mx1, hidden) = bar.overflow
                .unwrap_or_else(|| panic!("{width} +N marker: {bar:?}"));
            assert_eq!(hidden, bar.hidden.len(), "{width} +N honest");
            assert!(
                bar.regions.iter().all(|(x0, x1, _)| mx1 <= *x0 || mx0 >= *x1),
                "{width} marker on no tab: {bar:?}"
            );
            let shown_left = bar.regions.iter()
                .filter(|(_, _, i)| !is_main_tab(&app, *i)).count();
            assert_eq!(shown_left + hidden, 12, "{width} every tab accounted");
            // Hover parity + marker target at chrome widths.
            let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
            for (_, _, i) in &bar.regions {
                let hover = targets.iter()
                    .find(|t| t.kind == ChromeKind::PinTab(*i))
                    .unwrap_or_else(|| panic!("{width} hover tab {i}"));
                assert_eq!(hover.label, tab_full_name(&app, *i, Some(&snap)));
            }
            let marker = targets.iter()
                .find(|t| t.kind == ChromeKind::TabOverflow)
                .unwrap_or_else(|| panic!("{width} marker target"));
            assert_eq!((marker.x, marker.x + marker.w), (mx0, mx1));
            assert!(marker.hint.contains("menu"), "{marker:?}");
            // Active past 9: hint never promises Alt+11.
            let active_hover = targets.iter()
                .find(|t| t.kind == ChromeKind::PinTab(app.active_tab)).unwrap();
            assert!(!active_hover.hint.contains("11"), "{active_hover:?}");
        }
        // Menu rows: every tab, past-9 reachable, active marked.
        let items = menu_items(&cfg, &app, &snap, &layout);
        let tab_rows: Vec<_> = items.iter()
            .filter(|(_, _, k, _)| matches!(k, ChromeKind::PinTab(_)))
            .collect();
        assert_eq!(tab_rows.len(), 13, "every tab a menu row");
        let past9 = items.iter()
            .find(|(_, _, k, _)| *k == ChromeKind::PinTab(10)).unwrap();
        assert!(past9.0.contains("tab11") && past9.0.contains("(active)"), "{past9:?}");
        assert!(past9.1.contains("active"), "{past9:?}");
        let eleven = items.iter()
            .find(|(_, _, k, _)| *k == ChromeKind::PinTab(11)).unwrap();
        assert!(eleven.1.contains("past 9"), "{eleven:?}");
        // Menu windows to the selection on short terminals.
        assert_eq!(menu_window_start(0, 40, 10), 0);
        assert_eq!(menu_window_start(39, 40, 10), 30);
        assert_eq!(menu_window_start(15, 40, 10), 6);
        assert_eq!(menu_window_start(3, 5, 10), 0);

        // Folded flagged `10b·4p`: no close x stamping
        // over it, hover names bronco·4p.
        let mut app = App::default();
        app.tabs = (0..9)
            .map(|n| TabState::new(&format!("{}", (b'a' + n) as char)))
            .collect();
        let mut flagged = TabState::new("bronco");
        flagged.flagged = true;
        let mut tree = PaneTree::leaf("t1");
        tree.split("t1", SplitDir::Vertical, "t2");
        tree.split("t2", SplitDir::Vertical, "t3");
        tree.split("t3", SplitDir::Horizontal, "t4");
        flagged.split = Some(tree);
        app.tabs.push(flagged);
        app.tabs.push(TabState::new("main"));
        app.active_tab = 10;
        let labels = tab_labels_snap(&app, Some(&snap), cfg.icons);
        assert_eq!(labels[9], "10b\u{b7}4p", "{labels:?}");
        let frame = ratatui::layout::Rect::new(0, 0, 140, 24);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        assert!(
            !targets.iter().any(|t| t.kind == ChromeKind::CloseTab(9)),
            "folded flagged gets no corrupting x"
        );
        let hover = targets.iter()
            .find(|t| t.kind == ChromeKind::PinTab(9)).unwrap();
        assert_eq!(hover.label, "bronco\u{b7}4p");
        assert!(hover.hint.contains("menu"), "past 9 hint: {hover:?}");

        // Capped active flagged label: no x over the
        // ellipsized name, hover still full.
        app.active_tab = 9;
        app.tabs[9].name = "bronco-very-long-layout-name".into();
        let frame = ratatui::layout::Rect::new(0, 0, 60, 24);
        let geo = pane_geometry(frame, &cfg, &layout);
        let bar = tab_bar_layout(
            60, &app, tab_bar_right_len(&snap, &cfg), Some(&snap),
            merged_cluster_x(&geo, &cfg, &app, &snap), true, cfg.icons, 0,
        );
        assert!(bar.regions.iter().any(|(_, _, i)| *i == 9), "{bar:?}");
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        let hover = targets.iter()
            .find(|t| t.kind == ChromeKind::PinTab(9))
            .unwrap_or_else(|| panic!("capped active hover: {targets:?}"));
        assert!(hover.label.contains("bronco-very-long-layout-name"), "{hover:?}");
        if let Some(close) = targets.iter()
            .find(|t| t.kind == ChromeKind::CloseTab(9))
        {
            // Only ever in the reserved space before ╮.
            let (x0, x1, _) = bar.regions.iter()
                .find(|(_, _, i)| *i == 9).unwrap();
            assert_eq!(close.x, x1 - 2);
            assert!(x1 - x0 >= 6);
        }

        // Dead pin + dead plain tab hover unavailable.
        let mut app = App::default();
        let mut dead_pin = TabState::pinned(config::PinnedTab {
            machine: "local".into(), space: "alpha".into(),
            address: "t99".into(), name: "ghost".into(),
        });
        dead_pin.name = "local\u{b7}ghost".into();
        let mut dead_plain = TabState::new("gone");
        dead_plain.selected_address = Some("t98".into());
        app.tabs = vec![dead_pin, dead_plain, TabState::new("main")];
        app.active_tab = 2;
        assert!(tab_full_name(&app, 0, Some(&snap)).contains("unavailable"));
        assert!(tab_full_name(&app, 1, Some(&snap)).contains("unavailable"));
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        for i in [0usize, 1] {
            let hover = targets.iter()
                .find(|t| t.kind == ChromeKind::PinTab(i))
                .unwrap_or_else(|| panic!("dead tab {i} hover"));
            assert!(hover.label.contains("unavailable"), "{hover:?}");
        }

        // Merged suffix reserves cells: no tab region or
        // hover covers them, drawn suffix sits inside.
        let mut app = App::default();
        app.tabs = (1..=8)
            .map(|n| TabState::new(&format!("tab{n:02}")))
            .collect();
        app.tabs.push(TabState::new("main"));
        app.active_tab = 8;
        app.focus_pane = FocusPane::Pane;
        app.attach_scrollback = 12;
        let frame = ratatui::layout::Rect::new(0, 0, 100, 24);
        let geo = pane_geometry(frame, &cfg, &layout);
        let cluster = merged_cluster_x(&geo, &cfg, &app, &snap);
        assert!(cluster.is_some(), "merged row at 100");
        let suffix_w = tab_suffix_w(&app, &snap, cfg.icons, cluster);
        assert!(suffix_w >= 3, "scrollback suffix width {suffix_w}");
        let bar = tab_bar_layout(
            100, &app, tab_bar_right_len(&snap, &cfg), Some(&snap),
            cluster, true, cfg.icons, suffix_w,
        );
        let (sx0, sx1) = bar.suffix.expect("suffix reserved");
        assert!(
            bar.regions.iter().all(|(x0, x1, _)| sx1 <= *x0 || sx0 >= *x1),
            "suffix on no tab: {bar:?}"
        );
        if let Some((mx0, mx1, _)) = bar.overflow {
            assert!(mx1 <= sx0 || mx0 >= sx1, "marker clear of suffix: {bar:?}");
        }
        let targets = chrome_targets(frame, &cfg, &app, &snap, &layout);
        assert!(
            !targets.iter().any(|t| {
                t.y == 0
                    && matches!(t.kind, ChromeKind::PinTab(_))
                    && t.x < sx1 && sx0 < t.x + t.w
            }),
            "no tab hover under suffix"
        );
        // Drawn bar agrees: +N at the marker, suffix in
        // its reserved cells.
        let mut term = Terminal::new(
            ratatui::backend::TestBackend::new(100, 24)).unwrap();
        let suffix = merged_suffix_text(&app, &snap, cfg.icons)
            .map(|text| (text, Style::default()));
        term.draw(|f| {
            draw_tab_bar(
                f, ratatui::layout::Rect::new(0, 0, 100, 1),
                &snap, &cfg, &app, &layout, &geo, suffix,
            );
        }).unwrap();
        let buf = term.backend().buffer().clone();
        let top: String = (0..100).map(|x| buf[(x, 0)].symbol()).collect();
        assert!(top.contains("\u{2191}12"), "suffix drawn: {top:?}");
        if let Some((mx0, _, hidden)) = bar.overflow {
            let marker = format!("+{hidden}");
            let drawn: String = (mx0..mx0 + marker.len() as u16)
                .map(|x| buf[(x, 0)].symbol()).collect();
            assert_eq!(drawn, marker, "marker drawn at layout x: {top:?}");
        }
    }

    #[test]
    fn split_divider_resize_300() {
        // Slice 1: drag internal divider, neighbours only,
        // totals preserved, 8x4 clamp, nested other axis
        // untouched, at 60/80/100 cols.
        for w in [60u16, 80, 100] {
            let area = ratatui::layout::Rect::new(0, 0, w, 24);
            let mut tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
            let before = tree.rects(area, true);
            let hit = split_divider_hit(&tree, area, true, before[0].1.width - 1, 10)
                .expect("divider on shared border");
            // 1-cell tolerance either side, none at 2 cells.
            assert!(split_divider_hit(&tree, area, true, hit.line - 1, 10).is_some());
            assert!(split_divider_hit(&tree, area, true, hit.line + 1, 10).is_some());
            assert!(split_divider_hit(&tree, area, true, hit.line + 2, 10).is_none());
            let mut drag = tree.start_split_resize(hit.clone(), true, hit.line).unwrap();
            let (a, b) = tree.apply_split_resize(&mut drag, hit.line + 10).unwrap();
            assert!(!drag.clamped);
            assert_eq!(a, before[0].1.width + 10, "{w} cols left grows by drag");
            assert_eq!(b, before[1].1.width - 10, "{w} cols right shrinks");
            let after = tree.rects(area, true);
            assert_eq!(after[0].1.width + after[1].1.width, w + 1, "bordered total");
            assert!((after[0].1.width as i32 - a as i32).abs() <= 1, "rect follows weights");
            // Weights persist through tree JSON (layout_tabs).
            let restored = PaneTree::from_json(&tree.to_json()).unwrap();
            assert_eq!(restored.rects(area, true), after, "weights survive restart shape");
            // Clamp: drag far left never below 8 wide.
            let hit2 = split_divider_hit(&tree, area, true, after[0].1.width - 1, 10).unwrap();
            let mut drag2 = tree.start_split_resize(hit2, true, after[0].1.width - 1).unwrap();
            let (a2, _) = tree.apply_split_resize(&mut drag2, 0).unwrap();
            assert!(drag2.clamped, "clamp named");
            assert_eq!(a2, MIN_PANE_WIDTH);
            assert!(tree.rects(area, true).iter().all(|(_, r)| r.width >= MIN_PANE_WIDTH));
        }
        // Nested: Row[t1, Column[t2,t3]] — dragging the
        // column divider changes t2/t3 heights only; the
        // row weights and t1 rect are untouched.
        let area = ratatui::layout::Rect::new(0, 0, 100, 30);
        let mut tree = PaneTree::pair("t1", SplitDir::Vertical, "t2");
        assert!(tree.split("t2", SplitDir::Horizontal, "t3"));
        let before = tree.rects(area, true);
        let col_hit = tree.dividers(area, true).into_iter()
            .find(|d| !d.row).expect("column divider");
        let mut drag = tree.start_split_resize(col_hit.clone(), true, col_hit.line).unwrap();
        let (a, b) = tree.apply_split_resize(&mut drag, col_hit.line + 5).unwrap();
        assert_eq!(a, before[1].1.height + 5);
        assert_eq!(b, before[2].1.height - 5);
        let after = tree.rects(area, true);
        assert_eq!(after[0].1, before[0].1, "other-axis neighbour untouched");
        assert_eq!(after[1].1.width, before[1].1.width);
        // Column clamp at 4 high.
        let hit2 = tree.dividers(area, true).into_iter().find(|d| !d.row).unwrap();
        let mut drag2 = tree.start_split_resize(hit2.clone(), true, hit2.line).unwrap();
        let (_, b2) = tree.apply_split_resize(&mut drag2, 29).unwrap();
        assert!(drag2.clamped);
        assert_eq!(b2, MIN_PANE_HEIGHT);
        // Three siblings: pair total preserved, third
        // weight exact-unchanged.
        let mut tree = PaneTree::Row(vec![
            (0.25, PaneTree::leaf("t1")),
            (0.25, PaneTree::leaf("t2")),
            (0.5, PaneTree::leaf("t3")),
        ]);
        let hit = tree.dividers(area, true).into_iter().next().unwrap();
        let mut drag = tree.start_split_resize(hit.clone(), true, hit.line).unwrap();
        tree.apply_split_resize(&mut drag, hit.line + 8).unwrap();
        if let PaneTree::Row(children) = &tree {
            assert_eq!(children[2].0, 0.5, "non-neighbour weight untouched");
            assert!((children[0].0 + children[1].0 - 0.5).abs() < 1e-6, "pair total");
        } else { panic!("row"); }
        let rects = tree.rects(area, true);
        assert_eq!(rects.iter().map(|(_, r)| r.width).sum::<u16>(), 102, "total preserved");
    }

    #[test]
    fn split_divider_hover_hint_300() {
        // Hover: vivid divider + status drag hint; stack
        // view has no divider and hints resize in split.
        let snap = hc::demo_snapshot("test");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let geo = pane_geometry(ratatui::layout::Rect::new(0, 0, 100, 30), &cfg, &layout);
        let output = geo.output.unwrap();
        let mut app = App { selected: 0, focus_pane: FocusPane::Pane, ..App::default() };
        app.split = Some(PaneTree::pair(
            &snap.terminals[0].address.clone(),
            SplitDir::Vertical,
            &snap.terminals[1].address.clone(),
        ));
        app.stack = false;
        let rects = app.split.as_ref().unwrap().rects(output, true);
        let line = rects[0].1.x + rects[0].1.width - 1;
        let hit = divider_at(&app, &snap, &geo, &cfg, line, output.y + 5)
            .expect("split view divider");
        app.hover_divider = Some(hit);
        let mod_path = std::env::temp_dir().join(format!(
            "herdr-rtui-300-test-{}.js", std::process::id()));
        std::fs::write(&mod_path, r#"export default {"type":"text","text":"hi"};"#).unwrap();
        let watcher = ModWatcher::new_with(mod_path, HerdrData::default()).unwrap();
        let render = |app: &App| {
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(100, 30)).unwrap();
            let mut hitboxes = Vec::new();
            term.draw(|f| { let _ = draw(f, &snap, &watcher, &mut hitboxes, None, app,
                "events: demo", &cfg, None, &layout,
                &mut overlay::OverlayStack::default(), None,
                &mod_graphics::FrameImages::default(),
                ratatui_shell::FALLBACK_CELL_PX); }).unwrap();
            term.backend().buffer().clone()
        };
        let buf = render(&app);
        let text = (0..buf.area.height).map(|y| (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>().join("\n");
        assert!(text.contains("drag divider to resize"), "status hint:\n{text}");
        assert_eq!(buf[(line, output.y + 5)].symbol(), "\u{2503}", "vivid heavy divider");
        // Stack view: no divider grab, hint names split.
        app.stack = true;
        app.hover_divider = None;
        assert!(divider_at(&app, &snap, &geo, &cfg, line, output.y + 5).is_none(),
            "stack view divider not grabbable");
        let buf = render(&app);
        let text = (0..buf.area.height).map(|y| (0..buf.area.width)
            .map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>().join("\n");
        assert!(text.contains("Unstack"), "stack hint:\n{text}");
    }

    #[test]
    fn context_target_detection_780() {
        // Right-click target = thing under pointer
        // (refs #780): sidebar terminal row is that
        // pane (identity = address), space row is that
        // space, tab label is that tab, mod dock is the
        // mod, pane body is that pane, status/empty is
        // the general menu.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.selected = 0;
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let geo = pane_geometry(frame, &cfg, &layout);
        let at = |app: &App, layout: &LayoutState, x: u16, y: u16| {
            context_target_at(frame, &cfg, app, &snap, layout, x, y)
        };
        // Sidebar rows: find terminal t2 + first space.
        let rows = windowed_sidebar_rows(&snap, &app, sidebar_inner_height(&geo, &app));
        let row_y = |want: &SidebarRow| {
            geo.sidebar.y
                + sidebar_title_rows(&app)
                + rows.iter().position(|r| r == want).unwrap() as u16
        };
        assert_eq!(
            at(&app, &layout, geo.sidebar.x + 4, row_y(&SidebarRow::Terminal(1))),
            ContextTarget::Pane("t2".into())
        );
        match at(&app, &layout, geo.sidebar.x + 6, row_y(&SidebarRow::Space(0))) {
            ContextTarget::Space(id) => assert_eq!(id.label(), "herdr-rtui"),
            other => panic!("space row target: {other:?}"),
        }
        // Tab label cell (chrome target names it). A
        // second tab: the main region's t-id cells are
        // the pane identity (refs #627), not the tab.
        app.tabs.push(TabState::new("shell"));
        let tab = chrome_targets(frame, &cfg, &app, &snap, &layout)
            .into_iter()
            .find(|t| t.kind == ChromeKind::PinTab(1))
            .expect("second tab target");
        assert_eq!(at(&app, &layout, tab.x + 1, tab.y), ContextTarget::Tab(1));
        // Pane body = selected pane; status bar = general.
        let output = geo.output.unwrap();
        assert_eq!(
            at(&app, &layout, output.x + 5, output.y + 5),
            ContextTarget::Pane("t1".into())
        );
        assert_eq!(
            at(&app, &layout, 5, geo.status_bar.y),
            ContextTarget::General
        );
        // Mod dock.
        let dock = LayoutState {
            sidebar_width: 22,
            mod_dock: ModDock::Right,
            mod_size: 30,
            mod_name: Some("clock".into()),
        };
        let geo2 = pane_geometry(frame, &cfg, &dock);
        assert_eq!(
            at(&app, &dock, geo2.main.x + 3, geo2.main.y + 3),
            ContextTarget::Mod
        );
    }

    #[test]
    fn context_items_rows_780() {
        // Rows per target (refs #780), acting on the
        // clicked thing, disabled rows dim with the
        // honest reason, quit never in a context menu.
        let mut snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.selected = 0;
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        app.tabs.push(TabState::new("shell"));
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let labels = |items: &[(String, String, ChromeKind, bool)]| {
            items.iter().map(|(l, _, _, _)| l.clone()).collect::<Vec<_>>()
        };
        // Pane t2 while t1 is selected: kinds carry t2.
        let items = context_items(
            frame, &cfg, &app, &snap, &layout,
            &ContextTarget::Pane("t2".into()),
        );
        assert_eq!(
            labels(&items),
            vec![
                "TYPE in pane", "split beside", "split below",
                "new stacked pane", "maximize pane", "Stack all",
                "copy pane id", "share pane", "close pane",
            ]
        );
        assert_eq!(items[0].2, ChromeKind::TypePane(1));
        assert_eq!(items[1].2, ChromeKind::SplitBeside(1));
        assert_eq!(items[8].2, ChromeKind::ClosePane(1));
        assert_eq!(items[8].1, "kills everywhere");
        assert!(items[8].3, "close enabled in split");
        // Demo = no live hc: share disabled, reason named.
        assert!(!items[7].3);
        assert_eq!(items[7].1, "needs live hc");
        // Unavailable pane: TYPE/split/share disabled
        // with reason, close removes the slot.
        snap.terminals[1].status = Some("unavailable".into());
        let items = context_items(
            frame, &cfg, &app, &snap, &layout,
            &ContextTarget::Pane("t2".into()),
        );
        for i in [0usize, 1, 2, 3, 7] {
            assert!(!items[i].3, "row {i} disabled: {:?}", items[i]);
            assert_eq!(items[i].1, "pane unavailable", "row {i}");
        }
        assert!(items[8].3);
        assert_eq!(items[8].1, "removes unavailable slot");
        snap.terminals[1].status = Some("blocked".into());
        // Gone pane: every row disabled, named gone.
        let items = context_items(
            frame, &cfg, &app, &snap, &layout,
            &ContextTarget::Pane("t99".into()),
        );
        assert!(items.iter().all(|(_, hint, _, enabled)| {
            !enabled && hint == "pane gone"
        }), "{items:?}");
        // Tab rows: clicked tab, main stays.
        let items = context_items(
            frame, &cfg, &app, &snap, &layout, &ContextTarget::Tab(1),
        );
        assert_eq!(
            labels(&items),
            vec!["switch to tab", "pin pane as tab", "remove tab only", "close tab", "new tab"]
        );
        assert_eq!(items[2].2, ChromeKind::RemoveTabOnlyAt(1));
        assert_eq!(items[3].2, ChromeKind::CloseTab(1));
        assert!(items.iter().all(|(_, _, _, enabled)| *enabled), "{items:?}");
        let items = context_items(
            frame, &cfg, &app, &snap, &layout, &ContextTarget::Tab(0),
        );
        assert!(!items[2].3 && !items[3].3, "main remove/close disabled");
        assert_eq!(items[2].1, "main tab stays");
        assert_eq!(items[3].1, "main tab stays");
        // Space rows: legacy demo space has no dir to
        // bookmark; open/stack/rename live.
        let space_id = app.spaces(&snap)[0].id.clone();
        let items = context_items(
            frame, &cfg, &app, &snap, &layout,
            &ContextTarget::Space(space_id),
        );
        assert_eq!(
            labels(&items),
            vec!["open space", "stack view", "rename space", "bookmark space"]
        );
        assert!(items[0].3 && items[1].3 && items[2].3, "{items:?}");
        assert!(!items[3].3);
        assert_eq!(items[3].1, "legacy space has no dir");
        // Mod rows; close disabled with no mod shown.
        let items = context_items(
            frame, &cfg, &app, &snap, &layout, &ContextTarget::Mod,
        );
        assert_eq!(labels(&items), vec!["close mod", "mod picker"]);
        assert!(!items[0].3);
        assert_eq!(items[0].1, "no mod shown");
        assert!(items[1].3);
        // General = menu minus quit.
        let items = context_items(
            frame, &cfg, &app, &snap, &layout, &ContextTarget::General,
        );
        assert!(!items.iter().any(|(_, _, kind, _)| *kind == ChromeKind::Quit));
        assert!(items.iter().any(|(l, _, _, _)| l == "new tab"));
    }

    #[test]
    fn context_rect_edge_clamp_780() {
        // Anchored at pointer, edge flip/clamp, no
        // overflow at 60/80/100, short-terminal
        // windowing like the menu (refs #780).
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let app = App::default();
        for width in [60u16, 80, 100] {
            for height in [10u16, 24, 30] {
                let frame = ratatui::layout::Rect::new(0, 0, width, height);
                for target in [
                    ContextTarget::Pane("t1".into()),
                    ContextTarget::General,
                ] {
                    let items =
                        context_items(frame, &cfg, &app, &snap, &layout, &target);
                    for (ax, ay) in [
                        (0, 0),
                        (width - 1, 0),
                        (0, height - 1),
                        (width - 1, height - 1),
                        (width / 2, height / 2),
                    ] {
                        let rect = context_rect(frame, ax, ay, &items);
                        assert!(
                            rect.x + rect.width <= width
                                && rect.y + rect.height <= height,
                            "{width}x{height} anchor {ax},{ay} rect {rect:?}"
                        );
                        assert!(rect.width >= 16 && rect.height >= 3);
                    }
                }
            }
        }
        // Short terminal: general menu windows, the
        // selected last row stays on screen.
        let frame = ratatui::layout::Rect::new(0, 0, 80, 10);
        let items = context_items(
            frame, &cfg, &app, &snap, &layout, &ContextTarget::General,
        );
        let rect = context_rect(frame, 40, 5, &items);
        let visible = rect.height.saturating_sub(2) as usize;
        let start = menu_window_start(items.len() - 1, items.len(), visible);
        assert!(start + visible >= items.len());
    }

    #[test]
    fn context_open_cancel_no_change_780() {
        // Opening/cancelling changes nothing (refs
        // #780): target detection + row building are
        // pure, and the open state itself carries only
        // target/anchor/selection-row.
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        let mut app = App::default();
        app.selected = 0;
        app.focus_pane = FocusPane::Pane;
        app.split = Some(PaneTree::pair("t1", SplitDir::Vertical, "t2"));
        app.set_pane_mode("t1", InputMode::Type);
        let before = (
            app.selected,
            app.active_tab,
            app.focus_pane,
            app.mode(&snap),
            app.split.clone(),
            app.stack,
            app.zoom,
        );
        let frame = ratatui::layout::Rect::new(0, 0, 100, 30);
        let geo = pane_geometry(frame, &cfg, &layout);
        let target = context_target_at(
            frame, &cfg, &app, &snap, &layout,
            geo.sidebar.x + 4, geo.sidebar.y + 2,
        );
        let items = context_items(frame, &cfg, &app, &snap, &layout, &target);
        let _ = context_rect(frame, 10, 10, &items);
        app.context_menu = Some(ContextMenu {
            target,
            x: 10,
            y: 10,
            sel: 0,
        });
        app.context_menu = None;
        let after = (
            app.selected,
            app.active_tab,
            app.focus_pane,
            app.mode(&snap),
            app.split.clone(),
            app.stack,
            app.zoom,
        );
        assert_eq!(before, after);
    }

    #[test]
    fn context_draw_frame_780() {
        // Exact-frame render (refs #780): menu title +
        // rows drawn inside the frame at 60/80/100 and
        // on a short terminal, anchored near the
        // bottom-right corner (edge flip/clamp).
        let snap = hc::demo_snapshot("demo data (--demo)");
        let cfg = config::Config::default();
        let layout = LayoutState::from_cfg(&cfg);
        for (width, height) in [(60u16, 24u16), (80, 24), (100, 30), (80, 10)] {
            let mut app = App::default();
            app.context_menu = Some(ContextMenu {
                target: ContextTarget::Pane("t2".into()),
                x: width - 1,
                y: height - 1,
                sel: 0,
            });
            let mut term = Terminal::new(
                ratatui::backend::TestBackend::new(width, height),
            )
            .unwrap();
            term.draw(|f| {
                crate::draw::draw_context_menu(f, &cfg, &app, &snap, &layout)
            })
            .unwrap();
            let buf = term.backend().buffer().clone();
            let text = (0..buf.area.height)
                .map(|y| {
                    (0..buf.area.width)
                        .map(|x| buf[(x, y)].symbol())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("\n");
            assert!(text.contains("t2"), "{width}x{height} title:\n{text}");
            assert!(
                text.contains("TYPE in pane"),
                "{width}x{height} rows:\n{text}"
            );
            // No row overflows the frame width.
            for line in text.lines() {
                assert!(line.chars().count() <= width as usize);
            }
        }
    }

    #[test]
    fn desktop_menu_reason_untruncated_849() {
        // Refs #849 reopen: menu row must show the short
        // named reason whole at 60/80/100 cols (fixed
        // 36-wide menu ellipsized it to `daem\u{2026}`).
        let cfg = config::Config::default();
        let snap = hc::demo_snapshot("demo");
        let layout = LayoutState::from_cfg(&cfg);
        for short in [
            "off by Stop",
            "present failed",
            "switch-on timed out",
            "no desktop feature",
            "off by --no-desktop",
            "remembered off",
            "no visible surface",
        ] {
            let mut app = App::default();
            app.desktop_on = Some(false);
            app.desktop_switchable = Some(true);
            app.desktop_reason =
                Some(format!("desktop HUD unavailable: {short} (full)"));
            app.desktop_reason_short = Some(short.into());
            let items = menu_items(&cfg, &app, &snap, &layout);
            let (label, hint, _kind, enabled) = items
                .iter()
                .find(|(_, _, k, _)| *k == ChromeKind::DesktopSwitch)
                .expect("desktop switch row");
            assert!(*enabled);
            assert_eq!(hint, short, "row hint is the short reason");
            assert!(!hint.contains('\u{2026}'));
            for width in [60u16, 80, 100] {
                let rect = menu_rect(
                    ratatui::layout::Rect::new(0, 0, width, 24),
                    items.len(),
                );
                let inner = rect.width.saturating_sub(2) as usize;
                // Draw row: ` {glyph} {label}` + pad +
                // `{hint} `, glyph empty for this row.
                let left = format!("  {label}");
                assert!(
                    display_width(&left) + 1 + display_width(hint) + 1
                        <= inner,
                    "{width} cols: {left:?} + {hint:?} exceeds menu inner {inner}"
                );
            }
        }
    }
