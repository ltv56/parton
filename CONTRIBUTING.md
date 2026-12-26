# Contributing

Parton is at an early stage and its scope is narrow on purpose: a part is added only when two real apps already need it. Please open an issue before you write code for something new. Bug reports and fixes are welcome.

## Set up

Windows, with Rust 1.88 or newer, only `parton` itself builds with 1.85. CI runs these on every pull request, and the tests on 32-bit Windows too:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo doc --workspace --no-deps --locked
cargo test --workspace --locked
```

The tests compare the pixels of memory bitmaps and use hidden windows, so nothing shows up on the screen and no GPU is needed. What needs a real desktop is in [docs/testing.md](docs/testing.md).

When a dependency changes, and once a week, CI also runs [`cargo deny check`](https://github.com/EmbarkStudios/cargo-deny). It looks for known holes, and for licences that are not in `deny.toml`.

## Rules for the code

- The app owns the window, the message loop and its data. Parton starts no threads and no timers.
- No type of the `windows` crate in the public API. Handles are raw pointers, and `as_interface` gives access to COM objects.
- Never hold a `RefCell` borrow or a lock across a call that can send a window message, such as `SetWindowPos`.
- Return errors to the app. Don't print or ignore them.
- Every `unsafe` block says why it is safe.
- Memory use matters: measure it before and after a change to drawing.
- Write the code yourself. Ideas from other projects are fine, copied or translated code is not.

## Pull requests

- Branch from `dev` and open the pull request against `dev`.
- One behavior per commit, together with its test. Each commit builds and passes the tests.
- Commit messages follow `type: short summary`, with `feat`, `fix`, `test`, `docs`, `refactor`, `ci` or `chore`.
- A test must fail without the change it covers.
