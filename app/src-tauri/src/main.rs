//! The open-eno Mac app. At this stage it opens one window showing the page in `app/ui/`.
//!
//! Started with `OPEN_ENO_APP_SELFTEST=<dir>` it loads the self-test page instead, which checks
//! what the later stages rely on inside the system web view and reports to `selftest.rs`.

mod selftest;

use tauri::{WebviewUrl, WebviewWindowBuilder};

/// Label of the one window.
const WINDOW: &str = "main";

fn main() {
    let run = match selftest::Run::from_env() {
        Ok(run) => run,
        Err(why) => {
            eprintln!("open-eno self-test: {why}");
            std::process::exit(selftest::EXIT_NO_REPORT);
        }
    };
    let page = run.as_ref().map_or("index.html", |r| r.page);
    let selftest_run = run.is_some();
    let builder = tauri::Builder::default();
    // The self-test commands exist only in a self-test run; the session commands in every run.
    let builder = if run.is_some() {
        builder.invoke_handler(open_eno_app::commands::beside(tauri::generate_handler![
            selftest::selftest_report,
            selftest::selftest_progress,
            selftest::selftest_save_png,
            selftest::selftest_save_wav,
            selftest::selftest_key,
            selftest::selftest_snapshot,
            selftest::selftest_resize,
            selftest::selftest_room,
            selftest::selftest_assets,
            selftest::selftest_window,
            selftest::selftest_burst,
            selftest::selftest_checks
        ]))
    } else {
        builder.invoke_handler(open_eno_app::commands::alone())
    };
    // Ends a running session when the app quits or its window is closed.
    let builder = builder.plugin(open_eno_app::commands::quit_plugin());
    builder
        .setup(move |app| {
            let window = WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App(page.into()))
                .title("open-eno")
                .inner_size(1280.0, 800.0)
                .min_inner_size(1024.0, 700.0)
                .on_page_load(move |_, payload| {
                    // In a self-test run, say how far the page got: a run with no report
                    // then shows whether the page ever loaded.
                    if selftest_run {
                        eprintln!(
                            "open-eno self-test: page {:?} {}",
                            payload.event(),
                            payload.url()
                        );
                    }
                })
                .build()?;
            if let Some(run) = run {
                match run.window {
                    // Kept above other windows: a covered window stops drawing frames.
                    selftest::WindowState::Front => {
                        let _ = window.set_always_on_top(true);
                        let _ = window.set_focus();
                    }
                    selftest::WindowState::Hidden => {
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_secs(1));
                            let _ = window.hide();
                        });
                    }
                }
                run.start(app);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the app could not start");
}
