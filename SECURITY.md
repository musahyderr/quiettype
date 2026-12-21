# Security

## Reporting a problem

If you find a security problem in Quiet Type, please **don't open a public issue**. Report it
privately instead:
[Security → Report a vulnerability](https://github.com/musahyderr/quiettype/security/advisories/new).
Only the maintainer can see the report.

Please include what you found, the version (About in the app) and system you used, and the steps
to show it. You'll get a reply within a week. Once a fix is released, the report can be published
with credit to you, if you want it.

## Supported versions

Only the [latest release](https://github.com/musahyderr/quiettype/releases/latest) gets fixes.
Quiet Type updates itself from inside the app (About → Check for updates).

## What is protected, and how

- **Releases** are built only by [GitHub Actions](.github/workflows/build.yml) from this
  repository, and published by hand. See the [code signing policy](CODE-SIGNING-POLICY.md).
- **Updates** are signed with the Quiet Type update key. The app checks every signature against the
  public key built into it ([`src/update/update-key.pub`](src/update/update-key.pub)) and refuses
  anything unsigned or changed.
- **Voices** are checked against a SHA-256 fingerprint built into the app before they are used.
- **Your speech** never leaves your computer; see [Privacy, in detail](README.md#privacy-in-detail).
