//! The pill: a small see-through window at the bottom of the screen showing what mello is
//! doing while you dictate. Its picture is a web page (`ui/pill.html`) shown by WebView2.
//!
//! **It must never take the keyboard focus.** When you let go of Right Ctrl, mello pastes
//! into whichever window has focus. If the pill took it, your words would land in the pill
//! instead of your document. So the window is:
//! - `WS_EX_NOACTIVATE`: Windows never makes it the active window;
//! - `WS_EX_TRANSPARENT` + `WS_EX_LAYERED`: mouse clicks pass straight through it;
//! - `WS_EX_TOOLWINDOW`: no taskbar button and no Alt+Tab entry;
//! - shown once with `SW_SHOWNOACTIVATE`, then always left "visible". The page itself fades
//!   in and out, so mello never calls "show window" again (which could activate it).

use tao::dpi::{LogicalSize, PhysicalPosition};
use tao::event_loop::EventLoopWindowTarget;
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, SPI_GETWORKAREA, SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SetWindowLongPtrW, ShowWindow, SystemParametersInfoW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use wry::{WebContext, WebView, WebViewBuilder};

use super::Status;

const PAGE: &str = include_str!("../../ui/pill.html");

/// The pill window's size, in logical pixels: room for the widest pill plus its glow.
const WIDTH: f64 = 380.0;
const HEIGHT: f64 = 170.0;

pub struct Pill {
    window: Window,
    view: WebView,
}

impl Pill {
    /// Makes the pill window (invisible until something happens). Main thread only.
    pub fn new<T>(target: &EventLoopWindowTarget<T>, context: &mut WebContext) -> anyhow::Result<Self> {
        let window = WindowBuilder::new()
            .with_title("mello pill")
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_always_on_top(true)
            .with_focused(false)
            .with_visible(false)
            .with_skip_taskbar(true)
            .with_undecorated_shadow(false)
            .with_inner_size(LogicalSize::new(WIDTH, HEIGHT))
            .build(target)?;
        let hwnd = HWND(window.hwnd() as *mut _);
        never_take_focus(hwnd);
        place_at_bottom_centre(&window);

        let view = WebViewBuilder::new_with_web_context(context)
            .with_html(PAGE)
            .with_transparent(true)
            .with_focused(false)
            .build(&window)?;
        // SAFETY: a valid window handle we own.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(Self { window, view })
    }

    pub fn show_status(&self, status: Status) {
        let call = match status {
            Status::Listening => "pill.listen()",
            Status::Working => "pill.work()",
            Status::Idle | Status::Paused => "pill.idle()",
        };
        self.run(call);
    }

    pub fn show_level(&self, level: f32) {
        self.run(&format!("pill.level({:.3})", level.clamp(0.0, 1.0)));
    }

    pub fn show_partial(&self, text: &str) {
        self.run(&format!("pill.partial({})", js_string(text)));
    }

    pub fn show_typed(&self, text: &str) {
        self.run(&format!("pill.typed({})", js_string(text)));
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

/// Adds the "never active, clicks pass through, no taskbar button" styles.
fn never_take_focus(hwnd: HWND) {
    // SAFETY: reading and writing the style bits of a window we just created.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let extra = (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW).0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | extra);
    }
}

/// Bottom centre of the main screen's work area (the part not covered by the taskbar).
fn place_at_bottom_centre(window: &Window) {
    let mut area = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT into the pointer we pass.
    let ok = unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    if ok.is_err() {
        return;
    }
    let size = window.outer_size();
    let (x, y) = bottom_centre(&area, size.width as i32, size.height as i32);
    window.set_outer_position(PhysicalPosition::new(x, y));
}

/// Where a `w`×`h` window goes: centred, resting on the bottom of `area`.
fn bottom_centre(area: &RECT, w: i32, h: i32) -> (i32, i32) {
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
        let area = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(bottom_centre(&area, 380, 170), (770, 870));
        let second = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        assert_eq!(bottom_centre(&second, 380, 170), (2690, 910));
    }

    #[test]
    fn the_page_offers_every_call_rust_makes() {
        for call in ["listen()", "level(v)", "partial(t)", "work()", "typed(t)", "problem(t)", "idle()"] {
            assert!(PAGE.contains(call), "ui/pill.html is missing pill.{call}");
        }
    }
}
