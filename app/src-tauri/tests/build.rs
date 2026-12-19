//! Checks of the app's configuration and page files that need no window.

#[test]
fn config_names_the_app_and_forbids_outside_content() {
    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    assert_eq!(conf["identifier"], "org.contextlab.open-eno");
    assert_eq!(conf["build"]["frontendDist"], "../ui");
    assert_eq!(conf["app"]["withGlobalTauri"], true);
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    assert!(csp.contains("default-src 'self'"));
    for banned in ["https:", "http://localhost", "'unsafe-eval'", "*"] {
        assert!(!csp.contains(banned), "csp allows {banned}");
    }
}

#[test]
fn page_loads_nothing_from_outside() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    for name in [
        "index.html",
        "css/tokens.css",
        "css/page.css",
        "selftest-session.html",
        "js/selftest/session-main.js",
        "js/selftest/checks-session.js",
    ] {
        let text = std::fs::read_to_string(ui.join(name)).unwrap();
        assert!(
            !text.contains("http://") && !text.contains("https://"),
            "{name}"
        );
    }
}
