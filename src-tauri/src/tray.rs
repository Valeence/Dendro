//! The icon near the clock and its menu, shared by Dendro and its modules.

use dendro_link::{Brightness, BrightnessChange};
use tauri::{
    image::Image,
    menu::{CheckMenuItemBuilder, MenuBuilder, MenuEvent, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Wry,
};

use crate::{
    hub::{tell, Message},
    modules::Manifest,
};

const ICON: &[u8] = include_bytes!("../icons/tray.png");
const LEVELS: [u8; 5] = [80, 60, 40, 25, 10];

/// What the menu shows.
pub struct Menu {
    pub language: String,
    pub brightness: Brightness,
    pub update: bool,
    pub modules: Vec<Manifest>,
}

fn build(app: &AppHandle<Wry>, content: &Menu) -> tauri::Result<tauri::menu::Menu<Wry>> {
    let english = content.language == "en";
    let label = |french: &'static str, other: &'static str| if english { other } else { french };

    let mut menu = MenuBuilder::new(app).text("open", label("Ouvrir Dendro", "Open Dendro"));
    if content.update {
        let text = label("Mise à jour disponible", "Update available");
        menu = menu.text("updates", text);
    }
    for module in content.modules.iter().filter(|own| !own.tray.is_empty()) {
        menu = menu.separator();
        for action in &module.tray {
            let text = if english { &action.en } else { &action.fr };
            menu = menu.text(format!("module:{}:{}", module.id, action.id), text);
        }
    }

    let Brightness { level, on, .. } = content.brightness;
    let visible = on && level < 100;
    let title = label("Luminosité", "Brightness");
    let title = if visible {
        format!("{title}  ·  {level} %")
    } else {
        title.into()
    };
    let toggle = CheckMenuItemBuilder::with_id("light", label("Filtre activé", "Filter on"))
        .checked(visible)
        .accelerator("Ctrl+Alt+L")
        .build(app)?;
    let mut light = SubmenuBuilder::new(app, title).item(&toggle).separator();
    for choice in LEVELS {
        let item = CheckMenuItemBuilder::with_id(format!("light:{choice}"), format!("{choice} %"))
            .checked(visible && choice == level)
            .build(app)?;
        light = light.item(&item);
    }

    menu.separator()
        .item(&light.build()?)
        .separator()
        .text("quit", label("Quitter Dendro", "Quit Dendro"))
        .build()
}

/// The message behind an entry of the menu.
fn chosen(id: &str) -> Option<Message> {
    let open = |route: &str| Message::Open {
        route: route.into(),
        place: None,
        here: false,
    };
    Some(match id {
        "open" => Message::Reveal,
        "updates" => open("updates"),
        "quit" => Message::Quit { confirmed: false },
        "light" => Message::ToggleFilter,
        _ => {
            if let Some(level) = id.strip_prefix("light:") {
                Message::Brightness(BrightnessChange {
                    level: level.parse().ok(),
                    on: Some(true),
                    ..Default::default()
                })
            } else {
                let (module, id) = id.strip_prefix("module:")?.split_once(':')?;
                Message::Action {
                    module: module.into(),
                    id: id.into(),
                }
            }
        }
    })
}

/// Given to the whole app, since the icon may have to be created again.
pub fn on_menu(app: &AppHandle<Wry>, event: MenuEvent) {
    if let Some(message) = chosen(event.id().as_ref()) {
        tell(app, message);
    }
}

pub fn create(app: &AppHandle<Wry>, content: &Menu) -> tauri::Result<()> {
    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON)?)
        .tooltip("Dendro")
        .menu(&build(app, content)?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                tell(tray.app_handle(), Message::Reveal);
            }
        })
        .build(app)?;
    Ok(())
}

pub fn refresh(app: &AppHandle<Wry>, content: Menu) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(icon) = handle.tray_by_id("main") else {
            // An update that could not be installed has removed it.
            let _ = create(&handle, &content);
            return;
        };
        if let Ok(menu) = build(&handle, &content) {
            let _ = icon.set_menu(Some(menu));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_lead_to_the_right_message() {
        assert!(matches!(
            chosen("module:capture:record-area"),
            Some(Message::Action { module, id }) if module == "capture" && id == "record-area"
        ));
        assert!(matches!(
            chosen("light:40"),
            Some(Message::Brightness(BrightnessChange {
                level: Some(40),
                on: Some(true),
                ..
            }))
        ));
        assert!(matches!(chosen("light"), Some(Message::ToggleFilter)));
        assert!(chosen("elsewhere").is_none());
    }

    #[test]
    fn the_icon_can_be_read() {
        assert!(Image::from_bytes(ICON).unwrap().width() > 0);
    }
}
