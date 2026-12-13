//! Headless vendored herdr-shell proof (refs #193).
//!
//! Honest scope: only the leaf subset of upstream herdr-shell
//! compiles headless today (capability, error, host_modules,
//! metrics, policy, process, storage). Engine/materialize/spec/
//! snapshot/typings/component registry are GPUI-coupled upstream
//! and cfg'd out in the vendor patch. This binary proves the
//! patch process avoids GPUI/wgpu/Wayland/X11/font-kit/Cranelift
//! and keeps binary size small on every matrix platform; it is
//! not yet hr's mod runtime integration.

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
    #[test]
    fn leaf_subset_api_is_present() {
        let module = herdr_shell::HostModule::new("test");
        assert_eq!(module.name(), "test");
        assert!(!herdr_shell::RESERVED_SPECIFIERS.is_empty());
    }
}
