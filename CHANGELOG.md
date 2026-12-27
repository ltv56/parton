# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). While the version is 0.x, a new minor version can break the API.

## Unreleased

### Added

- `Surface` draws opaque windows with Direct2D on the CPU, without a graphics driver. With `draw_part` it draws only one part, which takes less time.
- `LayeredSurface` draws windows with see-through parts, and fades them.
- `Motion` moves a number to a target over time, for fades and slides. It can change its target halfway without a jerk, and swing or wobble like a `Spring`. It goes there at once when the user turned animations off in Windows.
- `animations_enabled` tells whether the user leaves animations on in Windows.
- `EffectSurface` runs a pixel shader of the app on the CPU, only where its shapes are, and lets the app draw text over it.
- `parton-shader` compiles such a shader in the build script of the app.
- `FrameTimer` tells an app when to draw the next frame, without a thread.
- `parton-ui`, a crate of its own for controls. It starts with a button, for the mouse
  and the keyboard, in light, dark, and the contrast themes of Windows, and screen
  readers can use it. `Group` puts controls in rows and columns, and a `Label` next to a
  button goes on in the next line, or ends in "…", so the button stays whole. A `Group`
  can be on a card with a soft shadow, and can have a `width` of its own. With `scroll`
  it takes the height that is left, and the rest scrolls, with the wheel, a bar and the keyboard. A `Switch` is on or off,
  and a `Checkbox` has a text. In a `Picker` one of a few choices is chosen. A `Slider`
  is for a number. `Progress` tells how much is done, or only that something is going on.
  A `Field` is for text, in one line
  or several, for a password, or for a search with a button that clears it: `Fields` puts an edit control of Windows into it, so
  input methods work. A button can have a tip. With `enabled(false)` controls are pale,
  or have the grey of a contrast theme, and are out of reach. `Ui::list` is for many
  rows, of which only those that can be seen are made, and the user can choose one. A
  `Menu` is for one of many: `Menus` opens its list in a window of its own, which comes
  out of the button. A button can
  have an `Icon` from the font of Windows. A `Picture` shows an `Image`, which comes
  from a file or from pixels. `Ui::stale` tells which part of the window is out of date,
  so a frame draws only that. With `Theme::flowing`, parts that move leave a drop
  behind, and the value of a slider comes out of its knob. A `Host` runs all of it in a
  window of the app: it takes the messages, and its `next_event` tells what the user did,
  which includes keys for shortcuts.
- Seven examples: an ordinary window, an overlay, an effect, a button that counts, all
  controls, and two small apps, for things to do and for settings. A guide goes through the one that counts.
