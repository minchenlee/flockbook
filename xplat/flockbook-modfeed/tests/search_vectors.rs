//! Shared vectors for the chat search match (Tests/Fixtures/search/find.json): the Mac app's Swift port reads the
//! same file. `FLOCKBOOK_WRITE_VECTORS=1` rewrites each case's `at` from this crate's `find`.

use modfeedkit::search;
use serde_json::Value;

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../Tests/Fixtures/search/find.json");

#[test]
fn find_matches_the_shared_vectors() {
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(PATH).unwrap()).unwrap();
    let write = std::env::var("FLOCKBOOK_WRITE_VECTORS").is_ok();
    let cases = v["cases"].as_array_mut().unwrap();
    assert!(cases.len() >= 10);
    for c in cases.iter_mut() {
        let (text, q) = (c["text"].as_str().unwrap().to_string(), c["q"].as_str().unwrap().to_string());
        let got = serde_json::to_value(search::find(&text, &q)).unwrap();
        if write {
            c["at"] = got;
        } else {
            assert_eq!(got, c["at"], "{text:?} / {q:?}");
        }
    }
    if write {
        std::fs::write(PATH, serde_json::to_string_pretty(&v).unwrap() + "\n").unwrap();
    }
}
