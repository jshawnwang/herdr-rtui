//! Headless vendored herdr-shell proof (refs #193).
//!
//! Honest scope: leaf subset + semantic spec/snapshot + headless
//! QuickJS runtime seam (refs #193 PR2). A real mod
//! (mods/example-counter) loads, renders into SpecArena, and
//! click dispatch re-renders through cx.notify(). Engine/
//! materialize/typings/component registry remain GPUI-coupled
//! upstream and cfg'd out; unknown APIs error, never no-op.
//! Not yet hr's ratatui-shell runtime integration.//!
//! Principle: Honesty.
//! Class: give-upstream.
//! Boundary: proof binary for the vendored headless seam only; not the hr runtime integration.
//! Stock upstream: degrades honestly — unknown APIs error, never no-op.

fn main() {
    herdr_shell::set_capabilities(herdr_shell::Capabilities::new());
    let metrics = herdr_shell::RuntimeMetrics::default();
    let module = herdr_shell::HostModule::new("headless-proof");
    #[cfg(feature = "quickjs")]
    let value = {
        let rt = rquickjs::Runtime::new().expect("quickjs runtime");
        let ctx = rquickjs::Context::full(&rt).expect("quickjs context");
        ctx.with(|ctx| {
            quickjs_jit_stdlib::init(&ctx).expect("stdlib init");
            ctx.eval::<i32, _>("1 + 41").expect("eval")
        })
    };
    #[cfg(not(feature = "quickjs"))]
    let value = 42;
    assert_eq!(value, 42);
    #[cfg(feature = "quickjs")]
    {
        use herdr_shell::headless_runtime::{HeadlessHost, HeadlessRuntime};
        let mut runtime = HeadlessRuntime::new(HeadlessHost {
            name: "headless-proof".into(),
        })
        .expect("headless runtime");
        let source = include_str!("../../../mods/example-counter/mod.js");
        let snapshot = runtime
            .load("example-counter/mod.js", source)
            .expect("load example-counter");
        assert!(snapshot.debug_tree().contains("0 click(s) this session"));
        runtime.click("counter-inc").expect("click inc");
        runtime.click("counter-inc").expect("click inc again");
        let snapshot = runtime.click("counter-dec").expect("click dec");
        assert!(snapshot.debug_tree().contains("3 click(s) this session"));
        println!(
            "headless-counter ok generation={} nodes={} renders={}",
            runtime.generation(),
            snapshot.len(),
            runtime.renders().expect("renders")
        );
        println!("{}", snapshot.debug_tree());
    }
    println!(
        "headless-subset ok value={} renders={} module={} reserved={}",
        value,
        metrics.script_renders(),
        module.name(),
        herdr_shell::RESERVED_SPECIFIERS.len()
    );
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "quickjs")]
    #[test]
    fn counter_mod_clicks_through_headless_runtime() {
        use herdr_shell::headless_runtime::{HeadlessHost, HeadlessRuntime};
        let mut runtime = HeadlessRuntime::new(HeadlessHost::default()).unwrap();
        let source = include_str!("../../../mods/example-counter/mod.js");
        let snapshot = runtime.load("example-counter/mod.js", source).unwrap();
        assert!(snapshot.debug_tree().contains("0 click(s) this session"));
        runtime.click("counter-inc").unwrap();
        let snapshot = runtime.click("counter-reset").unwrap();
        assert!(snapshot.debug_tree().contains("2 click(s) this session"));
        assert!(runtime.click("missing").is_err());
    }

    #[cfg(feature = "quickjs")]
    #[test]
    fn unknown_api_errors_not_noops() {
        use herdr_shell::headless_runtime::{HeadlessHost, HeadlessRuntime};
        let mut runtime = HeadlessRuntime::new(HeadlessHost::default()).unwrap();
        let err = match runtime
            .load("bad.js", "import { Input } from \"gpui-base\"; export default class V {}")
        {
            Ok(_) => panic!("unknown export must error"),
            Err(e) => e.to_string(),
        };
        assert!(!err.is_empty());
    }

    #[test]
    fn leaf_subset_api_is_present() {
        let module = herdr_shell::HostModule::new("test");
        assert_eq!(module.name(), "test");
        assert!(!herdr_shell::RESERVED_SPECIFIERS.is_empty());
    }
}
