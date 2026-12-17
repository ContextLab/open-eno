//! The open-eno Mac app. At this stage it opens one window showing the page in `app/ui/`.

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("the app could not start");
}
