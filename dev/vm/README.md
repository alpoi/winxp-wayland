# Test VM (QEMU + KVM)

The login screen, Plymouth, the session entry and sound all need a real boot, so test the full session in a NixOS VM.
The scripts here run QEMU inside WSL2: KVM is available there through nested virtualization, and the VM window and its audio come through WSLg.

## One-time host setup (Ubuntu on WSL2)

Install Nix (multi-user; WSL needs `systemd=true` in `/etc/wsl.conf`) and enable flakes:

```sh
sh <(curl -L https://nixos.org/nix/install) --daemon
echo 'experimental-features = nix-command flakes' | sudo tee -a /etc/nix/nix.conf
sudo systemctl restart nix-daemon
sudo usermod -aG kvm "$USER"     # then, from Windows: wsl --shutdown
```

QEMU and everything else come from Nix; nothing else is installed on the host.

## Running it

```sh
dev/vm/run.sh                    # builds the VM from the working tree and boots it in a window
dev/vm/run.sh --headless         # the same, with no window
dev/vm/ssh.sh                    # shell in the VM, from WSL
```

The VM is a NixOS system defined in [nix/vm.nix](../../nix/vm.nix), using the module in [nix/module.nix](../../nix/module.nix). It has no installer and no first-boot setup:
- It shares the host's `/nix/store`, so `run.sh` only builds what changed (usually just the shell) and the guest installs nothing.
- Every boot runs the current working tree. To test a change, close the VM and run `run.sh` again, or use `ctl reload` (below) without rebooting.
- greetd logs user `winxp` (password `winxp`, passwordless sudo) straight into the session. When the session exits, a text login on the same screen starts it again.
- The repo is mounted read-only at `/mnt/winxp`, and `extracted/share` at `/var/lib/winxp-wayland/assets`, so extracted XP assets are used without entering the Nix store.
- SSH listens on 127.0.0.1:2222 with a key made just for this VM (`images/id_ed25519`).

The guest's disk, `images/winxp-test.qcow2`, holds only state such as the home folder and logs. `run.sh --fresh` deletes it.

To change the VM itself (memory, packages, the 800×600 screen), edit `nix/vm.nix`. The guest's screen follows the size of QEMU's window, so a service sets 800×600, XP's, when the session starts, and the window is unscaled to match it.

## Driving it from the command line

`dev/vm/ctl` sees and controls the running VM through QEMU's QMP socket (`images/winxp-test.qmp`), so a script, or Claude, can iterate on the desktop with no one at the window:

```sh
dev/vm/ctl wait                   # until the session is up
dev/vm/ctl screenshot start-menu  # extracted/screenshots/vm-start-menu.png
dev/vm/ctl click 40 585           # pixel coordinates on the guest's screen
dev/vm/ctl down 40 20             # press the left button there (up X Y releases it): a drag in parts
dev/vm/ctl click 40 20 --ctrl     # click, drag, down and up hold Ctrl or Shift while they run
dev/vm/ctl key alt-f4             # also: win, ctrl-alt-delete, ret, esc ...
dev/vm/ctl type "notepad"
dev/vm/ctl keydown alt            # hold keys across commands (key tab, then keyup alt): Alt+Tab
dev/vm/ctl tree                   # the shell's widgets: css-name.classes X,Y WxH "text", by depth, and desktop icons as probe items gives XP's
dev/vm/ctl run gtk-test find      # start a program in the session, with what labwc gives its own
dev/vm/ctl kill gtk-test.py       # stop programs whose command line matches
dev/vm/ctl record ours.wav        # record the guest's sound output, until `ctl record stop`
dev/vm/ctl film open 2 click 725 585  # screendumps for 2 s, the click after the first: animations
dev/vm/ctl reload                 # build into build/stage, restart the session (about 5 s)
dev/vm/ctl mode 1024x768          # another screen size; reload keeps it (rm images/mode to stop)
dev/vm/fake-apps                  # a few hundred fake programs, for tall menus (--remove)
dev/vm/ctl poweroff
```

`ctl reload` makes an incremental debug build into `build/stage/` (`make stage`) and builds the patched labwc into `build/labwc`; the guest sees both at once, runs them in preference to the packaged session, and its greetd is restarted to log straight in again. Delete `build/stage` to test the package itself, which takes a full `run.sh`.

`ctl film` (and `xp.sh film`) takes screendumps back to back, a few milliseconds apart, into `extracted/screenshots/film/NAME/`, each named by its time; `tools/film.py NAME X Y W H` prints when and where a box changes, and with `--edge ROW` where a sliding bar's edge is, to compare an animation's timing with XP's.

`tray-test` (`dev/vm/tray-test.py`) shows XP's three tray icons as StatusNotifierItems, with XP's menus (`--more` adds one with every kind of menu item), and prints what the shell asks of them; `ctl run` discards output, so run it as `ctl run sh -c 'exec tray-test > /tmp/tray-test.log'` to read it.

`dev/vm/recent-test.sh add NAME...` makes files in the test VM's `~/rd` and records them as the only recent documents, as `xp.sh probe recent add` does XP's; `clear` deletes them. Run it as `ctl run sh /mnt/winxp/dev/vm/recent-test.sh ...`.

`xembed-test` (`dev/vm/xembed-test.py`) shows a tray icon through the X11 tray instead: GTK 3's `GtkStatusIcon` on Xwayland, docked by `winxp-xembed`, with a menu on right click; it prints what reaches it the same way.

`gtk-test` (`dev/vm/gtk-test.py`, `--gtk 3` or 4) opens GTK windows laid out as XP's, Notepad and its Find dialog, for comparing the GTK theme with XP; `gtk-test settings` prints the GTK settings programs get in the session. `qt-test` (`dev/vm/qt-test.py`, PySide6) does the same for the Qt theme: `qt-test find`, `qt-test notepad`, `qt-test controls [combo|tabs|tabs-side|spin|sliders|list|tree|toolbar]` (as `xp.sh probe controls`), `qt-test settings` for the platform, style, font and palette, and `qt-test text` for a font's metrics, as `xp.sh probe text` (`tools/compare-text` compares the two over many fonts).

`ctl tree` asks the running shell (`winxp-shell --tree`) for every mapped widget's border box in screen pixels. Layer surfaces are placed from their anchors, margins and the taskbar's exclusive zone, popovers from their parent; an ordinary window's widgets are relative to the window, as Wayland doesn't tell clients where their windows are.

Screenshots show the extracted XP assets, so they go to the git-ignored `extracted/screenshots/` next to the `xp.sh` ones, with a `vm-` prefix. Both VMs' screenshots include the pointer (ours draws it in software for that), so keep it out of the boxes you compare; `tools/cursor-diff.py` compares a cursor itself with XP's.

## Windows XP reference VM

To compare against the real thing, run XP itself from your own ISO in `extracted/`. Run these inside `nix develop`, which provides QEMU and 7z:

```sh
dev/vm/xp.sh                       # first run creates the disk and starts XP setup
dev/vm/xp.sh screenshot start-menu # save the screen, unscaled, to extracted/screenshots/
dev/vm/xp.sh key meta_l-r          # press keys (QEMU's names)
dev/vm/xp.sh keydown alt           # hold keys across commands, as dev/vm/ctl keydown
dev/vm/xp.sh click 400 300 right   # pointer commands as in dev/vm/ctl: move, click, drag, down, up, scroll
dev/vm/xp.sh type 'cmd'            # type text, e.g. commands into a command prompt
dev/vm/xp.sh probe windows         # XP's own numbers, see below
dev/vm/xp.sh record x.wav          # record XP's sound output until `record stop`, as dev/vm/ctl record
dev/vm/xp.sh film open 3 click 725 585  # frames for 3 s, the click after the first, as dev/vm/ctl film
```

`record` uses QEMU's `wavcapture`, which records only while the guest plays, and drops bits now and then: `tools/match-sound.py x.wav extracted/share/sounds/winxp/stereo/*.wav` tells which sounds play, in order.

`xp.sh probe` asks XP itself, as `ctl tree` asks our shell. It builds `xpprobe.exe` (`xp-probe/probe.c`, cross-compiled with MinGW, no C runtime), puts it on a CD image in the VM's third drive, where autorun starts it, and talks to it over XP's COM1 (`images/xp.serial.sock`). It rebuilds and reloads the CD when its source changes. Once it has started, XP's screen saver stays off until logoff (the saved setting is untouched): the saver would hide the desktop from its queries and from autorun. Its commands:

```sh
dev/vm/xp.sh probe windows [HWND]          # visible top-level windows, or HWND's tree: HWND Class X,Y WxH [client ...] "title" [font ...]
dev/vm/xp.sh probe at X Y                  # the window at a pixel and its ancestors
dev/vm/xp.sh probe metrics                 # GetSystemMetrics
dev/vm/xp.sh probe params                  # non-client metrics and fonts, work area, menu and effect settings
dev/vm/xp.sh probe colors                  # system colors
dev/vm/xp.sh probe locale [LCID]           # the user's locale (or LCID's, 0x407 de-DE) and formats, and the clock's time and long date
dev/vm/xp.sh probe theme Window 1 1        # every theme property of a class, part and state, and where it's set
dev/vm/xp.sh probe theme TaskBand::Toolbar 1 1   # an application's class, as luna.msstyles' sections name them
dev/vm/xp.sh probe items HWND              # the buttons, items, tabs or menu items inside a toolbar, list view, tab control or popup menu
dev/vm/xp.sh probe text menu '&All Programs'     # GDI's metrics, advances, ink and mnemonic underline for a font
dev/vm/xp.sh probe text '"Trebuchet MS"' -13 700 0 Untitled - Notepad   # or a LOGFONT; or theme CLASS PART STATE
dev/vm/xp.sh probe controls [combo|tabs|tabs-side|spin|sliders|list|tree|toolbar] [close] # open (or close) a window of scroll bars and progress bars, or of combo boxes, tab controls, up-down controls, trackbars, list views, tree views or tool bars, at fixed values
dev/vm/xp.sh probe foreground SciCalc       # ask a window (HWND, or the backmost of a class) forward: XP refuses, flashing its button
dev/vm/xp.sh probe recent add 'C:\rd\a.txt' # make files (or folders, ending in \) and add them to My Recent Documents; recent clear 'C:\rd' empties it and deletes the folder
```

`items` reads what isn't a window of its own: task buttons and tray icons (toolbars), the Start menu's columns and the desktop's icons (list views: each item's icon and label rects too, and the view's spacing and colours), its Log Off and Turn Off buttons, and popup menus (`#32768`), with each item's screen rect, state and text. `text` gives positions relative to where DrawText starts the text. `controls` opens Win32's own controls at 100,100, for comparing the GTK and Qt themes with them: `dev/vm/gtk-test.py controls` and `dev/vm/qt-test.py controls` lay out the same; `controls combo`, combo boxes in Tahoma 8pt, as `qt-test controls combo` does; `controls tabs`, tab controls in Tahoma 8pt, each with a property sheet's page on it, as `qt-test controls tabs`; `controls tabs-side`, the same with their tabs at the bottom, left and right, as `qt-test controls tabs-side`; `controls spin`, edits in Tahoma 8pt with an up-down control inside, as `qt-test controls spin`; `controls sliders`, trackbars, after a line on each one's thumb and channel (a vertical one's channel with its axes swapped), as `qt-test controls sliders`; `controls list` and `controls tree`, list views (and a list box) and tree views in Tahoma 8pt, after their headers', rows' and labels' rects in their client areas, as `qt-test controls list` and `tree`; `controls toolbar`, tool bars in Tahoma 8pt, two lines of them in a rebar, after their buttons' and bands' rects, as `qt-test controls toolbar`. Part and state numbers are those of `vssym32.h` (`WP_CAPTION` is 1, `CS_ACTIVE` 1). Margins print as left, right, top, bottom, as in luna.msstyles.

The first run creates `images/xp.qcow2`, an empty 10 GB virtual drive, and boots the ISO so setup can install XP onto it. You'll need your own product key. After that, the same command boots the installed XP. `--fresh` deletes the drive and reinstalls, after you confirm.

The VM uses hardware that XP has drivers for (Cirrus graphics, Sound Blaster 16), and it has no network access. XP doesn't detect the Sound Blaster, an ISA card: after installing, add it with the Add Hardware wizard (`hdwwiz.cpl`: already connected, Add a new hardware device, select from a list, Sound, video and game controllers, Creative Technology Ltd., Sound Blaster 16 or AWE32 or compatible (WDM)).

To get assets exactly as XP installs them, including `Bliss.bmp` and the cursors, shut the VM down and run:

```sh
7z x dev/vm/images/xp.qcow2 WINDOWS -o/tmp/xp && tools/extract-assets --from-dir /tmp/xp
```

## Troubleshooting

- **Session logs.** `dev/vm/ssh.sh journalctl -b` for the system, `dev/vm/ssh.sh journalctl --user -b` for the session.
- **Shared folders fail to mount.** NixOS VMs share folders with virtiofsd, which runs as your user on the host. Check its errors in `run.sh`'s output.
- **No sound.** Check that the host has `/mnt/wslg/PulseServer`, and that `pactl info` in the guest shows a sink.
- **Sound plays in short bursts, far slower than real time.** WSLg's PulseAudio has jammed on its way to Windows: its sink latency (`pactl list sinks` on the host, with `PULSE_SERVER=unix:/mnt/wslg/PulseServer`) is over a second. Run `wsl --shutdown` from Windows. A guest microphone likely set it off: it overran WSLg's `rdp-source` (see `/mnt/wslg/pulseaudio.log`), so the VM's sound card is output-only.
