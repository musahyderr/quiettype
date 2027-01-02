//! The app window ("Open mello" in the tray): Home (status and your recent dictations),
//! Words (your word list, edited in two clear boxes), Model and About.
//!
//! Like the pill, it is a web page (`ui/app.html`) inside a normal window. The page asks for
//! things with small JSON messages (`Request`); Rust answers by calling `app.receive(...)` in
//! the page with a JSON object. The window is made when you open it and thrown away when you
//! close it, so mello stays light while it sits in the tray.

use serde::Deserialize;
use tao::dpi::LogicalSize;
use tao::event_loop::EventLoopWindowTarget;
use tao::window::{Icon, Window, WindowBuilder, WindowId};
use wry::{WebContext, WebView, WebViewBuilder};

const PAGE: &str = include_str!("../../ui/app.html");
/// The painter of the silk and the sky, with the four themes' colours: shared with the pill.
pub(super) const SILK: &str = include_str!("../../ui/silk.js");
/// The colour themes the page offers ("prism" is the original look).
pub const THEMES: [&str; 5] = ["prism", "candy", "lagoon", "aero", "jackdaw"];
/// The settings key remembering the colour theme.
pub const THEME_SETTING: &str = "theme";

// The site's fonts (SIL Open Font License, credited in About), built into the app.
/// The Quiet Type logo for the page (wordmark and welcome).
const LOGO: &[u8] = include_bytes!("../../ui/logo.png");
/// The logo as 32×32 RGBA pixels: the window icon and the tray icon.
pub(crate) const LOGO_32: &[u8] = include_bytes!("../../assets/logo/quiet-type-32.rgba");
const HEAD_FONT: &[u8] = include_bytes!("../../ui/fonts/hedvig-letters-serif.woff2");
const TEXT_FONT: &[u8] = include_bytes!("../../ui/fonts/schibsted-grotesk.woff2");

/// What the page can ask for. Every message the page sends is one of these.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Request {
    /// The page has loaded and wants everything it shows.
    Ready,
    /// Put this text on the clipboard (the copy button by a dictation).
    Copy { text: String },
    /// Save the word list: plain words, and fixes (what mello writes, what you want).
    SaveWords { words: Vec<String>, fixes: Vec<(String, String)> },
    /// Turn the start/stop sounds on or off.
    Sounds { on: bool },
    /// Show your words in the pill while you speak, or just the drop.
    PillWords { on: bool },
    CrossOut { on: bool },
    /// Pause or resume listening.
    Pause { on: bool },
    /// Open mello's data folder in Explorer.
    OpenFolder,
    /// Open a web page in your browser (https only).
    OpenLink { url: String },
    /// Use this colour theme (one of `THEMES`).
    Theme { name: String },
    /// Use an older pill in these colours (one of `pill::OLD_PILLS`); the window stays as it is.
    OldPill { name: String },
    /// Show mello's own words in this language (one of `i18n::LANGS`).
    AppLanguage { code: String },
    /// The window caught the new talk key (a Windows virtual-key number; 27, Esc, keeps the old one).
    SetKey { vk: u32 },
    /// Play the sound of a kept dictation (sent back to the page as a data address).
    PlayRecording { id: i64 },
    /// Save a copy of a kept dictation's sound to the Downloads folder.
    SaveRecording { id: i64 },
    /// Delete a kept dictation, its text and its sound.
    DeleteRecording { id: i64 },
    /// How you use the talk key: "either", "hold" or "toggle".
    TalkMode { mode: String },
    /// How much the background moves: "auto", "full", "light" or "still".
    Motion { choice: String },
    /// Speak this language with this voice: downloaded first if needed, then switched to.
    UseVoice { language: String, model: String },
    /// Stop the voice download under way and delete what it fetched (the × beside it).
    StopVoice,
    /// Delete a downloaded voice from this laptop (the × beside it). It may be the one in use.
    DeleteVoice { model: String },
    /// The welcome is finished.
    WelcomeDone,
    /// Open Windows' sound settings (to turn the microphone up or down).
    OpenSoundSettings,
    /// Use this microphone (`None`: Windows' default).
    SetMicrophone { name: Option<String> },
    /// Set the microphone's level in Windows, 0.0 to 1.0 (the Settings slider).
    SetMicLevel { level: f32 },
    /// "Turn it up for me": raise a quiet microphone's level in Windows.
    TurnMicUp,
    /// Close the quiet-microphone tip.
    DismissQuietTip,
    /// Wait for the next key pressed: it becomes the talk key.
    PickKey,
    /// Tidy what you say into what you meant, or type your exact words.
    Tidy { on: bool },
    /// Download the model that tidies, stop that download, or delete the model.
    GetTidy,
    /// The What's new card was closed, or got its things: never show it again.
    WhatsNewSeen,
    StopTidy,
    DeleteTidy,
    /// Go back to Right Ctrl as the talk key.
    DefaultKey,
    /// Is the microphone switched off in Windows' privacy settings? (asked when the window
    /// comes back to the front, in case you just changed it)
    MicCheck,
    /// Open Windows' microphone privacy settings (System Settings on a Mac).
    OpenMicPrivacy,
    /// Open the Mac's Accessibility list, where Quiet Type is allowed to hear the talk key.
    OpenAccessibility,
    /// Is the window really in front? (Asked now and then while its pictures move.)
    Front,
    /// How big the window's text is: "small", "medium" or "large".
    TextSize { size: String },
    /// Start Quiet Type, by the clock, when you sign in to Windows.
    StartWithWindows { on: bool },
    /// The window's own title bar (Windows' white one is turned off): move the window
    /// while the mouse is held on the bar.
    WindowDrag,
    /// The bar's buttons: minimise, maximise or restore, and close.
    WindowMinimize,
    WindowMaximize,
    WindowClose,
    /// About's "Check for updates" button.
    CheckUpdates,
    /// The Update button: download the checked update and install it.
    InstallUpdate,
    /// Settings' "Check for updates automatically" switch.
    AutoUpdates { on: bool },
}

impl Request {
    /// Reads one message from the page. Anything unknown is ignored (None).
    pub fn read(body: &str) -> Option<Request> {
        serde_json::from_str(body).ok()
    }
}

pub struct AppWindow {
    /// When the window was asked for, to report how long the page took.
    asked_at: std::time::Instant,
    window: Window,
    view: WebView,
}

impl AppWindow {
    /// Makes and shows the window. Main thread only. `on_request` gets every message the
    /// page sends.
    pub fn new<T>(
        target: &EventLoopWindowTarget<T>,
        context: &mut WebContext,
        on_request: impl Fn(Request) + 'static,
    ) -> anyhow::Result<Self> {
        let asked_at = std::time::Instant::now();
        let builder = WindowBuilder::new()
            .with_title("Quiet Type")
            .with_inner_size(LogicalSize::new(940.0, 660.0))
            .with_min_inner_size(LogicalSize::new(720.0, 520.0))
            .with_window_icon(Some(icon()))
            .with_visible(false); // shown once the page is in, so it never flashes white
        // No white Windows title bar: the page draws its own (see `.qt-titlebar` in app.html).
        // The window keeps its shadow, and its edges still resize it.
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_decorations(false).with_undecorated_shadow(true)
        };
        // On a Mac the page's bar sits under the window's own see-through title bar, so the
        // red, yellow and green buttons stay where Mac people expect them (the page hides its own).
        #[cfg(target_os = "macos")]
        let builder = {
            use tao::platform::macos::WindowBuilderExtMacOS;
            builder.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
        };
        #[cfg(target_os = "linux")]
        let builder = builder.with_decorations(false);
        let window = builder.build(target)?;
        let builder = WebViewBuilder::new_with_web_context(context)
            .with_html(page())
            .with_background_color((0x3f, 0x7c, 0xc4, 0xff))
            .with_ipc_handler(move |req| {
                if let Some(r) = Request::read(req.body()) {
                    on_request(r);
                }
            });
        let view = build_view(builder, &window)?;
        println!("  window: built in {} ms", asked_at.elapsed().as_millis());
        Ok(Self { asked_at, window, view })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Brings the window to the front (when you choose "Open mello" while it is open).
    pub fn focus(&self) {
        self.window.set_visible(true);
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    /// Shows the window once its page has its data, so it never opens half-empty.
    pub fn show(&self) {
        if !self.window.is_visible() {
            println!("  window: ready in {} ms", self.asked_at.elapsed().as_millis());
            self.window.set_visible(true);
            self.window.set_focus();
        }
    }

    /// Moves the window with the mouse, while its button is held on the page's title bar.
    pub fn drag(&self) {
        let _ = self.window.drag_window();
    }

    pub fn minimize(&self) {
        self.window.set_minimized(true);
    }

    /// Maximises, or restores a maximised window.
    pub fn toggle_maximize(&self) {
        self.window.set_maximized(!self.window.is_maximized());
    }

    /// The window you're working in right now.
    pub fn is_front(&self) -> bool {
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            // SAFETY: a plain question to Windows. (`is_focused` can be wrong when Windows
            // refused to bring the window forward.)
            let front = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
            front.0 as isize == self.window.hwnd()
        }
        #[cfg(not(windows))]
        self.window.is_focused()
    }

    /// Open and not minimized.
    pub fn is_seen(&self) -> bool {
        self.window.is_visible() && !self.window.is_minimized()
    }

    /// Sends a JSON object to the page.
    pub fn send(&self, json: &serde_json::Value) {
        let _ = self.view.evaluate_script(&format!("app.receive({json})"));
    }
}

/// Puts a page into a window. Linux's web view lives inside GTK, so it is given the window's
/// GTK box there (which also makes it work on Wayland).
pub(crate) fn build_view<'a>(builder: WebViewBuilder<'a>, window: &'a Window) -> wry::Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        match window.default_vbox() {
            Some(vbox) => builder.build_gtk(vbox),
            None => builder.build(window),
        }
    }
    #[cfg(not(target_os = "linux"))]
    builder.build(window)
}

/// The page with its fonts built in (as data addresses), so it needs no files or server.
fn page() -> String {
    PAGE.replace("FONT_HEAD", &font(HEAD_FONT))
        .replace("FONT_TEXT", &text_font())
        .replace("SILK_JS", SILK)
        .replace("I18N_JS", &crate::i18n::script())
        .replace("START_APP_LANGUAGE", crate::i18n::current())
        .replace("START_SYSTEM_NAME", crate::keymap::CURRENT.name())
        .replace("LOGO_PNG", &format!("data:image/png;base64,{}", base64(LOGO)))
}

/// A font as a data address for a page's styles.
fn font(bytes: &[u8]) -> String {
    format!("url(data:font/woff2;base64,{}) format(\"woff2\")", base64(bytes))
}

/// The font for plain text, in the window and the pill.
pub(super) fn text_font() -> String {
    font(TEXT_FONT)
}

/// The window's icon: the Quiet Type logo.
fn icon() -> Icon {
    Icon::from_rgba(LOGO_32.to_vec(), 32, 32).expect("a 32x32 RGBA image is a valid icon")
}

/// Standard base64 (with padding). Small enough to write here rather than add a crate.
pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Only plain https web pages may be opened from the window.
pub fn safe_link(url: &str) -> bool {
    url.starts_with("https://") && !url.chars().any(|c| c.is_whitespace() || c == '"' || c == '^' || c == '&')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
    }

    #[test]
    fn the_page_gets_its_fonts() {
        let p = page();
        assert!(!p.contains("FONT_"), "every font placeholder is filled");
        assert!(!p.contains("SILK_JS") && p.contains("const SILK_THEMES"), "the silk is built in");
        for t in THEMES {
            assert!(SILK.contains(&format!("  {t}: {{ name:")), "the {t} colours exist");
        }
        assert_eq!(p.matches("data:font/woff2;base64,").count(), 2);
        assert!(p.contains("app.receive") || p.contains("receive("), "the page can be answered");
    }

    #[test]
    fn requests_are_read() {
        assert_eq!(Request::read(r#"{"do":"ready"}"#), Some(Request::Ready));
        assert_eq!(Request::read(r#"{"do":"copy","text":"hi"}"#), Some(Request::Copy { text: "hi".into() }));
        assert_eq!(
            Request::read(r#"{"do":"save_words","words":["NEET"],"fixes":[["Aisha","Ayesha"]]}"#),
            Some(Request::SaveWords { words: vec!["NEET".into()], fixes: vec![("Aisha".into(), "Ayesha".into())] })
        );
        assert_eq!(Request::read(r#"{"do":"sounds","on":false}"#), Some(Request::Sounds { on: false }));
        assert_eq!(Request::read(r#"{"do":"open_folder"}"#), Some(Request::OpenFolder));
        assert_eq!(Request::read(r#"{"do":"theme","name":"candy"}"#), Some(Request::Theme { name: "candy".into() }));
        assert_eq!(Request::read(r#"{"do":"app_language","code":"ur"}"#), Some(Request::AppLanguage { code: "ur".into() }));
        assert_eq!(Request::read(r#"{"do":"motion","choice":"still"}"#), Some(Request::Motion { choice: "still".into() }));
        assert_eq!(Request::read(r#"{"do":"talk_mode","mode":"toggle"}"#), Some(Request::TalkMode { mode: "toggle".into() }));
        assert_eq!(Request::read(r#"{"do":"play_recording","id":3}"#), Some(Request::PlayRecording { id: 3 }));
        assert_eq!(Request::read(r#"{"do":"set_key","vk":81}"#), Some(Request::SetKey { vk: 81 }));
        assert_eq!(Request::read(r#"{"do":"save_recording","id":3}"#), Some(Request::SaveRecording { id: 3 }));
        assert_eq!(Request::read(r#"{"do":"delete_recording","id":3}"#), Some(Request::DeleteRecording { id: 3 }));
        assert_eq!(
            Request::read(r#"{"do":"use_voice","language":"zh","model":"sense-voice-small"}"#),
            Some(Request::UseVoice { language: "zh".into(), model: "sense-voice-small".into() })
        );
        assert_eq!(Request::read(r#"{"do":"stop_voice"}"#), Some(Request::StopVoice));
        assert_eq!(Request::read(r#"{"do":"get_tidy"}"#), Some(Request::GetTidy));
        assert_eq!(Request::read(r#"{"do":"stop_tidy"}"#), Some(Request::StopTidy));
        assert_eq!(Request::read(r#"{"do":"delete_tidy"}"#), Some(Request::DeleteTidy));
        assert_eq!(
            Request::read(r#"{"do":"delete_voice","model":"whisper-base-en"}"#),
            Some(Request::DeleteVoice { model: "whisper-base-en".into() })
        );
        assert_eq!(Request::read(r#"{"do":"welcome_done"}"#), Some(Request::WelcomeDone));
        assert_eq!(Request::read(r#"{"do":"open_sound_settings"}"#), Some(Request::OpenSoundSettings));
        assert_eq!(Request::read(r#"{"do":"set_microphone","name":null}"#), Some(Request::SetMicrophone { name: None }));
        assert_eq!(
            Request::read(r#"{"do":"set_microphone","name":"Headset"}"#),
            Some(Request::SetMicrophone { name: Some("Headset".into()) })
        );
        assert_eq!(Request::read(r#"{"do":"set_mic_level","level":0.5}"#), Some(Request::SetMicLevel { level: 0.5 }));
        assert_eq!(Request::read(r#"{"do":"turn_mic_up"}"#), Some(Request::TurnMicUp));
        assert_eq!(Request::read(r#"{"do":"dismiss_quiet_tip"}"#), Some(Request::DismissQuietTip));
        assert_eq!(Request::read(r#"{"do":"pick_key"}"#), Some(Request::PickKey));
        assert_eq!(Request::read(r#"{"do":"default_key"}"#), Some(Request::DefaultKey));
        assert_eq!(Request::read(r#"{"do":"pill_words","on":false}"#), Some(Request::PillWords { on: false }));
        assert_eq!(Request::read(r#"{"do":"cross_out","on":true}"#), Some(Request::CrossOut { on: true }));
        assert_eq!(Request::read(r#"{"do":"mic_check"}"#), Some(Request::MicCheck));
        assert_eq!(Request::read(r#"{"do":"open_mic_privacy"}"#), Some(Request::OpenMicPrivacy));
        assert_eq!(Request::read(r#"{"do":"open_accessibility"}"#), Some(Request::OpenAccessibility));
        assert_eq!(Request::read(r#"{"do":"text_size","size":"large"}"#), Some(Request::TextSize { size: "large".into() }));
        assert_eq!(Request::read(r#"{"do":"start_with_windows","on":true}"#), Some(Request::StartWithWindows { on: true }));
        assert_eq!(Request::read(r#"{"do":"window_drag"}"#), Some(Request::WindowDrag));
        assert_eq!(Request::read(r#"{"do":"window_minimize"}"#), Some(Request::WindowMinimize));
        assert_eq!(Request::read(r#"{"do":"window_maximize"}"#), Some(Request::WindowMaximize));
        assert_eq!(Request::read(r#"{"do":"window_close"}"#), Some(Request::WindowClose));
        assert_eq!(Request::read(r#"{"do":"format_disk"}"#), None);
        assert_eq!(Request::read("not json"), None);
    }

    #[test]
    fn only_https_links_open() {
        assert!(safe_link("https://github.com/k2-fsa/sherpa-onnx"));
        assert!(!safe_link("http://example.com"));
        assert!(!safe_link("file:///C:/Windows/System32/calc.exe"));
        assert!(!safe_link("https://x.com\" & calc"));
    }
}
