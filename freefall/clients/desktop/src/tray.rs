//! System tray integration using `tray-icon`.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

pub enum TrayAction {
    ShowWindow,
    ToggleOverlay,
    ExitApp,
}

pub struct DesktopTray {
    _tray: TrayIcon,
    show_id: MenuId,
    toggle_overlay_id: MenuId,
    exit_id: MenuId,
}

impl DesktopTray {
    pub fn new() -> Result<Self, String> {
        let menu = Menu::new();
        let show_item = MenuItem::new("Show SkyPilot", true, None);
        let toggle_overlay_item = MenuItem::new("Toggle Overlay", true, None);
        let exit_item = MenuItem::new("Exit SkyPilot", true, None);
        let show_id = show_item.id().clone();
        let toggle_overlay_id = toggle_overlay_item.id().clone();
        let exit_id = exit_item.id().clone();

        menu.append(&show_item).map_err(|e| e.to_string())?;
        menu.append(&toggle_overlay_item).map_err(|e| e.to_string())?;
        menu.append(&exit_item).map_err(|e| e.to_string())?;

        // 16x16 solid accent RGBA icon so no external asset file is required.
        let rgba: Vec<u8> = [36, 132, 232, 255].repeat(16 * 16);
        let icon = Icon::from_rgba(rgba, 16, 16).map_err(|e| e.to_string())?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("SkyPilot")
            .with_icon(icon)
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            _tray: tray,
            show_id,
            toggle_overlay_id,
            exit_id,
        })
    }

    pub fn poll_action(&self) -> Option<TrayAction> {
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayAction::ShowWindow);
            }
            if event.id == self.toggle_overlay_id {
                return Some(TrayAction::ToggleOverlay);
            }
            if event.id == self.exit_id {
                return Some(TrayAction::ExitApp);
            }
        }
        None
    }
}
