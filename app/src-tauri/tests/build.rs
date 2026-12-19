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

/// Every `.html`, `.css` and `.js` file under `dir`, the `vendor` folder left out.
fn page_files(dir: &std::path::Path, into: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "vendor") {
                page_files(&path, into);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["html", "css", "js"].contains(&e))
        {
            into.push(path);
        }
    }
}

#[test]
fn page_loads_nothing_from_outside() {
    let ui = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui");
    let mut files = Vec::new();
    page_files(&ui, &mut files);
    for name in [
        "index.html",
        "css/tokens.css",
        "css/page.css",
        "selftest-session.html",
        "js/selftest/session-main.js",
        "js/selftest/checks-session.js",
    ] {
        assert!(files.contains(&ui.join(name)), "{name} was not looked at");
    }
    assert!(files.len() > 60, "{}", files.len());
    for path in files {
        let mut text = std::fs::read_to_string(&path).unwrap();
        // One self-test check asks for an address that cannot exist, to show that the policy
        // blocks it. That address alone is allowed, in that file alone.
        if path.ends_with("js/selftest/checks-core.js") {
            text = text.replace("https://example.invalid", "");
        }
        assert!(
            !text.contains("http://") && !text.contains("https://"),
            "{}",
            path.display()
        );
    }
}
