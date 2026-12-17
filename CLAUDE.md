# winxp-wayland

A Wayland desktop environment for NixOS that looks, sounds and feels like Windows XP: labwc plus a Rust + GTK4 shell, packaged as a Nix flake. **Read [PLAN.md](PLAN.md) first.** It holds the decisions, the current status and the next steps. Update its Status section when something gets done or verified.

## Development environment

- **The host is Ubuntu on WSL2, not NixOS,** with Nix installed. WSLg provides Wayland, X and PulseAudio. `/dev/kvm` works, and the user is in the `kvm` group.
- **Build and lint with Nix.** `nix flake check` builds the package, runs `cargo fmt --check` and clippy, and builds the VM's system. crane caches the Rust dependencies apart from the shell's code (`nix/shell.nix`), and data files are packaged apart from the Rust build (`nix/package.nix`). For cargo directly, use `nix develop -c cargo clippy` and so on. `nix develop` gives `python3` with Pillow and numpy, from the pinned nixpkgs; the host's `python3` has neither, so run tools as `nix develop -c python3 tools/…`. Add Python packages to the dev shell's `python3.withPackages` in `flake.nix`. Check Python with `ruff check`, `ruff format` and `ty check`, run in `tools/`. The host has no GTK4 dev packages outside `nix develop`.
- **Flakes only see files git tracks.** After creating a file, `git add -N` it, or Nix won't find it.
- **Test the real session in the NixOS test VM:** `dev/vm/run.sh` builds it from the working tree and boots it. Run it with its window (not `--headless`): the user watches as you work. See [dev/vm/README.md](dev/vm/README.md).
- **Iterate with `dev/vm/ctl`:** `screenshot`, `click`, `key`, `type`, and `reload` (rebuild and restart the session in about 5 s). Check `reload`'s exit status: when the build fails, the old session keeps running and screenshots show stale code. After `reload`, move the pointer before clicking where it already was: a surface that appears under a still pointer gets no pointer-enter, so the click is lost. Both VMs run at XP's 800×600, unscaled, so screenshots and windows compare 1:1. To wait for a VM to stop, wait on QEMU's PID from an anchored pattern, `pgrep -f '^[^ ]*qemu-system-(x86_64|i386) '` (the test VM runs `qemu-system-x86_64`, XP `qemu-system-i386`): an unanchored `pgrep -f` also matches your own shell's command line.
- **Real XP for reference:** `dev/vm/xp.sh`, run with its window, as the test VM. It's already installed, at 800×600. `dev/vm/xp.sh probe` asks XP for its own numbers (window and item rects, system metrics, theme properties, text metrics), as `ctl tree` does ours; see dev/vm/README.md. `dev/vm/xp.sh screenshot NAME` saves unscaled PNGs to `extracted/screenshots/`. `xp.sh move`, `click`, `drag` and `scroll` drive its pointer, pixel-exact, as `ctl`'s do; `xp.sh key` and `xp.sh type` drive its keyboard, for example to make test shortcuts from a command prompt (`alt-f4` doesn't get through; close windows with `taskkill /im NAME.exe`). Undo such changes afterwards: keep XP a clean reference.

## Working economically

Tokens are the main cost of working here. Keep each session to one task: PLAN.md carries the state between sessions.

- **Compare numbers first, verify with pixels.** For layout and behaviour, compare ours (`dev/vm/ctl tree`) with XP's (`dev/vm/xp.sh probe`: windows, items, theme, text) in the same state, so neither needs measuring. Then confirm with a pixel diff against XP's screenshot in that state: a change isn't done until it agrees. `tools/compare SCENE` does both VMs at once: it plays a scene from `tools/scenes/` (steps for `ctl` and `xp.sh`, boxes to diff) on each, and prints one line per box; `--ours` reruns only our VM, reusing XP's screenshot. Write a scene for each state you compare. Pixels are also the tool for what numbers can't show: glyph rendering, bitmap stretching, smoothing, colors. `tools/screen-diff.py diff` counts the pixels that differ between XP's screenshot and ours, `screen-diff.py ink` gives text positions, `screen-diff.py grid` maps a small box's pixels (borders, padding, glyphs), `tools/fit-stretch.py` finds how XP stretched a bitmap, `tools/text-width.py` gives the width GDI draws a string, and `tools/match-sound.py` tells which sounds play in a recording (`ctl record`, `xp.sh record`). View a screenshot only to decide what to measure, and then a small crop (`diff --zoom`), not the whole screen.
- **Put reusable measurement in `tools/`,** not in one-off inline scripts.
- **Keep command output short:** filter it with `grep` or `tail`, and don't re-read files already in context.

## Rules

- **Be opinionated.** Use the best current tool for each job (Wayland, GTK4, PipeWire, systemd, the pinned nixpkgs) and target only that. Don't add fallbacks, compatibility shims or options for old or unusual setups.
- **Never commit Microsoft assets.** That covers wallpapers, sounds, fonts, icons, cursors and screenshots of XP. They live only in the git-ignored `extracted/`. Anything committed must be original work, like the generated title-bar buttons.
- **Never put Microsoft assets in the Nix store.** No Nix path literal, `builtins.path` or `fetchurl` may point at them. They are read at runtime from `$WINXP_ASSETS`.
- **Commits:** use conventional commits (`feat:`, `fix(dev):`, `chore:` …). Never add AI attribution or a Claude `Co-Authored-By` trailer. Commit only when asked; don't push unless asked.
- **License:** GPL-3.0-or-later.
- **Keep chat concise:** short status lines while working, a brief result at the end. No recaps of earlier turns, no option surveys.

## Pitfalls already solved

- **labwc's config and theme keys change between versions.** Check them against the docs for the version in the pinned nixpkgs (`nix eval --raw .#nixosConfigurations.vm.pkgs.labwc.version`), at `https://raw.githubusercontent.com/labwc/labwc/<version>/docs/`.
- **Scripts run under `set -e`,** so use `if …; then …; fi`, not `[[ … ]] && …`, as the last command in a loop.
- **GTK's CSS `border-image` never draws a nine-slice's middle** (`fill` is ignored). For Luna bitmaps, `tools/extract-assets` fits them to their final height instead, and `shell/src/luna.rs` draws them as background layers.
- **GTK clips a repeating background layer to the content box,** leaving the padding transparent. Put the padding on a child widget instead.
- **GTK 3's CSS differs from GTK 4's in ways that drop rules silently.** A stretched background image fades towards its ends (cairo samples transparency beyond it; a border image's slices don't); an unknown pseudo-class such as `:focus-visible` drops the whole rule, every selector in it; and the `border` shorthand resets `border-image`.
- **Luna bitmaps live in `luna.msstyles` as BITMAP resources with names** (`BLUE_STARTBUTTON_BMP`); its INI text (`SizingMargins`, `ContentMargins`, fonts) is UTF-16 in the same file: `tools/pe-bitmap.py text luna.msstyles TEXTFILE NORMALBLUE_INI`. Old p7zip can't open it; `tools/pe-bitmap.py` can. Its 32-bit bitmaps use straight alpha, not premultiplied.
- **XP's icons are icon groups in `shell32.dll` and friends.** Don't pick one by eye: `tools/find-icon.py` finds the group and size XP drew at a spot of a screenshot, then add it to `ICONS` in `tools/extract-assets`.
- **Nix builds can exhaust memory.** WSL has 8 GB, and Nix compiles with every core (`cargo -j 32`). A change to `Cargo.lock` or to the dev shell's packages (which can change `PKG_CONFIG_PATH`, so every `-sys` crate rebuilds) is a full rebuild: stop the VMs first, and pass `--cores 4` to `nix build` or `nix flake check`, set `NIX_CONFIG='cores = 4'` for `dev/vm/run.sh`, and `CARGO_BUILD_JOBS=4` for `ctl reload`.
- **labwc, its wlroots and Pango are patched** (`nix/labwc.nix`, `compositor/labwc/patches/`; `nix/pango.nix`, `nix/patches/`). Edit a patch against a copy of the pinned source (`nix build .#labwc.src`, `.#pango.src`, `.#nixosConfigurations.vm.pkgs.wlroots_0_20.src`; labwc's after its earlier patches), regenerate it with `git diff`, and `ctl reload` rebuilds labwc too. The Pango patch gives text GDI's widths (the fonts' `hdmx` table): measure text against XP, don't pad around it.
- **Don't unlock XP's taskbar.** Locking it again doesn't restore its bands: the language band went from 16px to 25px, leaving the task band 539px wide instead of 548px. To vary the band's width, use window counts instead.
- **Measure, don't guess, how XP scales a bitmap.** It drops or repeats specific rows: `tools/fit-stretch.py` compares each nearest-neighbour rule with XP's screenshot (`dev/vm/xp.sh screenshot`).
