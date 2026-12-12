<h1 align="center">
  <img src="twome_colored.svg" alt="" width="80" height="80"><br>
  Twome
</h1>

<p align="center">A Markdown writing app for Linux that keeps your work in local files.</p>

<p align="center">
  <a href="https://twdoor.github.io/twome/">Website</a> ·
  <a href="https://twdoor.github.io/twome/guide.html">Documentation</a> ·
  <a href="https://github.com/twdoor/twome/releases/latest/download/Twome-x86_64.AppImage">Download for Linux</a> ·
  <a href="https://github.com/twdoor/twome/releases">Releases</a>
</p>

[![A wiki entry for Lake Orin open beside a chapter of The Far Shore in Twome](docs/assets/split.webp)](https://twdoor.github.io/twome/#features)

Twome (pronounced *tome*) opens a folder of Markdown files as a **vault**. Write chapters, rearrange an outline, and keep notes about characters and places beside your draft. Twome saves edits directly to the files in that folder, so you can open them in any text editor.

## Install

On **x86-64 Linux**, run this command as your regular user to install or update to the latest stable release.

```sh
curl -fsSLo install.sh https://github.com/twdoor/twome/releases/latest/download/install.sh && sh install.sh
```

The [installer](install.sh) uses `curl`, `flock`, and `sha256sum`. It verifies the download, installs Twome in `~/.local/bin`, and adds it to your application menu. To install a specific release, pass its tag to the downloaded script with `sh install.sh v0.6.0`.

For portable use, download [Twome-x86_64.AppImage](https://github.com/twdoor/twome/releases/latest/download/Twome-x86_64.AppImage), make it executable, and run it. The AppImage supports Wayland and X11. See [installation and updates](https://twdoor.github.io/twome/guide.html#install) for FUSE troubleshooting and desktop integration.

## Start writing

1. Choose **Add vault → Open folder** to use an existing project, or **New vault** to start one.
2. Select **New text** on the overview, give your draft a title, and press **Enter**.
3. When you need another chapter, create a **New manuscript** and use **Chapters → Attach file** to bring in your draft.

Press **Ctrl+Space** anywhere in the app to find a document or command. If `~/.local/bin` is on your `PATH`, you can open a vault directly with `twome "/path/to/your/vault"`.

## Explore Twome

| Guide | What you can do |
| --- | --- |
| [Manuscripts](https://twdoor.github.io/twome/guide.html#manuscripts) | Read the whole book in one scroll while keeping a separate file for each chapter. |
| [Outlines](https://twdoor.github.io/twome/guide.html#outlines) | Plan scenes, link them to chapters, and try a new order before applying it to the draft. |
| [Wikis and links](https://twdoor.github.io/twome/guide.html#wiki) | Give characters and places their own pages. Follow links back to the scenes where they appear. |
| [Split view](https://twdoor.github.io/twome/guide.html#navigation) | Keep a map, research note, or second draft open beside your manuscript. |
| [Daily goals](https://twdoor.github.io/twome/guide.html#progress) | Track words written, focused time, and writing streaks for each vault. |
| [Local templates](https://twdoor.github.io/twome/guide.html#templates) | Create reusable character sheets or research notes with editable fields. |

The [full reference](REFERENCE.md) covers file formats, shortcuts, template plugins, themes, and more. You can also browse the [default settings](config/config.toml) and the [character sheet example](examples/plugins/character-sheet).

## Build from source

Twome uses Rust, GPUI, and Ely. On Linux, install Rust 1.95 or later, a C compiler, `pkg-config`, and the Fontconfig, FreeType, Wayland, and xkbcommon development libraries. Running the app requires a working graphics driver.

```sh
cargo run --locked
cargo run --locked -- "/path/to/writing folder"
cargo test --locked
```

For X11 support, install the XCB and xkbcommon-x11 development libraries and enable the `x11` Cargo feature. To build a release binary with X11 support and register it in your application menu, run the following commands.

```sh
cargo build --locked --release --features x11
install -Dm755 target/release/twome "$HOME/.local/bin/twome"
"$HOME/.local/bin/twome" --install-desktop
```

### Preview the website

GitHub Pages publishes [docs/](docs/) from `main`. The site uses static HTML, CSS, and JavaScript. To preview changes at [localhost:8000](http://localhost:8000/), run this command from the repository root.

```sh
python3 -m http.server 8000 --bind 127.0.0.1 --directory docs
```

### Publish a release

Set the version in [Cargo.toml](Cargo.toml), update `Cargo.lock`, and push a matching Git tag such as `v0.6.0`. The [release workflow](.github/workflows/release.yml) builds and tests Twome, then publishes the AppImage, checksum, and installer. Tags such as `v0.7.0-rc.1` publish prereleases.

To package locally, run `scripts/build-appimage.sh target/release/twome APPIMAGETOOL RUNTIME dist` with the x86-64 appimagetool and runtime pinned in the workflow. Packaging uses `patchelf` and `desktop-file-validate`.
