//! Slice A proof through the public headless API (refs #193):
//! relative imports inside a mod root, real props, async init,
//! cx.spawn/cx.sleep driven by the host poll clock.
#![cfg(feature = "quickjs")]

use std::{path::PathBuf, time::Duration};

use herdr_shell::headless_runtime::{HeadlessHost, HeadlessRuntime, PropsValue};

fn props() -> PropsValue {
    let mut props = PropsValue::Object(Default::default());
    props
        .as_object_mut()
        .unwrap()
        .insert("title".into(), PropsValue::String("hello".into()));
    props
}

#[test]
fn async_mod_with_relative_imports_props_and_spawn() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/async-mod");
    let source = std::fs::read_to_string(root.join("main.js")).unwrap();
    let mut rt = HeadlessRuntime::new(HeadlessHost {
        name: "async-proof".into(),
    })
    .unwrap()
    .with_mod_root(&root);
    let snap = rt
        .load_with_props("main.js", &source, &props())
        .unwrap();
    let tree = snap.debug_tree();
    assert!(tree.contains("hello evals=1 same=true waiting"), "{tree}");
    assert!(rt.poll(Duration::from_millis(50)).unwrap().is_none());
    let snap = rt
        .poll(Duration::from_millis(50))
        .unwrap()
        .expect("spawn wake rerenders");
    assert!(snap.debug_tree().contains("awake"), "{}", snap.debug_tree());
    rt.dispose().unwrap();
}
