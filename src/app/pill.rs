//! The pill: a small see-through window at the bottom of the screen showing what mello is
//! doing while you dictate. Its picture is a web page (`ui/pill.html`) shown by WebView2.
//!
//! **It must never take the keyboard focus.** When you let go of Right Ctrl, mello pastes
//! into whichever window has focus. If the pill took it, your words would land in the pill
//! instead of your document. So the window is:
//! - `WS_EX_NOACTIVATE`: Windows never makes it the active window;
//! - `WS_EX_TRANSPARENT` + `WS_EX_LAYERED`: mouse clicks pass straight through it, except
//!   while the pointer is over the card itself (so its × can be clicked; see `check_mouse`);
//! - `WS_EX_TOOLWINDOW`: no taskbar button and no Alt+Tab entry;
//! - shown once with `SW_SHOWNOACTIVATE`, then always left "visible". The page itself fades
//!   in and out, so mello never calls "show window" again (which could activate it).
//!
//! On a Mac and on Linux the same is asked of tao: a window that can't be focused, shown on
//! every desktop, ignoring the mouse except over the card.

use std::cell::Cell;
use std::rc::Rc;

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::EventLoopWindowTarget;
use tao::window::{Window, WindowBuilder};
#[cfg(windows)]
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW, GA_ROOT, SPI_GETWORKAREA,
    SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    SystemParametersInfoW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use wry::{WebContext, WebView, WebViewBuilder};

use super::Status;

const PAGE: &str = include_str!("../../ui/pill.html");
/// The older pill, a drop of mercury, for people who pick it.
const MERCURY: &str = include_str!("../../ui/pill-mercury.html");
/// The colours the older pill comes in.
pub const OLD_PILLS: [&str; 4] = ["prism", "candy", "lagoon", "aero"];

/// The page to show: the older pill in the colours `old`, or else the silk one in `theme`.
fn page_for(theme: &str, old: Option<&str>) -> String {
    match old {
        Some(colours) => MERCURY
            .replace("PILL_THEME", colours)
            .replace("I18N_JS", &crate::i18n::script())
            .replace("PILL_LANG", crate::i18n::current()),
        None => page(theme),
    }
}

/// The page with its silk, font and words built in, starting in this colour theme.
fn page(theme: &str) -> String {
    PAGE.replace("PILL_THEME", theme)
        .replace("FONT_TEXT", &super::window::text_font())
        .replace("SILK_JS", super::window::SILK)
        .replace("I18N_JS", &crate::i18n::script())
        .replace("PILL_LANG", crate::i18n::current())
}

/// The pill window's size, in logical pixels: room for the biggest card (360 × 146, when a
/// long prompt has grown it) plus its glow. Clicks pass through all of it but the card.
const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 240.0;

/// The card's place inside the pill window, in page (logical) pixels: x, y, width, height.
type CardRect = [f64; 4];

pub struct Pill {
    window: Window,
    view: WebView,
    #[cfg(windows)]
    hwnd: HWND,
    /// Where the card is while it shows, as the page last reported (None while hidden).
    card: Rc<Cell<Option<CardRect>>>,
    /// Whether the pill currently takes mouse clicks (the pointer is over the card).
    clickable: Cell<bool>,
    /// The window that had the focus before the pointer came over the card.
    #[cfg(windows)]
    focus_before: Cell<isize>,
}

impl Pill {
    /// Makes the pill window (invisible until something happens). Main thread only.
    /// `on_cancel` runs (on the main thread) when you click the pill's ×.
    pub fn new<T>(
        target: &EventLoopWindowTarget<T>,
        context: &mut WebContext,
        theme: &str,
        old: Option<&str>,
        on_cancel: impl Fn() + 'static,
    ) -> anyhow::Result<Self> {
        let builder = WindowBuilder::new()
            .with_title("Quiet Type pill")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top(true)
            .with_focused(false)
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT));
        #[cfg(windows)]
        let window = builder.with_visible(false).with_skip_taskbar(true).with_undecorated_shadow(false).build(target)?;
        #[cfg(not(windows))]
        let window = {
            // Visible from the start (the page is see-through until it has something to say):
            // showing it later could bring it to the front with the focus.
            let builder = builder.with_visible(true).with_focusable(false).with_visible_on_all_workspaces(true);
            #[cfg(target_os = "linux")]
            let builder = {
                use tao::platform::unix::WindowBuilderExtUnix;
                builder.with_skip_taskbar(true)
            };
            let window = builder.build(target)?;
            let _ = window.set_ignore_cursor_events(true);
            window
        };
        #[cfg(windows)]
        let hwnd = HWND(window.hwnd() as *mut _);
        #[cfg(windows)]
        never_take_focus(hwnd);
        place_at_bottom_centre(&window);

        let card = Rc::new(Cell::new(None));
        let page_card = card.clone();
        let builder = WebViewBuilder::new_with_web_context(context)
            .with_html(page_for(theme, old))
            .with_transparent(true)
            .with_focused(false)
            // MELLO_PILL_STATS=1 prints the pill's frame rate and drawing cost.
            // Messages from the page: the ×, where the card is, and (MELLO_PILL_STATS=1) its
            // frame rate and drawing cost.
            .with_ipc_handler(move |req| match PageMessage::read(req.body()) {
                PageMessage::Cancel => on_cancel(),
                PageMessage::Finish => crate::control::finish_now(),
                PageMessage::Card(rect) => page_card.set(rect),
                PageMessage::Stats(text) => {
                    if std::env::var_os("MELLO_PILL_STATS").is_some() {
                        println!("pill: {text}");
                    }
                }
            });
        let view = super::window::build_view(builder, &window)?;
        #[cfg(windows)]
        {
            // SAFETY: a valid window handle we own.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            Ok(Self { window, view, hwnd, card, clickable: Cell::new(false), focus_before: Cell::new(0) })
        }
        #[cfg(not(windows))]
        Ok(Self { window, view, card, clickable: Cell::new(false) })
    }

    /// True while the card shows: the main loop should then call `check_mouse` often.
    pub fn wants_mouse_checks(&self) -> bool {
        self.card.get().is_some() || self.clickable.get()
    }

    /// Lets clicks in only while the pointer is over the card, so the rest of the window
    /// never blocks the app behind it. If a click ever took the keyboard focus, it is handed
    /// straight back to the window that had it, so mello's next paste lands there.
    #[cfg(windows)]
    pub fn check_mouse(&self) {
        let over = self.card.get().is_some_and(|rect| self.pointer_over(rect));
        if over != self.clickable.get() {
            if over {
                // SAFETY: plain query.
                self.focus_before.set(unsafe { GetForegroundWindow() }.0 as isize);
            }
            set_click_through(self.hwnd, !over);
            self.clickable.set(over);
        }
        // SAFETY: plain queries; SetForegroundWindow is allowed because the pill holds it.
        unsafe {
            let now = GetForegroundWindow();
            let before = HWND(self.focus_before.get() as *mut _);
            if !now.is_invalid() && GetAncestor(now, GA_ROOT) == self.hwnd && !before.is_invalid() {
                let _ = SetForegroundWindow(before);
            }
        }
    }

    /// The pill can't take the focus here (it was made unfocusable), so only the clicks change.
    #[cfg(not(windows))]
    pub fn check_mouse(&self) {
        let over = self.card.get().is_some_and(|rect| self.pointer_over(rect));
        if over != self.clickable.get() {
            let _ = self.window.set_ignore_cursor_events(!over);
            self.clickable.set(over);
        }
    }

    #[cfg(windows)]
    fn pointer_over(&self, rect: CardRect) -> bool {
        let mut p = POINT::default();
        // SAFETY: GetCursorPos writes one POINT.
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            return false;
        }
        let Ok(origin) = self.window.inner_position() else { return false };
        let scale = self.window.scale_factor();
        inside(rect, ((p.x - origin.x) as f64 / scale, (p.y - origin.y) as f64 / scale))
    }

    #[cfg(not(windows))]
    fn pointer_over(&self, rect: CardRect) -> bool {
        let (Ok(p), Ok(origin)) = (self.window.cursor_position(), self.window.inner_position()) else { return false };
        let scale = self.window.scale_factor();
        inside(rect, ((p.x - origin.x as f64) / scale, (p.y - origin.y as f64) / scale))
    }

    pub fn show_status(&self, status: Status) {
        let call = match status {
            Status::Listening => "pill.listen()",
            Status::Working => "pill.work()",
            Status::Idle | Status::Paused => "pill.idle()",
        };
        self.run(call);
    }

    /// Another pill was picked in the app window: the silk one in `theme`, or an older one.
    pub fn set_look(&self, theme: &str, old: Option<&str>) {
        self.card.set(None);
        if let Err(e) = self.view.load_html(&page_for(theme, old)) {
            println!("Couldn't change the pill: {e}");
        }
    }

    /// The app language changed: the pill's own words follow it.
    pub fn set_language(&self, code: &str) {
        self.run(&format!("pill.lang({})", js_string(code)));
    }

    pub fn show_level(&self, level: f32) {
        self.run(&format!("pill.level({:.3})", level.clamp(0.0, 1.0)));
    }

    /// Cancelled (by Escape, or the × itself): the pill goes away.
    pub fn cancel(&self) {
        self.run("pill.cancel()");
    }

    /// Listening without the key held: a click on the pill now finishes too.
    pub fn show_hands_free(&self) {
        self.run("pill.hands()");
    }

    pub fn show_partial(&self, text: &str) {
        self.run(&format!("pill.partial({})", js_string(text)));
    }

    /// Done. `said` is what you said with the words Tidy Up left out marked, to cross them out.
    pub fn show_typed(&self, said: &[(String, bool)]) {
        self.run(&format!("pill.typed({})", serde_json::json!(said)));
    }

    pub fn show_problem(&self, text: &str) {
        self.run(&format!("pill.problem({})", js_string(text)));
    }

    /// Moves the pill back to the bottom centre (after the screen or taskbar changes).
    pub fn reposition(&self) {
        place_at_bottom_centre(&self.window);
    }

    fn run(&self, script: &str) {
        let _ = self.view.evaluate_script(script);
    }
}

/// Text as a JavaScript string, safely quoted (JSON strings are valid JavaScript).
fn js_string(text: &str) -> String {
    serde_json::Value::String(text.to_string()).to_string()
}

/// What the page can tell mello.
#[derive(Debug, PartialEq)]
enum PageMessage {
    Cancel,
    Finish,
    Card(Option<CardRect>),
    Stats(String),
}

impl PageMessage {
    /// "cancel", "finish", "card:x,y,w,h", "card:none", or anything else (a stats line).
    fn read(body: &str) -> Self {
        if body == "cancel" {
            return Self::Cancel;
        }
        if body == "finish" {
            return Self::Finish;
        }
        if let Some(rest) = body.strip_prefix("card:") {
            let n: Vec<f64> = rest.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            return Self::Card(<[f64; 4]>::try_from(n).ok());
        }
        Self::Stats(body.to_string())
    }
}

/// Is the point (page pixels) on the card, with a few pixels of grace around it?
fn inside([x, y, w, h]: CardRect, (px, py): (f64, f64)) -> bool {
    const GRACE: f64 = 4.0;
    px >= x - GRACE && px <= x + w + GRACE && py >= y - GRACE && py <= y + h + GRACE
}

/// Turns "clicks pass through" on or off.
#[cfg(windows)]
fn set_click_through(hwnd: HWND, through: bool) {
    // SAFETY: reading and writing the style bits of our own window.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let bit = WS_EX_TRANSPARENT.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if through { style | bit } else { style & !bit });
    }
}

/// Adds the "never active, clicks pass through, no taskbar button" styles.
#[cfg(windows)]
fn never_take_focus(hwnd: HWND) {
    // SAFETY: reading and writing the style bits of a window we just created.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let extra = (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW).0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | extra);
    }
}

/// A screen area in physical pixels: left, top, right, bottom.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

/// Bottom centre of the main screen's work area (the part not covered by the taskbar).
#[cfg(windows)]
fn place_at_bottom_centre(window: &Window) {
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT into the pointer we pass.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    if ok.is_err() {
        return;
    }
    let area = Area { left: area.left, top: area.top, right: area.right, bottom: area.bottom };
    let size = window.outer_size();
    let (x, y) = bottom_centre(&area, size.width as i32, size.height as i32);
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Room left at the bottom of the screen for the Dock (Mac) or a panel (Linux), in points:
/// tao can't ask for the "work area", so the pill keeps clear of the usual size.
#[cfg(not(windows))]
const BOTTOM_GAP: f64 = if cfg!(target_os = "macos") { 72.0 } else { 48.0 };

/// Bottom centre of the screen the pill is on, above the Dock or panel.
#[cfg(not(windows))]
fn place_at_bottom_centre(window: &Window) {
    let Some(screen) = window.current_monitor().or_else(|| window.primary_monitor()) else { return };
    let (pos, size) = (screen.position(), screen.size());
    let gap = (BOTTOM_GAP * screen.scale_factor()) as i32;
    let area = Area { left: pos.x, top: pos.y, right: pos.x + size.width as i32, bottom: pos.y + size.height as i32 - gap };
    let outer = window.outer_size();
    let (x, y) = bottom_centre(&area, outer.width as i32, outer.height as i32);
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Where a `w`×`h` window goes: centred, resting on the bottom of `area`.
fn bottom_centre(area: &Area, w: i32, h: i32) -> (i32, i32) {
    (area.left + (area.right - area.left - w) / 2, area.bottom - h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_quoted_safely_for_the_page() {
        assert_eq!(js_string("hello"), "\"hello\"");
        assert_eq!(js_string("a \"quote\" and </script>"), "\"a \\\"quote\\\" and </script>\"");
        assert_eq!(js_string("line\nbreak"), "\"line\\nbreak\"");
    }

    #[test]
    fn pill_sits_centred_on_the_taskbar_edge() {
        let area = Area { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(bottom_centre(&area, 380, 170), (770, 870));
        let second = Area { left: 1920, top: 0, right: 3840, bottom: 1080 };
        assert_eq!(bottom_centre(&second, 380, 170), (2690, 910));
    }

    #[test]
    fn page_messages_are_read() {
        assert_eq!(PageMessage::read("cancel"), PageMessage::Cancel);
        assert_eq!(PageMessage::read("finish"), PageMessage::Finish);
        assert_eq!(PageMessage::read("card:40,96,300,52"), PageMessage::Card(Some([40.0, 96.0, 300.0, 52.0])));
        assert_eq!(PageMessage::read("card:none"), PageMessage::Card(None));
        assert_eq!(PageMessage::read("card:1,2"), PageMessage::Card(None), "a broken rect means no card");
        assert_eq!(PageMessage::read("open: 60 frames/s"), PageMessage::Stats("open: 60 frames/s".into()));
    }

    #[test]
    fn the_pointer_counts_as_on_the_card_with_a_little_grace() {
        let card = [40.0, 96.0, 300.0, 52.0];
        assert!(inside(card, (50.0, 100.0)));
        assert!(inside(card, (37.0, 94.0)), "just outside the corner still counts");
        assert!(!inside(card, (20.0, 100.0)));
        assert!(!inside(card, (200.0, 40.0)), "the empty space above the card lets clicks through");
    }

    #[test]
    fn the_page_offers_every_call_rust_makes() {
        for blank in ["PILL_THEME", "I18N_JS", "PILL_LANG"] {
            assert!(!page_for("prism", Some("candy")).contains(blank), "{blank} is filled in the older pill");
        }
        for call in ["listen()", "level(v)", "partial(t)", "work()", "typed(", "problem(t)", "idle()", "cancel()", "hands()"] {
            assert!(PAGE.contains(call), "ui/pill.html is missing pill.{call}");
            assert!(MERCURY.contains(call), "ui/pill-mercury.html is missing pill.{call}");
        }
        for message in ["\"cancel\"", "\"finish\"", "`card:"] {
            assert!(PAGE.contains(message), "ui/pill.html never sends {message}");
        }
    }

    #[test]
    fn the_pill_wears_the_same_colours_as_the_window() {
        assert!(PAGE.contains("useTheme(\"PILL_THEME\")"), "the pill must start in the saved theme");
        // Both pages take their colours from ui/silk.js; neither keeps a list of its own.
        assert!(PAGE.contains("SILK_JS") && include_str!("../../ui/app.html").contains("SILK_JS"));
        let page = page("lagoon");
        assert!(page.contains("useTheme(\"lagoon\")") && page.contains("const SILK_THEMES"));
        for blank in ["SILK_JS", "FONT_TEXT", "I18N_JS", "PILL_LANG"] {
            assert!(!page.contains(blank), "{blank} is filled in");
        }
    }
}
