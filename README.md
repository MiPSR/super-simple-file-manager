# Super Simple File Manager

A small native file manager for browsing folders and opening files.
Written in Rust with [Rune](https://github.com/anomalyco/rune), packaged for NixOS.

A hideable places panel on the left, a toolbar with history and an address bar on
top, an icon grid or a detail list in the middle, and a status bar with item
counts, free space and a zoom slider for the icon view.

## Features

- Back / forward history, parent folder and refresh.
- Editable address bar: type a path and press Enter.
- Star the current folder to pin it in the places panel (kept in
  `$XDG_CONFIG_HOME/ssfm/places`).
- Icon view with a zoom slider, or a detail list with size and modification time.
- Image thumbnails through Rune. Video thumbnails through
  [ffmpegthumbnailer](https://github.com/dirkvdb/ffmpegthumbnailer) when it is on
  `PATH`; without it, videos keep their icon.
- Hidden files are counted in the status bar and toggled with `Ctrl+H`.
- Double-click a folder to enter it, or a file to open it in its default app.

## Install

Add this repository as a flake input:

```nix
super-simple-file-manager.url = "github:MiPSR/super-simple-file-manager";
```

Then use the package, for example in `environment.systemPackages`:

```nix
inputs.super-simple-file-manager.packages.x86_64-linux.default
```

Or import the overlay:

```nix
nixpkgs.overlays = [ inputs.super-simple-file-manager.overlays.default ];
environment.systemPackages = [ pkgs.ssfm ];
```

Optional video thumbnails need `ffmpegthumbnailer` installed too:

```nix
environment.systemPackages = [ pkgs.ffmpegthumbnailer ];
```

## Run

```sh
nix run github:MiPSR/super-simple-file-manager
```

`ssfm [folder]` starts in that folder (or in `$HOME`).

## Keys

| Key | Action |
| --- | --- |
| `Enter` | Open the selected item |
| `Backspace` | Parent folder |
| `Up` / `Down` / `Left` / `Right` | Move the selection |
| `Escape` | Clear the selection |
| `Ctrl+H` | Show / hide dotfiles |
| `Ctrl+L` | Focus the address bar |
| `Ctrl+R` | Refresh |
| `Ctrl+B` | Show / hide the places panel |

## Development

```sh
nix develop
cargo test
cargo run
```

The flake's devShell carries the Rust toolchain, the Wayland/Vulkan libraries Rune
needs and `ffmpegthumbnailer` for trying video thumbnails.

If your checkout uses git's SHA-256 object format, Nix's libgit2 cannot read it;
enter the shell with `nix develop 'path:.'` instead.
