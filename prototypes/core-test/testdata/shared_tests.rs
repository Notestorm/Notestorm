// Shared tests for both cores.
//
// This file is not compiled on its own. Each core's test file pulls it in
// with `include!`, after naming its core `core`:
//
//     use notestorm_core_rust as core;   // or: use notestorm_core_zig as core;
//     include!("../../testdata/shared_tests.rs");
//
// So the Rust core and the Zig core are checked by the very same code,
// against the very same answers in link_cases.json and mini_storm_cases.json.

use std::path::{Path, PathBuf};

fn testdata_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../testdata")
}

fn read_json(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(testdata_dir().join(name)).expect("read test cases");
    serde_json::from_str(&text).expect("parse test cases")
}

#[test]
fn shared_link_cases() {
    let cases = read_json("link_cases.json");
    let mut failures = Vec::new();

    for case in cases["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        let expected: Vec<(String, String)> = case["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| (l["kind"].as_str().unwrap().to_string(), l["target"].as_str().unwrap().to_string()))
            .collect();

        let actual: Vec<(String, String)> = core::parse_links(text)
            .into_iter()
            .map(|l| {
                let kind = match l.kind {
                    core::LinkKind::Wiki => "wiki",
                    core::LinkKind::Markdown => "markdown",
                };
                (kind.to_string(), l.target)
            })
            .collect();

        if actual != expected {
            failures.push(format!("{name}:\n  expected {expected:?}\n  got      {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{} link case(s) failed:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn shared_mini_storm_cases() {
    let cases = read_json("mini_storm_cases.json");
    let root = testdata_dir().join(cases["storm"].as_str().unwrap());
    let storm = core::Storm::open(&root).expect("open mini storm");

    assert_eq!(storm.note_count(), cases["note_count"].as_u64().unwrap() as usize, "note count");
    assert_eq!(storm.link_count(), cases["link_count"].as_u64().unwrap() as usize, "link count");
    assert_eq!(
        storm.broken_link_count(),
        cases["broken_link_count"].as_u64().unwrap() as usize,
        "broken link count"
    );

    for case in cases["backlinks"].as_array().unwrap() {
        let path = case["path"].as_str().unwrap();
        let expected: Vec<String> =
            case["from"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(storm.backlinks(path), expected, "backlinks of {path}");
    }

    for case in cases["searches"].as_array().unwrap() {
        let query = case["query"].as_str().unwrap();
        let limit = case["limit"].as_u64().unwrap() as usize;
        let expected: Vec<(String, String, u32)> = case["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| {
                (
                    h["path"].as_str().unwrap().to_string(),
                    h["title"].as_str().unwrap().to_string(),
                    h["score"].as_u64().unwrap() as u32,
                )
            })
            .collect();
        let actual: Vec<(String, String, u32)> =
            storm.search(query, limit).into_iter().map(|h| (h.path, h.title, h.score)).collect();
        assert_eq!(actual, expected, "search {query:?}");
    }
}
