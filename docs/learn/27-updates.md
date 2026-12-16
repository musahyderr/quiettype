# 27. Updates from inside Quiet Type

Until 1.0.1, the only way to get a new Quiet Type was to download it again from the website.
From 1.1.0, Quiet Type can update itself: About → **Check for updates**, then **Update**. It
also checks by itself once a day (Settings → Updates → *Check for updates automatically*).

The hard part isn't downloading a file. It's making sure the file really came from us. An app
that installs whatever a web page points at would let anyone who took over that page, or the
GitHub account, push a fake Quiet Type onto every computer. So every update must be **signed**,
and Quiet Type checks that signature before it installs anything.

## The idea: a lock only one person can close

A signature uses a **key pair** (ed25519, the same kind SSH and many app updaters use):

- The **private key** makes signatures. Only the owner has it, on their own computer, locked
  with a password. It never goes into the repository.
- The **public key** checks signatures. It is built into Quiet Type
  (`src/update/update-key.pub`, 64 hex characters). Anyone can see it; it can't sign.

A signature on a file says: "the file called *this name*, *this many bytes* long, with *this*
SHA-256 fingerprint, is one I published." Change one byte of the file and the fingerprint
changes, so the signature no longer fits. Make a signature with any other key and it doesn't
fit either. Nobody can make a fitting signature without the private key.

## What a release holds

CI builds the three packages as before, then signs them on a tag build:

| File | What it is |
|---|---|
| `QuietType-1.1.1-x64-setup.exe` | Windows installer |
| `QuietType-1.1.1-mac-arm64.dmg` | Mac disk image |
| `quiet-type_1.1.1_amd64.deb` | Linux package |
| `quiet-type-update.json` | the **release list**: the version, and each package's size and fingerprint |
| `*.sig` | one signature next to **every** file above (and next to `SHA256SUMS.txt` and the notices) |

## What Quiet Type checks, in order

1. It asks `api.github.com/repos/musahyderr/quiettype/releases/latest` what the newest release
   is. That's one plain HTTPS request: no account, no cookies, no ID, nothing about you or what
   you say. It is written in the privacy log ("update check"), like voice downloads.
2. The release's version must be **newer** than the one running (`1.10.0` is newer than `1.9.9`;
   `1.1.0` is newer than `1.1.0-beta`). Drafts and test releases are ignored.
3. It downloads the release list and its signature. The signature must fit the **built-in key**.
4. The signed list must name **the same version** as the release. So an old, genuinely signed
   list can't be passed off as a new release to make you "update" to an old version.
5. It finds this computer's package in the list. Its size must match, and its own `.sig` must fit.
6. It downloads the package (carrying on after a dropped connection, like voices do) and checks
   its fingerprint against the **signed** list, never against anything the web page says.
7. Just before installing, it checks the file's fingerprint and signature once more.

Any "no" anywhere means nothing is installed. A daily check that fails (offline, GitHub down)
says nothing at all. Only a check you start by hand tells you it couldn't reach GitHub.

Files are only ever downloaded from `github.com/musahyderr/quiettype/releases/download/…`.

## How each system installs it

- **Windows:** the new installer runs silently (`/VERYSILENT /SUPPRESSMSGBOXES /NORESTART
  /RELAUNCH=1`). It closes Quiet Type, replaces it, and opens the new one (the installer's
  `Relaunch` check, `installer/quiet-type.iss`). Your voices, history and settings stay.
- **Mac:** Quiet Type opens the disk image, copies the new app next to the one in Applications,
  closes, swaps the two and opens the new one. If the swap fails half way, the old one is put back.
  If it can't write there (it's running from the disk image, or macOS moved it somewhere
  read-only), it shows the checked disk image in Finder and asks you to drag it over yourself.
  Because Quiet Type isn't signed by Apple, macOS may ask you to tick it again under
  Accessibility after an update. The About page says so before you press Update.
- **Linux:** Quiet Type asks the system to install the `.deb` through `pkexec`, which shows a
  password window. As the administrator, it first copies the file somewhere only the
  administrator can change, checks its fingerprint there once more, and installs that copy. Then it closes and the new one opens. Without that (no pkexec, or
  Quiet Type wasn't installed from the `.deb`), it shows the checked file to double-click.

## The key: making it, keeping it

Run once, in your own terminal, from the repository folder:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\new-update-key.ps1 -KeyFile "$HOME\Documents\Quiet Type key\quiet-type-update.key"
```

It asks for a password (at least 14 characters, twice, hidden), saves the locked private key to
that file, and writes the public key into `src/update/update-key.pub`. Then:

1. **Back up** the key file to a USB stick kept somewhere safe.
2. **Save the password** in your password manager.
3. **Give GitHub both** as repository secrets (next section).
4. **Commit** `src/update/update-key.pub`.

If you **lose** the key or its password, no update can be signed again: everyone would have to
download the next Quiet Type by hand once (a version with a new key). If someone **steals** both,
they could sign a fake update, so treat it like a bank password. `check-private.ps1` refuses to
commit any `.key` file or anything that looks like a key file.

The private key file is text: a header, the public key, a random salt, and the private key
mixed with a long hash of your password (PBKDF2, 600,000 rounds). Without the password the file
is useless; with a wrong password the tool says so instead of signing garbage.

## The GitHub secrets

CI signs releases on GitHub's computers, so it needs the key and the password as **repository
secrets**. GitHub keeps them encrypted, hides them in logs, and gives them only to the release
job. With the GitHub command line (`gh`):

```powershell
Get-Content -Raw "$HOME\Documents\Quiet Type key\quiet-type-update.key" | gh secret set QT_UPDATE_KEY --repo musahyderr/quiettype
gh secret set QT_UPDATE_KEY_PASSWORD --repo musahyderr/quiettype
```

The second one asks for the password. Or on the website: the repository → **Settings** →
**Secrets and variables** → **Actions** → **New repository secret**, once for `QT_UPDATE_KEY`
(paste the whole key file) and once for `QT_UPDATE_KEY_PASSWORD`.

Without these secrets a tag build stops before making the release: an unsigned release would
be refused by every Quiet Type from 1.1.0 on.

## The tool: `tools/update-key`

A small separate program (so signing doesn't need the whole app built). It compiles the app's
own `src/update/sign.rs` and `manifest.rs`, so the code that signs and the code that checks are
the same code. It refuses to sign with any key except the one built into Quiet Type.

```
update-key new <file>            make a key (the script does this)
update-key sign <version> <dir>  sign a release folder (CI does this)
update-key verify <dir>          check every signature in a folder
```

## Libraries

None new. ed25519, PBKDF2 and the random numbers come from `aws-lc-rs`, which Quiet Type
already uses for its secure connections (through ureq and rustls). `Cargo.lock` only gained the
line saying mello uses it directly.

## What was checked, and what waits for a real update

Checked by tests (no internet): version comparison; signatures accepted, and refused for a
changed file, a renamed file, another key, a damaged or missing signature; a wrong password;
an older or equal version; an old signed list in a new release; files from anywhere but our
releases; GitHub's answer read carefully. A throwaway key signed and checked a pretend release
with the real tool, exactly as CI will. One test (off by default, `MELLO_NET_TESTS=1`) reads
the real GitHub answer.

Only the first real update (1.1.0 → 1.1.1) can show the last steps: the Windows installer
relaunching, the Mac swap, and the Linux password window, on real computers.

Copies of 1.0.1 have no updater, so they move to 1.1.0 by hand, once.
