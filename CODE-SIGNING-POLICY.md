# Code signing policy

Quiet Type's Windows installer and program are built from this repository by
[GitHub Actions](.github/workflows/build.yml). Nothing that is released is built on a personal computer.

## Who does what

- **Committers and reviewers:** [musahyderr](https://github.com/musahyderr)
- **Approvers:** [musahyderr](https://github.com/musahyderr)

Every release is approved by hand before it is signed. All team members sign in to GitHub with
two-factor authentication.

## Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it.

The only network use is downloading a voice that the user picks (from Hugging Face or GitHub).
Each downloaded file is checked against a fingerprint built into the program, and every trip online
is logged on the user's computer. Speech, text and history never leave the computer.
