//! Try block 1 on its own:  cargo run --example hotkey_demo
//! Press and hold Right Ctrl anywhere. Press Ctrl+C in this window to stop.

use std::sync::mpsc;
use std::time::Instant;

use mello::hotkey::{self, KeyEvent};

fn main() -> anyhow::Result<()> {
    let (tx, rx) = mpsc::channel();
    let _listener = hotkey::spawn_listener(hotkey::VK_RCONTROL, tx)?;
    println!("Listening. Hold Right Ctrl in any app (Ctrl+C here to stop).");

    let mut pressed_at = Instant::now();
    for event in rx {
        match event {
            KeyEvent::Down => {
                pressed_at = Instant::now();
                println!("Right Ctrl down");
            }
            KeyEvent::Escape => println!("Escape"),
            KeyEvent::Chord => println!("(another key with Right Ctrl)"),
            KeyEvent::Up => println!("Right Ctrl up   (held {} ms)", pressed_at.elapsed().as_millis()),
        }
    }
    Ok(())
}
