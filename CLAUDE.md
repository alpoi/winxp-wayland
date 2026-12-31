# winxp-wayland

A Wayland desktop environment for NixOS that looks, sounds and feels like Windows XP: labwc plus a Rust + GTK4 shell, packaged as a Nix flake. [PLAN.md](PLAN.md) queues the work, and `plan/` has each area's tasks and accepted differences. **To pick up, do or record any of it, use the `next` skill**, also when the user names the task.

## Development environment

- **The host is Ubuntu on WSL2, not NixOS,** with Nix installed. WSLg provides Wayland, X and PulseAudio. `/dev/kvm` works, and the user is in the `kvm` group.
- **Build and lint with Nix.** `nix flake check` builds the package, runs `cargo fmt --check` and clippy, and builds the VM's system. It doesn't run the tests: `nix develop -c cargo test`. The host has no GTK4 dev packages outside `nix develop`.
- **Python** comes from `nix develop` too, with Pillow and numpy (`nix develop -c python3 tools/…`); the host's has neither. Add packages to the dev shell's `python3.withPackages` in `flake.nix`. Check with `ruff check`, `ruff format` and `ty check`, run in `tools/`.
- **Flakes only see files git tracks.** After creating a file, `git add -N` it, or Nix won't find it.
- **Test the real session in the NixOS test VM:** `dev/vm/run.sh` builds it from the working tree and boots it. Run it with its window (not `--headless`): the user watches as you work. See [dev/vm/README.md](dev/vm/README.md).
- **Iterate with `dev/vm/ctl`:** `screenshot`, `click`, `key`, `type`, and `reload` (rebuild and restart the session in about 5 s). Check `reload`'s exit status: when the build fails, the old session keeps running and screenshots show stale code. After `reload`, move the pointer before clicking where it already was: a surface that appears under a still pointer gets no pointer-enter, so the click is lost.
- **Real XP for reference:** `dev/vm/xp.sh`, already installed; run it with its window too. `xp.sh probe` asks XP for its own numbers, as `ctl tree` does ours; its pointer and keyboard commands are `ctl`'s (`alt-f4` doesn't get through; close windows with `taskkill /im NAME.exe`). Undo your changes afterwards: keep XP a clean reference.
- **Both VMs run at XP's 800×600, unscaled,** so screenshots and windows compare 1:1.
- **To wait for a VM to stop,** wait on QEMU's PID from an anchored pattern, `pgrep -f '^[^ ]*qemu-system-(x86_64|i386) '` (the test VM runs `x86_64`, XP `i386`): an unanchored `pgrep -f` also matches your own shell's command line.

## Working economically

Tokens are the main cost of working here. Keep each session to one task: PLAN.md and `plan/` carry the state between sessions. Read a task with `tools/plan show TASK`, not the whole files.

- **Compare numbers first, verify with pixels.** For layout and behaviour, compare `ctl tree` with `xp.sh probe` in the same state, so neither needs measuring. Then confirm with a pixel diff: a change isn't done until it agrees.
- **`tools/compare SCENE` does both VMs at once:** it plays a scene from `tools/scenes/` on each and prints one line per box. `--ours` reruns only our VM. Several scenes that include the same ones share one setup: give them together. Write a scene for each state you compare.
- **Measure, don't guess,** what numbers can't show (glyphs, stretching, smoothing, colours). Each tool's docstring has its usage:
  - `tools/screen-diff.py`: `diff` counts differing pixels, `ink` finds text positions, `grid` maps a small box's pixels.
  - `tools/fit-stretch.py`: which rows XP dropped or repeated to stretch a bitmap.
  - `tools/text-width.py`: how wide GDI draws a string. `tools/compare-text`: Qt's text metrics against GDI's.
  - `tools/selection-menus`: the menu items of several selected desktop icons, on both VMs.
  - `tools/film.py`: an animation's timing (`ctl film`, `xp.sh film`). `tools/match-sound.py`: which sounds play in a recording (`ctl record`, `xp.sh record`).
- **View a screenshot only to decide what to measure,** and then a small crop (`diff --zoom`), not the whole screen.
- **Put reusable measurement in `tools/`,** not in one-off inline scripts.
- **Keep command output short:** filter it with `grep` or `tail`, and don't re-read files already in context.

## Rules

- **Be opinionated.** Use the best current tool for each job (Wayland, GTK4, PipeWire, systemd, the pinned nixpkgs) and target only that. Don't add fallbacks, compatibility shims or options for old or unusual setups.
- **Never commit Microsoft assets.** That covers wallpapers, sounds, fonts, icons, cursors and screenshots of XP. They live only in the git-ignored `extracted/`. Anything committed must be original work.
- **Never put Microsoft assets in the Nix store.** No Nix path literal, `builtins.path` or `fetchurl` may point at them. They are read at runtime from `$WINXP_ASSETS`.
- **Commits:** use conventional commits (`feat:`, `fix(dev):`, `chore:` …). Never add AI attribution or a Claude `Co-Authored-By` trailer. Commit only when asked; don't push unless asked.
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
- **labwc, its wlroots, Pango and Qt are patched** (`nix/labwc.nix`, `compositor/labwc/patches/`; `nix/pango.nix`, `nix/qtbase.nix`, `nix/patches/`). Edit a patch against a copy of the pinned source (`nix build .#labwc.src`, `.#pango.src`, `.#qtbase.src`, `.#nixosConfigurations.vm.pkgs.wlroots_0_20.src`; labwc's after its earlier patches), regenerate it with `git diff`, and `ctl reload` rebuilds labwc too. `ctl reload` doesn't rebuild Qt, which only `dev/vm/run.sh` swaps in: try a change by building its `Gui` target alone (in `nix develop` of the stock qtbase's `.drv`), and `tools/compare-text --env LD_LIBRARY_PATH=…` with its libQt6Gui and libQt6DBus under `build/`. The patches give text GDI's widths (the fonts' `hdmx` table) and heights (`VDMX`, or else the win metrics rounded): measure text against XP, don't pad around it.
- **Don't unlock XP's taskbar.** Locking it again doesn't restore its bands: the language band went from 16px to 25px, leaving the task band 539px wide instead of 548px. To vary the band's width, use window counts instead.