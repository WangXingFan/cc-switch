use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const PANEL: &str = "tray-panel";

pub fn enabled() -> bool {
    !cfg!(target_os = "linux")
        && crate::settings::get_settings().tray_style.as_deref() == Some("panel")
}

#[tauri::command]
pub async fn tray_panel_open_main(app: AppHandle) {
    if let Some(panel) = app.get_webview_window(PANEL) {
        let _ = panel.hide();
    }
    crate::tray::handle_tray_menu_event(&app, "show_main");
}

pub fn show(app: &AppHandle, x: f64, y: f64) -> tauri::Result<()> {
    let panel = if let Some(window) = app.get_webview_window(PANEL) {
        window
    } else {
        let window =
            WebviewWindowBuilder::new(app, PANEL, WebviewUrl::App("index.html?tray-panel".into()))
                .title("CC Switch")
                .inner_size(366.0, 528.0)
                .resizable(false)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .focused(false)
                .build()?;
        let handle = window.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::Focused(false) => {
                let _ = handle.hide();
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = handle.hide();
            }
            _ => {}
        });
        window
    };
    let monitors = app.available_monitors()?;
    if let Some(monitor) = monitors
        .iter()
        .find(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x as f64
                && x < p.x as f64 + s.width as f64
                && y >= p.y as f64
                && y < p.y as f64 + s.height as f64
        })
        .or_else(|| monitors.first())
    {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let (left, top) = (area.position.x as f64, area.position.y as f64);
        let (width, height) = (366.0 * scale, 528.0 * scale);
        let right = left + area.size.width as f64;
        let bottom = top + area.size.height as f64;
        let px = (x - width / 2.0).min(right - width).max(left);
        let py = if y + 8.0 + height <= bottom {
            y + 8.0
        } else {
            y - height - 8.0
        };
        panel.set_position(PhysicalPosition::new(
            px as i32,
            py.min(bottom - height).max(top) as i32,
        ))?;
    }
    panel.show()?;
    panel.set_focus()
}
