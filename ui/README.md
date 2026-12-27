# parton-ui

Controls for native Windows apps in Rust, drawn with [Parton](https://github.com/ltv56/parton): buttons, switches, checkboxes, pickers, sliders, menus, text fields, long lists and more. No browser, and no graphics driver to load.

![Two windows: settings with a text field, a menu, switches and a slider, and a list of tasks](https://raw.githubusercontent.com/ltv56/parton/HEAD/docs/controls-light.png)

You make the window and hand its messages to a `Host`. A function says what is in the window, and runs again after each change:

```rust
use parton_ui::{Button, Event, Group, Host, Label};

#[derive(Clone, PartialEq)]
enum Id {
    Less,
    More,
}

fn content(count: i32) -> Group<Id> {
    Group::row()
        .padding(24.0)
        .gap(12.0)
        .with(Label::new(format!("Count: {count}")).fill())
        .with(Button::new(Id::Less, "Less").enabled(count > 0))
        .with(Button::new(Id::More, "More").main())
}

fn run(host: &Host<Id>) -> windows::core::Result<()> {
    let mut count = 0;
    host.show(|_| content(count));
    while let Some(event) = host.next_event()? {
        match event {
            Event::Clicked(Id::Less) => count -= 1,
            Event::Clicked(Id::More) => count += 1,
            _ => {}
        }
        host.show(|_| content(count));
    }
    Ok(())
}
```

- It follows the light, dark or contrast theme of Windows, or takes colours of your own.
- Text fields are edit controls of Windows, so input methods work.
- Screen readers find the controls, through [AccessKit](https://github.com/AccessKit/accesskit).

[Your first window](https://github.com/ltv56/parton/blob/HEAD/docs/first-window.md) goes through the whole program. It needs Windows and Rust 1.88 or newer. It is tested on Windows 11, not yet on Windows 10.
