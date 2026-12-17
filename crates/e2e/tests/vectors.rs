//! The checked-in vector (`crates/e2e/fixtures/certs.json`, from `interop
//! fixtures`, #200): a machine's certificate and the join code it shows
//! still match. Another implementation checks itself against the same file
//! with no Rust toolchain (`web/e2e-interop.ts` does). The device
//! certificates and the trust they made went with device keys (#2334).

use arugula_e2e::{Cert, cert::join_code};
use serde_json::Value;

#[test]
fn the_join_code_vector_still_holds() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/certs.json")).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let daemon: Cert = serde_json::from_value(v["daemon"].clone()).unwrap();
    assert_eq!(join_code(&daemon), v["joinCode"]);
}
