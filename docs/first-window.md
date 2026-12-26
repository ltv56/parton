# Your first window

A window with a number and two buttons. The whole program is [ui/examples/counter.rs](../ui/examples/counter.rs), about a hundred lines, and half of them make the window:

```sh
cargo run -p parton-ui --example counter
```

## The project

You need Windows and Rust 1.88 or newer. There is no release on crates.io yet, so take it from GitHub:

```toml
[dependencies]
parton-ui = { git = "https://github.com/ltv56/parton" }
windows = { version = "0.101", features = [
    "Win32_Graphics_Gdi",
    "Win32_System_LibraryLoader",
    "Win32_UI_HiDpi",
    "Win32_UI_WindowsAndMessaging",
] }
```

Parton does not hide Windows from you. The window is yours, which is why the app uses the crate `windows` too.

## What the window shows

A function makes it from the data of the app. It runs again after each change, and you never change a control yourself:

```rust,ignore
fn content(count: i32) -> Group<Id> {
    Group::row()
        .padding(24.0)
        .gap(12.0)
        .with(Label::new(format!("Count: {count}")).fill())
        .with(Button::new(Id::Less, "Less").enabled(count > 0))
        .with(Button::new(Id::More, "More").main())
}
```

`Id` is your own `enum`. It says which control is which, so each one needs another value. A label needs none.

## The loop

`Host` runs the controls in your window. `next_event` sleeps until the user did something, and returns `None` when the app should end:

```rust,ignore
while let Some(event) = host.next_event()? {
    match event {
        Event::Clicked(Id::Less) => count -= 1,
        Event::Clicked(Id::More) => count += 1,
        _ => {}
    }
    host.show(|_| content(count));
}
```

An error means that something could not be drawn. The `?` ends the app then, which is fine here. An app with something to lose can go on after it, as [ui/examples/tasks.rs](../ui/examples/tasks.rs) does.

Call `show` after every event, also after the ones you do nothing with. A long list asks for its next rows that way.

## The messages

Windows sends the mouse, the keyboard and everything else to the window procedure. Give each message to the host first, and do the rest yourself:

```rust,ignore
let host = HOST.with_borrow(Clone::clone);
if let Some(answer) = host.and_then(|host| unsafe { host.message(msg, w.0, l.0) }) {
    return LRESULT(answer);
}
```

Clone the `Rc` as above, and don't keep `HOST` borrowed during the call: Windows can call the procedure again before it returns.

Two more things that are easy to forget:

- Call `SetProcessDpiAwarenessContext` before you make the window, or Windows stretches it and the text is blurry. The size of the window is in real pixels from then on, so multiply it by the scale of the screen.
- Destroy the window before you drop the host. With the loop above that is so: it ends after `WM_DESTROY`.

## From here

- [ui/examples/controls.rs](../ui/examples/controls.rs) has every control, and a light, dark and contrast look.
- [ui/examples/tasks.rs](../ui/examples/tasks.rs) is a small app with a list, text fields, shortcuts and a file.
- [ui/examples/settings.rs](../ui/examples/settings.rs) is a settings window. It also opens dialogs of Windows.
- `cargo doc -p parton-ui --open` explains each control.
- For a picture or a chart of your own next to the controls, use `Ui` without the host, and draw with `Surface`.
