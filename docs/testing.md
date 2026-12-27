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

## The effect

These read the screen and its clock, so the desktop must be unlocked. The second needs Windows 11:

```sh
cargo test --test effect -- --ignored
cargo test --lib -- --ignored
```

```sh
cargo run --release -p effect-example
```

- A bar appears at the bottom of the main screen, with a soft shadow, and the window you were typing in keeps the focus.
- Move the mouse over the bar. A knob comes up, swings a little, follows the mouse and melts into the bar.
- Click it a few times, fast. The knob dips, and drops fly up, melt together where they meet, and fall back. Nothing flickers.
- A click right above the bar, or on its shadow, reaches the window below. So does a click on a drop.
- Leave it alone. The process takes no CPU time.
- Change the scaling in the settings of Windows. The bar gets the new size, and its edges and text stay sharp.
- With "Animation effects" off, the knob jumps and there are no drops.
- Lock the screen and unlock it while drops are flying. The bar is still there.
- Right-click it. It closes, the terminal shows no error, and the exit code is 0.

## The list of tasks

```sh
cargo run -p parton-ui --example tasks -- tasks.txt
```

- Write a task and press Enter, a few times. Each new one is on top, and you can go on writing.
- Tab goes through everything. In a field it selects the text, so that you can write over it.
- Choose a task. Its text and when it is for can be changed at the bottom.
- Ctrl+N, Ctrl+F, F2, Delete in the list, and Ctrl+Z do what the comment at the top of the example says, also while you write in a field, where Delete and Ctrl+Z are for its text.
- In the search field an × comes with the first letter. It deletes the text, and so does Esc. Ctrl+Z in the field
  brings the text back.
- Ctrl+C, Ctrl+V and an input method work in the fields.
- Close it and run it again. Everything is still there.

## The settings

```sh
cargo run -p parton-ui --example settings -- settings.txt
```

- Change everything once, with the mouse and with the keyboard. Each change is in the file at once.
- Choose a folder, and open the dialog again and cancel it. While a dialog is open, the window behind it can't be used, and it is still drawn when you move the dialog over it.
- Change the look, also with "System" and then in the settings of Windows. The title bar goes along.
- Make the window low. The page scrolls, and Tab brings what has the focus into view.
- Go to the other page and back, with the mouse, and with the arrow keys in the list at the left. The name of the PC is still there.
- Make the window narrow. The list at the left stays as wide as it was.
- Reset asks first. After "Yes" it is pale, because there is nothing left to reset.
- Close it and run it again. Everything is as you left it.

## Memory

A small window should stay near 10 MiB of private memory after a hundred frames, and no graphics driver should be loaded. Compare a release build before and after the change, on the same machine, at least three runs each.
