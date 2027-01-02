//! Block 14: the app you see. The tray icon, the pill and the app window all live on the main
//! thread, inside one window "event loop". The other threads tell them what is happening by
//! sending an `AppEvent`.

pub mod pill;
pub mod sound;
pub mod tray;
pub mod window;

use std::sync::Arc;

/// What mello is doing, shown by the tray icon (and the pill).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Waiting for you to hold the key.
    Idle,
    /// Recording while you hold the key.
    Listening,
    /// The model is turning your recording into text.
    Working,
    /// Paused from the tray menu: the key does nothing.
    Paused,
}

impl Status {
    /// Words for the tray tooltip.
    pub fn describe(self) -> String {
        crate::i18n::t(match self {
            Status::Idle => "Quiet Type: ready. Hold your talk key and speak",
            Status::Listening => "Quiet Type: listening",
            Status::Working => "Quiet Type: writing it down",
            Status::Paused => "Quiet Type: paused",
        })
    }
}

/// Everything the other threads tell the main thread.
#[derive(Debug, Clone, PartialEq)]
pub enum AppEvent {
    Status(Status),
    /// How loud you are right now, 0.0 to 1.0 (for the pill).
    Level(f32),
    /// The microphones plugged in now (for the window).
    Mics(serde_json::Value),
    /// It listens without the key held: a second press (or a click on the pill) finishes.
    HandsFree,
    /// Text that was just typed.
    /// With your words, each with `true` if Tidy Up left it out; empty when none is to be shown.
    Typed(Vec<(String, bool)>),
    /// The model behind "Tidy Up" is ready, or couldn't start (the window shows it).
    TidyState,
    /// What you've said so far, while you're still speaking.
    Partial(String),
    /// You clicked the pill's × or pressed Escape: drop the recording or the result that's
    /// on its way.
    Cancel,
    /// Something you should know about ("your microphone is muted").
    Problem(String),
    /// A tray menu item was clicked.
    Menu(MenuChoice),
    /// The app window asked for something.
    Window(window::Request),
    /// A dictation was saved to your history (the app window shows it).
    Saved,
    /// How loud the last dictation was: its loudest moment (raw) and the verdict on it.
    Heard { peak: f32, verdict: crate::audio::capture::MicVerdict },
    /// Several dictations in a row were quiet: give the one-time tip.
    QuietTip,
    /// How a voice you chose is coming along: "download" (with bytes), "check" (fingerprint
    /// and a timing run), "ready", or "error" (with what went wrong).
    Voice { stage: &'static str, done: u64, total: u64, detail: String },
    /// A voice was deleted (or, if not `ok`, couldn't be).
    VoiceDeleted { model: String, ok: bool },
    /// The chosen voice is loaded and in use.
    VoiceReady { language: String, model: &'static str, device: &'static str },
    /// How an update check or install is going (block 27), for the About page.
    Update(serde_json::Value),
}

/// The tray menu's items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuChoice {
    Open,
    /// "Update to 1.2.2": opens the window at the update.
    Update,
    PauseOrResume,
    /// Turn the start/stop sounds on or off.
    Sounds,
    Quit,
}

/// How a thread sends an `AppEvent` to the main thread. A plain function, so code that
/// sends events can be tested without any windows.
pub type Notify = Arc<dyn Fn(AppEvent) + Send + Sync>;

/// A `Notify` that throws events away (for tests and tools).
pub fn notify_nobody() -> Notify {
    Arc::new(|_| {})
}
