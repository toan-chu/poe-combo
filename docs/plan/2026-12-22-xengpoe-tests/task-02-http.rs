use super::*;
#[test]
fn a_league_name_is_safe_inside_an_address() {
    assert_eq!(
        encode("Conquerors of Wraeclast"),
        "Conquerors%20of%20Wraeclast"
    );
    assert_eq!(encode("Rừng/?#"), "R%E1%BB%ABng%2F%3F%23");
}

#[test]
fn header_names_ignore_case() {
    let answer = Response {
        headers: vec![("X-Rate-Limit-Ip".into(), "5:10:60".into())],
        ..Default::default()
    };
    assert_eq!(answer.header("x-rate-limit-ip"), Some("5:10:60"));
    assert_eq!(answer.header("retry-after"), None);
}

#[test]
fn the_app_names_itself_and_refuses_plain_http() {
    assert!(USER_AGENT.starts_with("PoECombo-XengPOE/"));
    assert!(USER_AGENT.ends_with("(+https://github.com/toan-chu/poe-combo)"));
    assert!(
        WebHttp::new()
            .send(&Request {
                url: "http://127.0.0.1:9/".into(),
                body: None,
                etag: None
            })
            .is_err()
    );
}
