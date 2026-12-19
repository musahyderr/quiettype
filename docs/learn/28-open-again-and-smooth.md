# 28. Opening it again, and staying smooth on any PC

Files: `src/instance.rs`, `src/main.rs`, `ui/app.html`.

## Opening Quiet Type while it already runs

Only one copy of Quiet Type may run (lesson 6): two copies would both hear the key and both
type. Since 1.1.2 it starts with Windows and waits by the clock, so when you click it in the
Start menu, a second copy starts, sees the first one's lock, and has to quit.

Before, it just quit, and nothing seemed to happen. Now it first taps the running copy on the
shoulder:

- **Windows:** the running copy makes a *named event*, a tiny flag other programs can find by
  its name, and a small thread sleeps until it is raised. The second copy opens the flag by
  name, raises it and quits. The sleeping thread wakes and asks for the window to open, the
  same as choosing Open from the tray menu.
- **Mac and Linux:** the same idea with a *socket file* in the temporary folder. The running
  copy listens on it; the second copy connects once, which is the whole message.

Windows doesn't let a background program jump in front of what you're doing. The copy you
just clicked *is* allowed to, so it passes that right on (`AllowSetForegroundWindow`) before
raising the flag.

## No lag without a graphics chip

The moving background is drawn with WebGL, which normally runs on the graphics chip. On some
PCs the window can't use one (old drivers, remote desktop, a virtual machine), and then the
processor draws every frame and the whole window feels sticky, however much memory you have.

So when the window opens, Quiet Type asks for a WebGL canvas that must *not* be slow
(`failIfMajorPerformanceCaveat`) and reads which renderer it got. No canvas, or a software one
(SwiftShader, Microsoft Basic Render, llvmpipe), means Auto picks **Still**: painted once.

It also keeps watching: if the window draws fewer than 40 frames a second on Full, or 24 on
Light, three checks in a row, it steps down one level, all the way to Still. Choosing Full,
Light or Still yourself in Settings turns this off.

## Showing the window first

The saved voice has to be checked (every file compared with the one its maker published) and
loaded before it can type. For Parakeet that's about ten seconds, and it used to happen before
anything appeared, so clicking Quiet Type seemed to do nothing.

Now `main.rs` starts with a stand-in voice (`VoiceLoading`) and hands the real one to a
`load-voice` thread. The tray and window appear in about a second and a half. When the thread
is done, it sends the voice down the same channel used when you pick another voice on the
Voices page, and the worker swaps it in. The check still runs first, every start: it is never
skipped or trusted from last time.
