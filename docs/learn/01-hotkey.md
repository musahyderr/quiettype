# Lesson 01: The hotkey: what happens when you press Right Ctrl

File: `src/hotkey.rs`. Try it: `cargo run --example hotkey_demo`.

## The idea

mello has to notice Right Ctrl **no matter which app you're in**: Notepad, Chrome, Word.
A normal program only gets the keys typed into its *own* window. So we ask Windows for a
**low-level keyboard hook**: "show me every key press on this computer before it reaches the app".

## The path of one key press

```
 you press Right Ctrl
        │
        ▼
 keyboard → Windows ──► keyboard_hook()   (our function, called by Windows)
                              │
                              ├─ KeyState::on()  "is this the talk key? is it new?"
                              │        │
                              │        └─ yes → tx.send(KeyEvent::Down) ──► channel ──► rest of mello
                              │
                              └─ CallNextHookEx()  pass the key on, so the app still gets it
```

## The code, piece by piece

### 1. Naming the key

```rust
pub const VK_RCONTROL: u32 = 0xA3;
```

Windows gives every key a number called a *virtual key code*. Right Ctrl is `0xA3` (163),
Left Ctrl is `0xA2`, F12 is `0x7B`. **Changing the talk key later is just passing a different
number**: `KeyState::new(talk_key)` and `spawn_listener(talk_key, tx)` both take it as an
input. A test, `any_key_can_be_the_talk_key`, proves F12 works the same way.

### 2. `KeyState`: turning noise into clean events

When you *hold* a key, Windows keeps re-sending "key down" about 30 times a second (that's
why holding a letter types `aaaaaaa`). We want exactly **one** `Down` and **one** `Up`. So
`KeyState` remembers one thing, `held`:

```rust
match msg {
    WM_KEYDOWN | WM_SYSKEYDOWN if !self.held => { self.held = true;  Some(KeyEvent::Down) }
    WM_KEYUP   | WM_SYSKEYUP   if  self.held => { self.held = false; Some(KeyEvent::Up) }
    _ => None,   // a repeat, or an Up we never saw go Down: ignore
}
```

- `match` is Rust's "pick the first case that fits".
- `if !self.held` is a *guard*: that case only fits when the key wasn't already held.
- `Some(...)` means "here's an event"; `None` means "nothing new".
- `SYSKEYDOWN` is what Windows sends while Alt is also held. We treat it the same.

This part has **no Windows code at all**, so the tests can feed it made-up messages and check
the answers. That's why it's split out.

### 3. Ignoring "fake" key presses

```rust
if vk != self.talk_key || injected { return None; }
```

`injected` is true when a *program* pressed the key, not a person. Later (lesson 05) mello
itself presses Ctrl+V to paste your text. We never want our own fake key presses to trigger
recording.

### 4. The hook function Windows calls

```rust
unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT
```

- `extern "system"` means "Windows will call this, using Windows' calling rules".
- `wparam` says *what* happened (down or up); `lparam` points at a `KBDLLHOOKSTRUCT`, a little
  record holding the key number (`vkCode`) and flags (like *injected*).
- `unsafe` appears because we read memory Windows hands us. Rust can't check it, so we promise
  (in a `SAFETY:` comment) that Windows guarantees it's valid.
- It **always** ends with `CallNextHookEx(...)`, so the key carries on to the app. Without it,
  Ctrl would stop working everywhere.
- It must be **fast**. If a hook takes longer than about a second, Windows silently removes it.
  So it does nothing slow: it just sends an event and returns.

### 5. The channel: how the hook talks to the rest of mello

```rust
let (tx, rx) = mpsc::channel();      // a one-way pipe
spawn_listener(VK_RCONTROL, tx)?;    // the hook thread gets the sending end
for event in rx { ... }              // the main thread waits on the receiving end
```

A **channel** is a pipe between threads: one side `send`s, the other side receives in order.
A **thread** is a separate line of work running at the same time. The hook gets its own thread
because it has to sit in Windows' *message loop* (`GetMessageW`) forever. That loop is how
Windows delivers hook calls.

### 6. Starting up safely

`spawn_listener` waits for the new thread to report "hook installed" or "refused" before it
returns. So if Windows says no, you get a clear error straight away instead of a program that
silently hears nothing.

## Try it yourself

1. `cargo run --example hotkey_demo`
2. Click into Notepad. Tap Right Ctrl, then hold it for 3 seconds. Each press should print
   exactly one `down` and one `up`, with how long you held it, and Notepad should behave normally.
3. Press **Left** Ctrl. Nothing should print.
4. Experiment: in `examples/hotkey_demo.rs`, change `hotkey::VK_RCONTROL` to `0x7B` (F12),
   run it again, and press F12.
