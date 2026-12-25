# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/). While the version is 0.x, a new minor version can break the API.

## Unreleased

### Added

- `Surface` draws opaque windows with Direct2D on the CPU, without a graphics driver.
- `LayeredSurface` draws windows with see-through parts, and fades them.
- `Motion` moves a number to a target over time, for fades and slides. It can change its target halfway without a jerk.
- `animations_enabled` tells whether the user leaves animations on in Windows.
- Two examples: an ordinary window and an overlay.
