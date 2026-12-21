# Contributing

Thank you for wanting to help. Quiet Type is maintained by one person, so the process is kept
simple and careful.

## Reporting bugs and asking for features

[Open an issue](https://github.com/musahyderr/quiettype/issues/new/choose) and pick a form. A good
bug report says which system and version you use, which voice, what you did, and what happened.
Security problems go through [SECURITY.md](SECURITY.md) instead.

## Changing the code

1. **Open an issue first** for anything bigger than a typo, so we can agree on the change before
   you spend time on it.
2. **Fork the repository** and work on a branch. Nobody pushes to `main` directly, the maintainer
   included: every change arrives through a pull request.
3. **Keep the change small and focused.** One fix or feature per pull request.
4. **Run the tests** before you push: `cargo test --release`. Add a test for what you fixed.
5. **Explain the why** in the pull request, and how you checked it works.

Every pull request is built and tested on Windows, macOS and Linux by the
[build workflow](.github/workflows/build.yml), and reviewed by the maintainer
([CODEOWNERS](.github/CODEOWNERS)) before it can be merged. For a first-time contributor, the
build starts only after the maintainer approves it.

Read [`docs/learn/`](docs/learn) to see how each part works, and [`docs/LESSONS.md`](docs/LESSONS.md)
for the rules that came out of past mistakes.

## Licence of contributions

By sending a pull request, you agree that your contribution is licensed under the
[GNU General Public License v3.0 or later](LICENSE), like the rest of Quiet Type.
