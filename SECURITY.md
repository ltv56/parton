# Security

## Reporting a problem

Please don't open a public issue for it. Use [Report a vulnerability](https://github.com/ltv56/parton/security/advisories/new) instead, only the maintainer sees that.

Say what an attacker could do, which version or commit you used, and how to see the problem, best with a small program. One person looks after Parton, so an answer can take some days. The fix and your report become public together, with your name if you want.

## Which versions get fixes

Nothing is released yet, so fixes go to the `dev` branch. After the first release, the newest version gets them.

## What counts

- Safe functions of Parton that can break memory, for example by reading outside of a buffer.
- A window message, a file or a text from somebody else that makes an app with Parton run code or show something private.
- A dependency with a known problem that Parton makes reachable.

An effect that keeps the CPU busy does not count. A shader is a program, so use only your own. [The README](README.md#security) says what else Parton does and does not do.
