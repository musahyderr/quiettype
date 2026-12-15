# 24 · Our own title bar

Windows gives every window a white strip at the top with ‒ □ ✕. On Quiet Type's dark, starry
window that strip looked like it belonged to another program, so we turned it off and drew our
own.

## What changed

- **Windows' bar is off.** `src/app/window.rs` builds the window with `with_decorations(false)`.
  `with_undecorated_shadow(true)` keeps the soft shadow around it.
- **The page draws the bar.** `.qt-titlebar` in `ui/app.html` is a 34-pixel strip across the
  top. It is see-through, so the scene behind the window shows through it, and its three
  buttons take the theme's colours (✕ turns red on hover, as in Windows).
- **The page asks; Rust acts.** The page can't move a window by itself. It sends a message:

  | You do | The page sends | Rust does (`src/main.rs`) |
  |---|---|---|
  | Hold the mouse on the bar | `window_drag` | `drag_window()`: the window follows the mouse |
  | Double-click the bar, or □ | `window_maximize` | maximise, or restore if maximised |
  | ‒ | `window_minimize` | minimise |
  | ✕ | `window_close` | the same as Windows' close: the window goes, Quiet Type stays by the clock |

- **Edges still resize.** tao (the window library) answers Windows' "what is under the mouse?"
  question (`WM_NCHITTEST`) for windows without a frame: the invisible border just outside the
  shadow is a resize edge.

## Why messages, not a special CSS rule

Some apps mark a drag area with CSS (`app-region: drag`). That needs a WebView2 setting our
wry version doesn't switch on, so a plain message is simpler and works everywhere.

## A big window, a bigger page

Maximised on a large screen, the page used to stay its normal size, with wide empty margins.
Now a small script sets `--z` from the window's width (1 for a normal window, up to 1.55 on a
full screen), and the CSS `zoom` property scales the side menu, the page and the status line
by it. The side margin (`--gutter`) is worked out in the scaled page's own pixels, so
everything stays centred.

## Start with Windows moved into Settings

The installer used to ask about starting with Windows; with no installer pages left, the switch
lives in Settings → Listening. `src/autostart.rs` writes one value, "Quiet Type", in your own
part of the registry (`HKCU\...\CurrentVersion\Run`), which Windows reads at sign-in. It names
the program without `--open`, so Quiet Type starts by the clock without opening its window.
Turning the switch off deletes the value, and so does uninstalling. The tests check only how the
command is written: they never change this laptop's sign-in programs.

## When something goes wrong before the window opens

Without a terminal window, an error at start-up (say, the settings file can't be opened) would
leave you with nothing at all. `main` now runs the app inside `run()`; if `run()` fails, or the
main thread crashes, `console::show_problem` shows a plain Windows message box saying what went
wrong. Started from a terminal, the same text is printed there too.
