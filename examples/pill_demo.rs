//! Developer tool: plays the pill through every state, and checks it never steals focus.
//!
//!   cargo run --release --example pill_demo
//!
//! Click into any window (Notepad, say) within 3 seconds of starting. The pill listens (with
//! a pretend voice), works, shows typed words, then a problem. At the end it says whether
//! the window you clicked kept the keyboard focus the whole time, which it must.

use std::time::Duration;

use mello::app::Status;
use mello::app::pill::Pill;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use wry::WebContext;

#[derive(Debug)]
enum Step {
    Status(Status),
    Level(f32),
    Partial(String),
    Typed(&'static str),
    Problem(&'static str),
    Done,
}

/// The window with the keyboard focus. (Only Windows is checked: elsewhere the pill is made
/// unfocusable, so this is always the same.)
#[cfg(not(windows))]
fn foreground() -> isize {
    0
}

#[cfg(windows)]
fn foreground() -> isize {
    // SAFETY: a plain query with no arguments.
    unsafe { GetForegroundWindow() }.0 as isize
}

fn main() -> anyhow::Result<()> {
    let event_loop = EventLoopBuilder::<Step>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let data = std::env::temp_dir().join("mello-pill-demo");
    let mut context = WebContext::new(Some(data));
    let mut pill = None;
    let mut watched: Option<isize> = None;
    let mut stolen = 0u32;

    println!("Click into another window now (3 seconds)...");
    std::thread::spawn(move || {
        let send = |s| {
            let _ = proxy.send_event(s);
        };
        std::thread::sleep(Duration::from_secs(3));
        send(Step::Status(Status::Listening));
        for i in 0..60 {
            // A pretend voice: syllables rising and falling.
            let v = ((i as f32 * 0.7).sin() * (i as f32 * 0.23).sin()).abs();
            send(Step::Level(v));
            if i % 12 == 11 {
                // A preview about every 0.6 s, a few more words each time.
                let said = ["Hello", "from", "mello.", "This", "sentence", "was", "typed", "where", "your", "cursor", "was."];
                send(Step::Partial(said[..((i + 1) / 12 * 2).min(said.len())].join(" ")));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        send(Step::Status(Status::Working));
        std::thread::sleep(Duration::from_millis(1500));
        send(Step::Typed("Hello from mello. This sentence was typed where your cursor was."));
        std::thread::sleep(Duration::from_millis(4000));
        send(Step::Problem("Heard nothing: your microphone is muted in Windows."));
        std::thread::sleep(Duration::from_millis(5500));
        send(Step::Done);
    });

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => match Pill::new(target, &mut context, "prism", std::env::var("OLD_PILL").ok().as_deref(), || println!("(the × was clicked)")) {
                Ok(p) => pill = Some(p),
                Err(e) => {
                    println!("Couldn't make the pill: {e:#}");
                    *control_flow = ControlFlow::Exit;
                }
            },
            Event::UserEvent(step) => {
                let Some(p) = &pill else { return };
                let now = foreground();
                match watched {
                    None => {
                        watched = Some(now);
                        println!("Watching window {now:#x}.");
                    }
                    Some(w) if now != w => stolen += 1,
                    _ => {}
                }
                match step {
                    Step::Status(s) => {
                        println!("  {s:?}");
                        p.show_status(s)
                    }
                    Step::Level(v) => p.show_level(v),
                    Step::Partial(t) => p.show_partial(&t),
                    Step::Typed(t) => {
                        println!("  typed: {t}");
                        p.show_typed(&[])
                    }
                    Step::Problem(t) => {
                        println!("  problem");
                        p.show_problem(t)
                    }
                    Step::Done => {
                        if watched.is_none_or(|w| w == 0) {
                            println!("CAN'T TELL: Windows reports no focused window here (a sandbox or locked screen).");
                        } else if stolen == 0 && Some(foreground()) == watched {
                            println!("PASS: the focused window kept the focus the whole time.");
                        } else {
                            println!("FAIL: the focus moved {stolen} times.");
                        }
                        *control_flow = ControlFlow::Exit;
                    }
                }
            }
            _ => {}
        }
    })
}
