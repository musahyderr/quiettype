//! The tray icon by the clock: a small dot whose colour says what mello is doing, and a menu.
//!
//! The icons are drawn here in code (a soft-edged dot), so there are no image files to ship.

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::{MenuChoice, Status};

/// Ids for the menu items, so a click can be matched to a `MenuChoice`.
const OPEN: &str = "open";
const UPDATE: &str = "update";
const PAUSE: &str = "pause";
const SOUNDS: &str = "sounds";
const QUIT: &str = "quit";

pub struct Tray {
    icon: TrayIcon,
    menu: Menu,
    update_item: MenuItem,
    /// The new version waiting to be installed, if any.
    update: std::cell::RefCell<Option<String>>,
    open_item: MenuItem,
    pause_item: MenuItem,
    sounds_item: CheckMenuItem,
    quit_item: MenuItem,
    status: std::cell::Cell<Status>,
}

impl Tray {
    /// Creates the tray icon. Must run on the thread with the window event loop.
    /// `sounds_on` ticks the Sounds item.
    pub fn new(sounds_on: bool) -> anyhow::Result<Self> {
        let menu = Menu::new();
        use crate::i18n::t;
        let open = MenuItem::with_id(OPEN, t("Open Quiet Type"), true, None);
        let pause_item = MenuItem::with_id(PAUSE, t("Pause"), true, None);
        // A tick box: muda flips the tick itself when clicked.
        let sounds_item = CheckMenuItem::with_id(SOUNDS, t("Sounds"), true, sounds_on, None);
        let quit = MenuItem::with_id(QUIT, t("Quit Quiet Type"), true, None);
        menu.append_items(&[&open, &pause_item, &sounds_item, &PredefinedMenuItem::separator(), &quit])?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(Status::Idle.describe())
            .with_icon(icon_for(Status::Idle, false))
            .build()?;
        let update_item = MenuItem::with_id(UPDATE, "", true, None);
        Ok(Self { icon, menu, update_item, update: Default::default(), open_item: open, pause_item, sounds_item, quit_item: quit, status: std::cell::Cell::new(Status::Idle) })
    }

    /// Re-labels the menu and tooltip after the app language changes (`i18n::set_current`).
    pub fn relabel(&self) {
        use crate::i18n::t;
        self.open_item.set_text(t("Open Quiet Type"));
        self.sounds_item.set_text(t("Sounds"));
        self.quit_item.set_text(t("Quit Quiet Type"));
        self.name_update();
        self.show(self.status.get());
    }

    /// A new version is out (or no longer waiting): a line at the top of the menu, and a blue
    /// dot while Quiet Type has nothing else to show.
    pub fn show_update(&self, version: Option<&str>) {
        let was = self.update.replace(version.map(str::to_string));
        if was.as_deref() == version {
            return;
        }
        self.name_update();
        let _ = match (was.is_some(), version.is_some()) {
            (false, true) => self.menu.insert(&self.update_item, 0),
            (true, false) => self.menu.remove(&self.update_item),
            _ => Ok(()),
        };
        self.show(self.status.get());
    }

    fn name_update(&self) {
        if let Some(version) = &*self.update.borrow() {
            self.update_item.set_text(crate::i18n::t("Update to {0}").replace("{0}", version));
        }
    }

    /// Ticks or unticks Sounds (when they were switched in the app window).
    pub fn show_sounds(&self, on: bool) {
        self.sounds_item.set_checked(on);
    }

    /// Shows a new status: the dot's colour, the tooltip and the Pause/Resume wording.
    pub fn show(&self, status: Status) {
        let _ = self.icon.set_icon(Some(icon_for(status, self.update.borrow().is_some())));
        self.status.set(status);
        let _ = self.icon.set_tooltip(Some(status.describe()));
        self.pause_item.set_text(crate::i18n::t(if status == Status::Paused { "Resume" } else { "Pause" }));
    }
}

/// Which `MenuChoice` a menu click was.
pub fn choice_for(id: &MenuId) -> Option<MenuChoice> {
    match id.0.as_str() {
        OPEN => Some(MenuChoice::Open),
        UPDATE => Some(MenuChoice::Update),
        PAUSE => Some(MenuChoice::PauseOrResume),
        SOUNDS => Some(MenuChoice::Sounds),
        QUIT => Some(MenuChoice::Quit),
        _ => None,
    }
}

/// Sends every menu click to `on_click` (which runs on the event loop's thread).
pub fn on_menu_click(on_click: impl Fn(MenuChoice) + Send + Sync + 'static) {
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        if let Some(choice) = choice_for(&event.id) {
            on_click(choice);
        }
    })));
}

/// The dot's colour for each status: the site's ink, a warm red, amber, and grey.
fn colour(status: Status) -> [u8; 3] {
    match status {
        Status::Idle => [0x24, 0x25, 0x2a],
        Status::Listening => [0xe5, 0x48, 0x4d],
        Status::Working => [0xf0, 0xa2, 0x2e],
        Status::Paused => [0x9a, 0x9b, 0xa1],
    }
}

/// The dot for a waiting update: the blue of the silk.
const UPDATE_BLUE: [u8; 3] = [0x1f, 0x62, 0xd0];

/// The Quiet Type logo; while listening, writing or paused, a small dot of that status's
/// colour sits in its bottom-right corner so you can still tell at a glance.
fn icon_for(status: Status, update: bool) -> Icon {
    let rgba = logo_with_dot(status, update);
    Icon::from_rgba(rgba, 32, 32).expect("a 32x32 RGBA image is a valid icon")
}

/// The logo's 32×32 pixels with the status dot (a 13 px version of the old tray dot) laid over
/// its corner. Idle shows the logo alone, or a blue dot when an update is waiting.
pub(crate) fn logo_with_dot(status: Status, update: bool) -> Vec<u8> {
    let mut rgba = super::window::LOGO_32.to_vec();
    let idle = status == Status::Idle;
    if idle && !update {
        return rgba;
    }
    let (dot, size) = dot_pixels(if idle { UPDATE_BLUE } else { colour(status) });
    const SMALL: u32 = 13;
    const AT: u32 = 32 - SMALL;
    for y in 0..SMALL {
        for x in 0..SMALL {
            // Nearest pixel of the 32 px dot, shrunk to 13 px.
            let sx = x * size / SMALL;
            let sy = y * size / SMALL;
            let src = ((sy * size + sx) * 4) as usize;
            let dst = (((AT + y) * 32 + AT + x) * 4) as usize;
            let a = dot[src + 3] as f32 / 255.0;
            for c in 0..3 {
                rgba[dst + c] = (dot[src + c] as f32 * a + rgba[dst + c] as f32 * (1.0 - a)) as u8;
            }
            rgba[dst + 3] = rgba[dst + 3].max(dot[src + 3]);
        }
    }
    rgba
}

/// The dot's pixels: a filled circle with a soft edge, inside a pale ring.
pub(crate) fn dot_pixels([r, g, b]: [u8; 3]) -> (Vec<u8>, u32) {
    const SIZE: u32 = 32;
    let centre = SIZE as f32 / 2.0;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = ((x as f32 + 0.5 - centre).powi(2) + (y as f32 + 0.5 - centre).powi(2)).sqrt();
            // 1.0 inside, fading to 0.0 across one pixel at the edge.
            let inside = |radius: f32| (radius - d + 0.5).clamp(0.0, 1.0);
            let ring = inside(15.0);
            let dot = inside(12.0);
            let mix = |c: u8| (0xf5 as f32 * (1.0 - dot) + c as f32 * dot) as u8;
            rgba.extend_from_slice(&[mix(r), mix(g), mix(b), (ring * 255.0) as u8]);
        }
    }
    (rgba, SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_shows_the_logo_and_a_status_dot() {
        assert_eq!(logo_with_dot(Status::Idle, false), super::super::window::LOGO_32, "idle: the logo alone");
        let listening = logo_with_dot(Status::Listening, true);
        assert_eq!(listening.len(), 32 * 32 * 4);
        let corner = ((25 * 32 + 25) * 4) as usize;
        assert_eq!(&listening[corner..corner + 3], &colour(Status::Listening), "the dot's colour, bottom right");
        assert_eq!(&logo_with_dot(Status::Idle, true)[corner..corner + 3], &UPDATE_BLUE, "an update waits");
        assert_eq!(&listening[..64], &super::super::window::LOGO_32[..64], "the rest is the logo");
    }

    #[test]
    fn menu_ids_map_to_choices() {
        assert_eq!(choice_for(&MenuId::new(OPEN)), Some(MenuChoice::Open));
        assert_eq!(choice_for(&MenuId::new(UPDATE)), Some(MenuChoice::Update));
        assert_eq!(choice_for(&MenuId::new(PAUSE)), Some(MenuChoice::PauseOrResume));
        assert_eq!(choice_for(&MenuId::new(SOUNDS)), Some(MenuChoice::Sounds));
        assert_eq!(choice_for(&MenuId::new(QUIT)), Some(MenuChoice::Quit));
        assert_eq!(choice_for(&MenuId::new("other")), None);
    }

    #[test]
    fn dot_is_coloured_in_the_middle_and_clear_in_the_corner() {
        let (px, size) = dot_pixels([10, 20, 30]);
        assert_eq!(px.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| &px[((y * size + x) * 4) as usize..][..4];
        assert_eq!(at(16, 16), &[10, 20, 30, 255], "centre is the colour, fully opaque");
        assert_eq!(at(0, 0)[3], 0, "corner is transparent");
    }

    #[test]
    fn each_status_has_its_own_colour() {
        let all = [Status::Idle, Status::Listening, Status::Working, Status::Paused];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(colour(*a), colour(*b));
            }
        }
    }
}
