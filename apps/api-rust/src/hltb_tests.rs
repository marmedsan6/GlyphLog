use super::*;

#[test]
fn finds_search_endpoint_in_scripts() {
    let html = "<!-- <script src='ignored'></script> --><script async src='/other.js'></script><SCRIPT src=\"/_next/_app-1.js\"></SCRIPT>";
    assert_eq!(scripts(html, false), ["/_next/_app-1.js"]);
    assert_eq!(scripts(html, true), ["/other.js", "/_next/_app-1.js"]);
    let js = r#"fetch("/api/find/init", {method:"GET"}); fetch('/api/find/v2', {method: 'POST'})"#;
    assert_eq!(search_path(js).as_deref(), Some("api/find"));
}

#[test]
fn selects_alias_and_keeps_first_match_on_ties() {
    let body = serde_json::json!({"data": [
        {"game_name": "Example 2", "comp_main": 7200},
        {"game_name": "Other", "game_alias": "Example 3", "comp_main": 4050},
        {"game_name": "Example 3", "comp_main": 7200}
    ]});
    assert_eq!(main_story("Example 3", &body).as_deref(), Some("1.12"));
}

#[test]
fn treats_missing_or_zero_time_as_empty_and_malformed_items_as_failure() {
    for data in [
        serde_json::json!([{"game_name": "Test"}]),
        serde_json::json!([{"game_name": "Test", "comp_main": 0}]),
        serde_json::json!([{"game_name": "Test", "comp_main": 3600}, {"comp_plus": null}]),
    ] {
        assert_eq!(main_story("Test", &serde_json::json!({"data": data})), None);
    }
    assert_eq!(similarity("tide", "diet", &[]), 0.25);
    assert_eq!(similarity("diet", "tide", &[]), 0.5);
    assert_eq!(similarity("Test", "test", &[]), 0.75);
    assert_eq!(
        similarity("Game 3", "Game 2", &["3"]),
        2.0 * 5.0 / 12.0 - 0.1
    );
}
