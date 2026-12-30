<p align="center"><img src="packaging/icon-256.png" width="160" alt="A tired green blob dripping out of a crop frame"></p>

<h1 align="center">SloppCrop</h1>

<p align="center"><b>100% AI slop. 0% artisanal. Takes screenshots anyway.</b></p>

An AI wrote this. The human said "make it, make no mistakes", then "make it faster", then "it needs a slime". That was the whole design process. Mistakes were made.

![SloppCrop's editor, with arrows and scribbles on a gardening plan](docs/editor.png)

## What does it do?

It takes screenshots. Then:

- **It crops them.** It's in the name. We had to.
- **It edits them.** Arrows, boxes, numbers, blur, a spotlight, text in Comic Sans if you must, and a pen for the squiggle that explains everything.
- **It copies them,** all by itself, the moment you take them, and again when you change them. Paste away into a chat nobody reads.
- **It saves them,** so you can never find them again.

## What does it not do?

What did you expect? The goal was a simple screenshot tool. This is one.

No account, no cloud, no subscription, no "assistant" that wants to summarize your screenshot. The AI has already done enough.

## Questions nobody asked

**Is it any good?** It has tests, and they pass. The AI wrote those too.

**Can I hide a password with blocks or blur?** Use the filled box. Blocks and blur can sometimes be undone. Slop is forever.

**Why does the slime look tired?** It has read the code.

**Something broke!** Sounds right. Open an issue.

**Does it phone home?** Once a day it asks GitHub whether there is newer slop. It sends nothing about you or your pictures, and you can turn it off in Preferences.

## Install

Get the file for your computer from the project's **Releases** page.

| | File | |
|---|---|---|
| Windows 10 and 11 | `…-windows-setup.exe` | Needs no administrator password. Not signed, so Windows may warn: **More info → Run anyway**. |
| Mac, macOS 11 and later | `…-mac.dmg` | Drag SloppCrop to Applications. Not notarized, so macOS blocks the first start: allow it under **System Settings → Privacy & Security**. SloppCrop then asks for **Screen Recording**, and asks again after an update. |
| Debian, Ubuntu | `…-linux-amd64.deb` | `sudo apt install ./SloppCrop-….deb` |
| Other Linux | `…-linux-x86_64.tar.gz` | Unpack and run `./install.sh`. |

Updates: when there is a new version, an **Update** button appears at the top. On Windows one click does everything. On Mac and Linux it opens the download page, because we are lazy too.

## Build

`cargo run --release` starts it and `cargo test --release` tests it. Installers end up in `dist`:

- Windows: `pwsh packaging/windows.ps1` (needs [Inno Setup 6](https://jrsoftware.org/isinfo.php))
- Mac: `sh packaging/mac.sh`
- Linux: `sh packaging/linux.sh`

## Release

Set the new `version` in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, commit, then:

    git tag v0.1.0
    git push origin main v0.1.0

GitHub builds all three and publishes them.

## Small print

A hobby project, provided as is and without any warranty. Not affiliated with, endorsed by or based on the code of any other screenshot tool. The open-source packages it is built with are listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
