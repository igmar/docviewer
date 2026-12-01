//! Native menu bar. File actions are handled in Rust; view actions are
//! forwarded to the frontend, which owns view state.

use crate::{AppState, open_dialog, open_document, reload_current};
use serde::Serialize;
use std::path::PathBuf;
use tauri::menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, Submenu, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager};

/// Payload of the `view` event: a menu action for the frontend.
#[derive(Clone, Serialize)]
struct ViewAction<'a> {
    action: &'a str,
}

/// Build the menu bar; returns it with the "Open Recent" submenu, which
/// `refresh_recent` updates in place.
pub fn build(app: &AppHandle, recent: &[PathBuf]) -> tauri::Result<(Menu<tauri::Wry>, Submenu<tauri::Wry>)> {
    let recent_menu = SubmenuBuilder::new(app, "Open Recent").build()?;
    fill_recent(app, &recent_menu, recent)?;

    let file = SubmenuBuilder::new(app, "File")
        .item(&MenuItemBuilder::with_id("open", "Open…").accelerator("CmdOrCtrl+O").build(app)?)
        .item(&recent_menu)
        .item(&MenuItemBuilder::with_id("reload", "Reload").accelerator("CmdOrCtrl+R").build(app)?)
        .separator()
        // Print and export go through the frontend, which prepares the page
        // (expands collapsed sections, switches to the light theme) first.
        .item(&MenuItemBuilder::with_id("view:print", "Print…").accelerator("CmdOrCtrl+P").build(app)?)
        .item(&MenuItemBuilder::with_id("view:export-pdf", "Export PDF…").accelerator("CmdOrCtrl+Shift+E").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("quit", "Quit").accelerator("CmdOrCtrl+Q").build(app)?)
        .build()?;

    let edit = SubmenuBuilder::new(app, "Edit")
        .item(&tauri::menu::PredefinedMenuItem::copy(app, None)?)
        .item(&tauri::menu::PredefinedMenuItem::select_all(app, None)?)
        .separator()
        .item(&MenuItemBuilder::with_id("view:find", "Find…").accelerator("CmdOrCtrl+F").build(app)?)
        .item(&MenuItemBuilder::with_id("view:find-next", "Find Next").accelerator("F3").build(app)?)
        .item(&MenuItemBuilder::with_id("view:find-prev", "Find Previous").accelerator("Shift+F3").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("view:tools", "External Renderers…").build(app)?)
        .build()?;

    let theme = SubmenuBuilder::new(app, "Theme")
        .item(&MenuItemBuilder::with_id("view:theme-system", "System").build(app)?)
        .item(&MenuItemBuilder::with_id("view:theme-light", "Light").build(app)?)
        .item(&MenuItemBuilder::with_id("view:theme-dark", "Dark").build(app)?)
        .build()?;

    let view = SubmenuBuilder::new(app, "View")
        .item(&MenuItemBuilder::with_id("view:outline", "Toggle Outline").accelerator("CmdOrCtrl+B").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("view:zoom-in", "Zoom In").accelerator("CmdOrCtrl+=").build(app)?)
        .item(&MenuItemBuilder::with_id("view:zoom-out", "Zoom Out").accelerator("CmdOrCtrl+-").build(app)?)
        .item(&MenuItemBuilder::with_id("view:zoom-reset", "Actual Size").accelerator("CmdOrCtrl+0").build(app)?)
        .separator()
        .item(&theme)
        .build()?;

    let help = SubmenuBuilder::new(app, "Help")
        .item(&MenuItemBuilder::with_id("view:about", "About docview").build(app)?)
        .build()?;

    Ok((MenuBuilder::new(app).item(&file).item(&edit).item(&view).item(&help).build()?, recent_menu))
}

fn fill_recent(app: &AppHandle, menu: &Submenu<tauri::Wry>, recent: &[PathBuf]) -> tauri::Result<()> {
    for item in menu.items()? {
        menu.remove(&item)?;
    }
    let existing: Vec<_> = recent.iter().enumerate().filter(|(_, p)| p.is_file()).collect();
    if existing.is_empty() {
        menu.append(&MenuItemBuilder::new("No recent files").enabled(false).build(app)?)?;
    }
    for (i, p) in existing {
        // Underscores are mnemonics in GTK menus; double them to show them.
        let label = p.display().to_string().replace('_', "__");
        menu.append(&MenuItemBuilder::with_id(format!("recent:{i}"), label).build(app)?)?;
    }
    Ok(())
}

/// Update "Open Recent" after the recent list changed. Only that submenu is
/// touched: rebuilding the whole bar makes GTK warn about re-registered
/// accelerators.
pub fn refresh_recent(app: &AppHandle) {
    let state = app.state::<AppState>();
    let recent = state.settings.lock().unwrap().recent.clone();
    if let Some(menu) = state.recent_menu.lock().unwrap().as_ref() {
        if let Err(e) = fill_recent(app, menu, &recent) {
            eprintln!("menu: {e}");
        }
    }
}

pub fn handle(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    match id {
        "open" => open_dialog(app.clone()),
        "reload" => reload_current(app),
        "quit" => app.exit(0),
        _ => {
            if let Some(action) = id.strip_prefix("view:") {
                let _ = app.emit("view", ViewAction { action });
            } else if let Some(i) = id.strip_prefix("recent:").and_then(|i| i.parse::<usize>().ok()) {
                let path = app.state::<AppState>().settings.lock().unwrap().recent.get(i).cloned();
                if let Some(p) = path {
                    let _ = open_document(app, &p, None, false);
                }
            }
        }
    }
}
