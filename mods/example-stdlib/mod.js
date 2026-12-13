// example-stdlib — real LLRT standard modules (quickjs-jit-stdlib,
// same facade/revs as herdr-app, #165): crypto, buffer, zlib,
// path, url. Before #165 these were fake stubs (wrong hash,
// Buffer ignored encodings) or missing (zlib, URL global).
// Run: cargo run -p herdr-rtui -- --mod mods/example-stdlib/mod.js
import { createHash, randomUUID } from "crypto";
import { Buffer } from "buffer";
import { gzipSync, gunzipSync } from "zlib";
import { join } from "path";
import { v_flex, text, paragraph } from "ratatui-shell";

export default function render() {
  return v_flex([
    paragraph("standard modules (LLRT, same as herdr-app)"),
    text("sha256(herdr)  = " +
      createHash("sha256").update("herdr").digest("hex").slice(0, 32) + "..."),
    text("base64         = " +
      Buffer.from("herdr-rtui", "utf8").toString("base64")),
    text("gzip roundtrip = " + gunzipSync(gzipSync("hello cells")).toString()),
    text("uuid           = " + randomUUID()),
    text("path join      = " + join("mods", "example-stdlib", "mod.js")),
    text("URL global     = " + new URL("https://herdr.dev/x?y=1").hostname),
  ]);
}
