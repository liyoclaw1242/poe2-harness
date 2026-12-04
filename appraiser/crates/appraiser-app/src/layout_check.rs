//! B10-5: `appraiser-tray --layout-check` (feature `layout-check` only). Opens the panel at
//! 420 px on this machine's system webview with the layout fixture, in both interface
//! languages, measures in the page that nothing scrolls sideways and that no bound field
//! overlaps a text box, and prints the numbers. The measuring script is injected from here; it
//! adds no command, no file under `ui/` and no capability. The page reports back through its
//! document title.

use appraiser_app::{bridge, AppState};
use std::sync::{Arc, Mutex};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const MEASURE: &str = r#"(() => {
  const d = document.documentElement;
  const boxes = (q) => [...document.querySelectorAll(q)].map((e) => e.getBoundingClientRect());
  const fields = boxes("input.bound");
  const texts = boxes(".text, .tier, .header, .price p, .lines li, .note, .seg, .btn, .opt-label, .opt-select, .opt-line, .lines-count, .patch-day, .ages li, .unreadable, .hint, .frow .text, .fsummary, .fexplain, .ltext, .detail p, .cmp-build, .cmp-header, .cmp-line, .cmp-slot, .cmp-value, .cmp-skip, .build-line, .main-pick, .main-picker .field-label");
  let overlaps = 0;
  for (const a of fields) for (const b of texts)
    if (a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom) overlaps++;
  document.title = "LAYOUT " + JSON.stringify({
    lang: d.lang, scrollWidth: d.scrollWidth, clientWidth: d.clientWidth,
    rows: document.querySelectorAll(".row").length, fields: fields.length, overlaps,
    search_options: document.querySelectorAll(".search-options > *").length,
    round2_notes: document.querySelectorAll(".lines-count, .patch-day, .ages li, .unreadable, .hint").length,
    filter_rows: document.querySelectorAll(".item-filters[open] .frow").length,
    detail_lines: document.querySelectorAll(".detail .dline").length,
    compare_rows: document.querySelectorAll(".compare .cmp-row").length,
    compare_lines: document.querySelectorAll(".compare p").length,
    compare_header: document.querySelectorAll(".compare .cmp-header").length,
    picker_options: document.querySelectorAll(".main-pick option").length,
    picker_overflow: [...document.querySelectorAll(".main-picker, .build-line, .main-pick")]
      .filter((e) => e.getBoundingClientRect().right > d.clientWidth + 0.5).length,
    scrollHeight: d.scrollHeight, clientHeight: d.clientHeight
  });
})()"#;

/// The spirit spec (SP12): the bubble, collapsed or as Details, must not scroll sideways and no
/// element may reach past its right edge.
const MEASURE_SPIRIT: &str = r#"(() => {
  const b = document.getElementById("bubble");
  const r = b.getBoundingClientRect();
  const out = [...b.querySelectorAll("*")].filter((e) => e.getBoundingClientRect().right > r.right + 0.5).length;
  document.title = "LAYOUT " + JSON.stringify({
    lang: document.documentElement.lang, hidden: b.hidden,
    scrollWidth: b.scrollWidth, clientWidth: b.clientWidth, overlaps: 0, picker_overflow: out,
    line: (b.querySelector(".line") || {}).textContent || "",
    rows: b.querySelectorAll(".row").length, width: Math.round(r.width), height: Math.round(r.height)
  });
})()"#;

struct Shared(Arc<Mutex<AppState>>);

#[tauri::command]
fn get_view(state: tauri::State<'_, Shared>) -> serde_json::Value {
    bridge::get_view(&state.0.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Phase 3a: the settings window's view (`--layout-check <lang> settings`).
#[tauri::command]
fn get_settings(state: tauri::State<'_, Shared>) -> serde_json::Value {
    bridge::get_settings(&state.0.lock().unwrap_or_else(|e| e.into_inner()))
}

#[tauri::command]
fn get_strings(state: tauri::State<'_, Shared>) -> serde_json::Value {
    bridge::get_strings(&state.0.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Runs the check for one language and exits with 0 when the page fits.
pub fn run(lang: &str, variant: Option<&str>, context: tauri::Context<tauri::Wry>) -> ! {
    let state = match appraiser_app::layout_fixture_state(lang, variant) {
        Ok(s) => Arc::new(Mutex::new(s)),
        Err(e) => {
            eprintln!("layout check: {e}");
            std::process::exit(2);
        }
    };
    let settings_page = variant == Some("settings");
    let spirit_page = variant.is_some_and(|v| v.starts_with("spirit"));
    let result = tauri::Builder::default()
        .manage(Shared(state))
        .invoke_handler(tauri::generate_handler![
            get_view,
            get_settings,
            get_strings
        ])
        .setup(move |app| {
            // phase 3a: `settings` opens the settings window (its own label and capability)
            let (label, page) = if settings_page {
                ("settings", "settings.html")
            } else if spirit_page {
                ("spirit", "spirit.html")
            } else {
                ("panel", "panel.html")
            };
            // the spirit: the bubble's width plus the spirit and the gap, Details' height
            let size = if spirit_page {
                let s = app.state::<Shared>();
                let width =
                    s.0.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .settings()
                        .panel_width;
                (f64::from(width) + 128.0, 600.0)
            } else {
                (420.0, 600.0)
            };
            let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
                .inner_size(size.0, size.1)
                .on_document_title_changed(|w, title| {
                    eprintln!(
                        "layout-check: title {}",
                        title.chars().take(60).collect::<String>()
                    );
                    if let Some(json) = title.strip_prefix("LAYOUT ") {
                        println!("layout-check {json}");
                        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
                        let fits = v["scrollWidth"].as_i64() <= v["clientWidth"].as_i64()
                            && v["overlaps"] == 0
                            && v["picker_overflow"] == 0;
                        w.app_handle().exit(if fits { 0 } else { 1 });
                    }
                })
                .build()?;
            let w2 = w.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                let r = w2.eval(if spirit_page { MEASURE_SPIRIT } else { MEASURE });
                eprintln!(
                    "layout-check: measuring script injected ({})",
                    if r.is_ok() { "ok" } else { "failed" }
                );
                std::thread::sleep(std::time::Duration::from_secs(3));
                // the title hook may not fire on every webview: read the title back as well
                if let Ok(t) = w2.title() {
                    eprintln!(
                        "layout-check: window title {}",
                        t.chars().take(200).collect::<String>()
                    );
                }
            });
            Ok(())
        })
        .run(context);
    if let Err(e) = result {
        eprintln!("layout check: {e}");
        std::process::exit(2);
    }
    std::process::exit(0)
}
