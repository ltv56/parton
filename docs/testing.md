# Manual testing

`cargo test` covers the drawing itself. These steps cover what needs a real desktop. Run them after a change to a surface or to an example.

## Opacity on the screen

Shows two small windows for a moment and reads the screen, so the desktop must be unlocked:

```sh
cargo test --test layered -- --ignored
```

## The ordinary window

```sh
cargo run --example window
```

- Resize it. The text wraps to the new width, and nothing flickers or stays behind.
- Maximize, minimize and restore it. The picture is complete each time.
- Drag it to a monitor with another scaling. The text gets the size that fits that monitor and stays sharp.
- Maximize it, then press `Win+Shift+Arrow` to move it to the other monitor. It fills that monitor.
- Close it. The terminal shows no error, and the exit code is 0.

## The overlay

```sh
cargo run --example overlay
```

- It appears over other windows, and the window you were typing in keeps the focus.
- The line changes every few seconds and fades in.
- It gets fainter while you drag it, also when you grab it in the middle of a fade.
- With "Animation effects" off in the settings of Windows (Accessibility, Visual effects), nothing fades.
- A click on a corner, outside the round shape, reaches the window below.
- Drag it to a monitor with another scaling. After you let go it has the new size, with its centre in the same place.
- Right-click it. It closes, the terminal shows no error, and the exit code is 0.

## Memory

A small window should stay near 10 MiB of private memory after a hundred frames, and no graphics driver should be loaded. Compare a release build before and after the change, on the same machine, at least three runs each.
