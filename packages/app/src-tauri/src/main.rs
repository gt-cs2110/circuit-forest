// Prevents an extra console window on Windows in release mode.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Circuits themselves are handled in WebAssembly (see `packages/wasm`), so this just provides OS access for saving files and whatnot.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use tauri::menu::{IsMenuItem, Menu, MenuItem, MenuItemKind, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder, Wry};

fn create_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let item = |id: &str, text: &str, accelerator: Option<&str>| {
        MenuItem::with_id(app, id, text, true, accelerator)
    };
    let separator = PredefinedMenuItem::separator(app)?;

    let new_window = item("new-window", "New Window", Some("CmdOrCtrl+N"))?;
    let open = item("open", "Open...", Some("CmdOrCtrl+O"))?;
    let save = item("save", "Save", Some("CmdOrCtrl+S"))?;
    let save_as = item("save-as", "Save As...", Some("CmdOrCtrl+Shift+S"))?;

    // The predefined items only affect text, so the frontend handles these.
    let undo = item("undo", "Undo", Some("CmdOrCtrl+Z"))?;
    let redo = item("redo", "Redo", Some("CmdOrCtrl+Shift+Z"))?;
    let duplicate = item("duplicate", "Duplicate", Some("CmdOrCtrl+D"))?;
    let delete = item("delete", "Delete", None)?;
    let select_all = item("select-all", "Select All", Some("CmdOrCtrl+A"))?;
    let search = item("search", "Search Components", Some("CmdOrCtrl+F"))?;

    // The frontend handles the keys for these. As shortcuts here, they would take arrow keys from
    // other controls and run twice.
    let edit_label = item("edit-label", "Edit Label", None)?;
    let flip = item("flip", "Flip", None)?;
    let create_directions = |action: &str, text: &str| {
        let direction = |id: &str, text: &str| item(&format!("{action}-{id}"), text, None);
        Submenu::with_id_and_items(
            app,
            action,
            text,
            true,
            &[
                &direction("north", "Up")?,
                &direction("south", "Down")?,
                &direction("west", "Left")?,
                &direction("east", "Right")?,
            ],
        )
    };

    let new_circuit = item("new-circuit", "New Circuit", Some("CmdOrCtrl+T"))?;
    let duplicate_circuit = item("duplicate-circuit", "Duplicate Circuit", None)?;
    let delete_circuit = item("delete-circuit", "Delete Circuit", None)?;
    let next_circuit = item("next-circuit", "Next Circuit", Some("Ctrl+Tab"))?;
    let previous_circuit = item(
        "previous-circuit",
        "Previous Circuit",
        Some("Ctrl+Shift+Tab"),
    )?;

    // These zoom the canvas. The whole interface has a separate setting in the app.
    let zoom_reset = item("zoom-reset", "Actual Size", Some("CmdOrCtrl+0"))?;
    let zoom_in = item("zoom-in", "Zoom In", Some("CmdOrCtrl+="))?;
    let zoom_out = item("zoom-out", "Zoom Out", Some("CmdOrCtrl+-"))?;
    let zoom_fit = item("zoom-fit", "Zoom to Fit", Some("CmdOrCtrl+9"))?;

    let create_file = |last: &dyn IsMenuItem<Wry>| {
        let items: [&dyn IsMenuItem<Wry>; 7] = [
            &new_window,
            &separator,
            &open,
            &save,
            &save_as,
            &separator,
            last,
        ];
        Submenu::with_items(app, "&File", true, &items)
    };
    let create_view = |fullscreen: &dyn IsMenuItem<Wry>| {
        let items: [&dyn IsMenuItem<Wry>; 6] = [
            &zoom_reset,
            &zoom_in,
            &zoom_out,
            &zoom_fit,
            &separator,
            fullscreen,
        ];
        Submenu::with_items(app, "&View", true, &items)
    };

    let edit = Submenu::with_items(
        app,
        "&Edit",
        true,
        &[
            &undo,
            &redo,
            &separator,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &duplicate,
            &delete,
            &select_all,
            &separator,
            &edit_label,
            &flip,
            &create_directions("orient", "Orientation")?,
            &create_directions("nudge", "Nudge")?,
            &separator,
            &search,
        ],
    )?;
    let circuit = Submenu::with_items(
        app,
        "&Circuit",
        true,
        &[
            &new_circuit,
            &duplicate_circuit,
            &delete_circuit,
            &separator,
            &next_circuit,
            &previous_circuit,
        ],
    )?;

    #[cfg(target_os = "macos")]
    {
        let menu = Menu::default(app)?;
        // The default menus are App, File, Edit, View, Window, and Help.
        for (position, submenu) in [
            (
                1,
                create_file(&PredefinedMenuItem::close_window(app, None)?)?,
            ),
            (2, edit),
            (3, create_view(&PredefinedMenuItem::fullscreen(app, None)?)?),
        ] {
            menu.remove_at(position)?;
            menu.insert(&submenu, position)?;
        }
        menu.insert(&circuit, 3)?;

        // The predefined item quits immediately, without asking to save changes.
        let items = menu.items()?;
        if let Some(app_menu) = items.first().and_then(|m| m.as_submenu()) {
            let name = format!("Quit {}", app.package_info().name);
            app_menu.remove_at(app_menu.items()?.len() - 1)?;
            app_menu.append(&item("exit", &name, Some("Cmd+Q"))?)?;
        }
        Ok(menu)
    }
    // The predefined items for windows don't work on Linux, so those are handled below instead.
    #[cfg(not(target_os = "macos"))]
    {
        let window = Submenu::with_items(
            app,
            "&Window",
            true,
            &[
                &item("minimize", "Minimize", None)?,
                &item("maximize", "Maximize", None)?,
                &separator,
                &item("close", "Close", None)?,
            ],
        )?;
        let file = create_file(&item("exit", "Exit", None)?)?;
        let view = create_view(&item("fullscreen", "Full Screen", Some("F11"))?)?;
        Menu::with_items(app, &[&file, &edit, &circuit, &view, &window])
    }
}

/// Enables or disables menu items by ID. Every window shares the same menu, so this only applies to
/// the focused one.
#[tauri::command]
fn set_menu_enabled(window: WebviewWindow, enabled: HashMap<String, bool>) -> tauri::Result<()> {
    fn update(items: Vec<MenuItemKind<Wry>>, enabled: &HashMap<String, bool>) -> tauri::Result<()> {
        for item in items {
            let value = enabled.get(item.id().as_ref());
            match &item {
                MenuItemKind::MenuItem(item) => {
                    if let Some(&value) = value {
                        item.set_enabled(value)?;
                    }
                }
                MenuItemKind::Submenu(submenu) => {
                    if let Some(&value) = value {
                        submenu.set_enabled(value)?;
                    }
                    update(submenu.items()?, enabled)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    if !window.is_focused()? {
        return Ok(());
    }
    match window.app_handle().menu() {
        Some(menu) => update(menu.items()?, &enabled),
        None => Ok(()),
    }
}

fn open_window(app: &AppHandle) {
    static COUNT: AtomicUsize = AtomicUsize::new(1);

    let app = app.clone();
    // On Windows, creating a window directly in an event handler deadlocks.
    tauri::async_runtime::spawn(async move {
        let mut config = app.config().app.windows[0].clone();
        config.label = format!("window-{}", COUNT.fetch_add(1, Ordering::Relaxed));
        let window = WebviewWindowBuilder::from_config(&app, &config).and_then(|b| b.build());
        if let Err(e) = window {
            eprintln!("failed to open window: {e}");
        }
    });
}

/// Quits by closing every window, so that each one can ask to save changes.
fn close_windows(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if let Err(e) = window.close() {
            eprintln!("failed to close {label}: {e}");
        }
    }
}

/// Handles menu items which apply to a single window.
fn handle_window_event(window: &WebviewWindow, id: &str) -> tauri::Result<()> {
    match id {
        "minimize" => window.minimize(),
        "maximize" if window.is_maximized()? => window.unmaximize(),
        "maximize" => window.maximize(),
        "fullscreen" => window.set_fullscreen(!window.is_fullscreen()?),
        "close" => window.close(),
        // The rest are handled by the frontend (see `menu.ts`).
        _ => window.emit_to(window.label(), "menu", id),
    }
}

/// WebKit treats anything under the pointer as hovered when the pressure on a trackpad changes, and
/// it stays that way if the pointer was being held. Nothing uses pressure, so this ignores it.
#[cfg(target_os = "macos")]
fn ignore_pressure() {
    use objc2_app_kit::{NSEvent, NSEventMask};

    let ignore = block2::RcBlock::new(|_| std::ptr::null_mut());
    // SAFETY: The handler can return null to discard an event.
    unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::Pressure, &ignore)
    };
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![set_menu_enabled])
        .menu(create_menu)
        .setup(|_| {
            #[cfg(target_os = "macos")]
            ignore_pressure();
            Ok(())
        })
        .on_menu_event(|app, event| match event.id().as_ref() {
            "exit" => close_windows(app),
            "new-window" => open_window(app),
            id => {
                let windows = app.webview_windows();
                let focused = windows.values().find(|w| w.is_focused().unwrap_or(false));
                if let Some(Err(e)) = focused.map(|w| handle_window_event(w, id)) {
                    eprintln!("failed to handle menu item {id}: {e}");
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run app");
}
