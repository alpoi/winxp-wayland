# Test VM (QEMU + KVM)

The scripts here boot the full session in a NixOS VM, and real Windows XP to compare it with. QEMU runs inside WSL2, with KVM through nested virtualization, and the VMs' windows and sound come through WSLg.

## One-time host setup (Ubuntu on WSL2)

Install Nix (multi-user; WSL needs `systemd=true` in `/etc/wsl.conf`) and enable flakes:

```sh
sh <(curl -L https://nixos.org/nix/install) --daemon
echo 'experimental-features = nix-command flakes' | sudo tee -a /etc/nix/nix.conf
sudo systemctl restart nix-daemon
sudo usermod -aG kvm "$USER"     # then, from Windows: wsl --shutdown
```

## Running it

```sh
dev/vm/run.sh                    # builds the VM from the working tree and boots it in a window
dev/vm/run.sh --headless         # the same, with no window
dev/vm/ssh.sh                    # shell in the VM, from WSL
```

The VM is a NixOS system defined in [nix/vm.nix](../../nix/vm.nix), using the module in [nix/module.nix](../../nix/module.nix):
- It shares the host's `/nix/store`, so `run.sh` only builds what changed (usually just the shell) and the guest installs nothing.
- Every boot runs the current working tree. To test a change without rebooting, use `ctl reload` (below).
- greetd logs user `winxp` (password `winxp`, passwordless sudo) straight into the session. When the session exits, a text login on the same screen starts it again.
- The repo is mounted read-only at `/mnt/winxp`, and `extracted/share` at `/var/lib/winxp-wayland/assets`.
- Its disk, `images/winxp-test.qcow2`, holds only state such as the home folder and logs. `run.sh --fresh` deletes it.

## Driving it from the command line

`dev/vm/ctl` sees and controls the running VM: screenshots, pointer and keyboard, the shell's widget tree, sound recordings, films of animations. Run it without arguments for its commands. For example:

```sh
dev/vm/ctl screenshot start-menu  # extracted/screenshots/vm-start-menu.png
dev/vm/ctl click 40 585           # pixel coordinates on the guest's screen
dev/vm/ctl reload                 # build into build/stage, restart the session (about 5 s)
```

- `ctl reload` makes an incremental debug build in `build/stage/` and builds the patched labwc into `build/labwc`; the guest runs them in preference to the packaged session. Delete `build/stage` to test the package itself, which takes a full `run.sh`.
- `ctl tree` prints every mapped widget's border box in screen pixels. An ordinary window's widgets are relative to the window, as Wayland doesn't tell clients where their windows are.
- Both VMs' screenshots include the pointer, so keep it out of the boxes you compare; `tools/cursor-diff.py` compares a cursor itself with XP's.

These run in the session, with `ctl run NAME ...`, to set up what is compared; each file's docstring has its options:

| Program | What it shows |
|---|---|
| `gtk-test`, `qt-test` | GTK (3 or 4) and Qt windows laid out as XP's: Notepad, its Find dialog, and the controls `xp.sh probe controls` opens |
| `tray-test` | XP's three tray icons as StatusNotifierItems, with XP's menus |
| `xembed-test` | a tray icon through the X11 tray (`winxp-xembed`) |
| `sh /mnt/winxp/dev/vm/types-test.sh` | files of three types on the desktop, and programs that open them named as XP's, which log what they're given |
| `sh /mnt/winxp/dev/vm/photos-test.sh` | two pictures on the desktop, and a printer that prints to nowhere, with XP's paper and margins |
| `sh /mnt/winxp/dev/vm/pictures-test.sh` | a folder of pictures in My Documents, for the Open dialog's Thumbnails |
| `sh /mnt/winxp/dev/vm/drives-test.sh` | discs named as the XP VM's drives, for My Computer in the Open dialog |
| `sh /mnt/winxp/dev/vm/mail-test.sh` | a mail program that logs what it's given, as `xp.sh probe mail`, and targets in Send To's folder |
| `sh /mnt/winxp/dev/vm/programs-test.sh` | six programs used as XP's most used, for the Start menu, or more pinned than fit |
| `sh /mnt/winxp/dev/vm/own-icons.sh` | My Documents and My Computer on the desktop, which only shows the Recycle Bin by default |
| `sh /mnt/winxp/dev/vm/recent-test.sh` | recent documents, as `xp.sh probe recent` |

`ctl run` discards their output. To read it: `ctl run sh -c 'exec tray-test > /tmp/tray-test.log'`.

`dev/vm/fake-apps` installs a few hundred fake programs in the guest, for tall menus.

## Windows XP reference VM

Run XP itself from your own ISO in `extracted/`, inside `nix develop`, which provides QEMU and 7z:

```sh
dev/vm/xp.sh                       # first run creates the disk and starts XP setup
dev/vm/xp.sh screenshot start-menu # save the screen, unscaled, to extracted/screenshots/
dev/vm/xp.sh probe windows         # XP's own numbers, see below
dev/vm/xp.sh --help                # the rest: pointer, keyboard, sound and films, as ctl's
```

The first run creates `images/xp.qcow2`, an empty 10 GB virtual drive, and boots the ISO so setup can install XP onto it. You'll need your own product key. After that, the same command boots the installed XP. `--fresh` deletes the drive and reinstalls, after you confirm.

The VM uses hardware that XP has drivers for (Cirrus graphics, Sound Blaster 16), and it has no network access. XP doesn't detect the Sound Blaster, an ISA card: after installing, add it with the Add Hardware wizard (`hdwwiz.cpl`: already connected, Add a new hardware device, select from a list, Sound, video and game controllers, Creative Technology Ltd., Sound Blaster 16 or AWE32 or compatible (WDM)).

To get assets exactly as XP installs them, including `Bliss.bmp` and the cursors, shut the VM down and run:

```sh
7z x dev/vm/images/xp.qcow2 WINDOWS -o/tmp/xp && tools/extract-assets --from-dir /tmp/xp
```

### Asking XP for its own numbers

`xp.sh probe` asks a small program running in XP (`xp-probe/probe.c`), as `ctl tree` asks our shell. `xp.sh` builds it, and loads it as a CD that XP starts by autorun. Once it has started, XP's screen saver stays off until logoff. Its commands:

```sh
windows [HWND]            # visible top-level windows, front to back, or HWND's tree: HWND Class X,Y WxH [client X,Y WxH] "title" [font "FACE" HEIGHT WEIGHT]
                          # and a control's state: [text "..." selected FROM-TO] [choice N] [hotkey MODIFIERS:KEY] [ticked]
                          # [disabled] [default] [focus]
at X Y                    # the window at a pixel and its ancestors
items HWND                # what's inside a toolbar, list view, tree view, list box (or a combo box's list), tab control, list header or popup menu: index, X,Y WxH, state, "text"
metrics                   # GetSystemMetrics
params                    # non-client metrics and fonts, work area, menu and effect settings
colors                    # system colors
locale [LCID]             # the user's locale (or LCID's, 0x407 de-DE) and formats, and the clock's time and long date
keys                      # what a hot key box calls each virtual key, and as an extended one
smoothing cleartype       # Effects' method to smooth screen fonts (or standard, none), until logoff
theme Window 1 1          # every theme property of a class, part and state, where it's set, and the part's sizes
theme TaskBand::Toolbar 1 1   # an application's class, as luna.msstyles' sections name them
text menu '&All Programs' # GDI's metrics, advances, ink and mnemonic underline for a font: caption, smcaption, menu, status, message or icon
text '"Trebuchet MS"' -13 700 0 Untitled - Notepad   # or a LOGFONT, "FACE" HEIGHT WEIGHT ITALIC; or theme CLASS PART STATE
pixels menu Text          # the same, and each pixel GDI draws, black on white
controls [SET] [close]    # open (or close) Win32's own controls at 100,100, at fixed values
message 0x24 "Title" Some text   # open a message box (MessageBox's flags; "\n" for a new line) and print its tree; "message close"
foreground HWND|CLASS     # ask a window (or the backmost of a class) forward: XP refuses, flashing its button
move HWND|CLASS X Y       # put a window (or the frontmost of a class) there: XP cascades new ones
recent add 'C:\rd\a.txt'  # make files (or folders, ending in \) and add them to My Recent Documents
recent clear 'C:\rd'      # empty My Recent Documents and delete the folder
mail on | log | off       # a mail program that logs what Send To hands it (xpmail.dll, mail.c); what it logged; undo
```

- `items` also gives a list view's icon and label rects, spacing and colours, in Details its columns (with their format: 0x400 sorted up, 0x200 down) and each item's text in them, its groups, and a tab control's display area. Popup menus are windows of class `#32768`.
- `text` gives positions relative to where DrawText starts the text.
- `theme`'s part and state numbers are those of `vssym32.h` (`WP_CAPTION` is 1, `CS_ACTIVE` 1). Margins print as left, right, top, bottom, as in luna.msstyles.
- `controls`' SET is none for scroll bars and progress bars, or `combo`, `tabs`, `tabs-side`, `spin`, `sliders`, `list`, `tree` or `toolbar`; `qt-test controls SET` lays out the same, `gtk-test controls` the first. It prints the window's tree, after what `windows` can't see: trackbars' thumbs and channels (a vertical one's channel with its axes swapped), and lists', trees' and tool bars' rects.

## Troubleshooting

- **A command typed in XP's Run box runs cut short.** It takes 259 characters: split it, or type it in a command prompt. Never risk it with `reg delete`: cut off, it names a key further up.
- **XP's Win+R does nothing after restarting its Explorer.** The new one started too soon: wait 5 s between, as the scene `desktop-keys` does.
- **Session logs.** `dev/vm/ssh.sh journalctl -b` for the system, `dev/vm/ssh.sh journalctl --user -b` for the session.
- **Shared folders fail to mount.** NixOS VMs share folders with virtiofsd, which runs as your user on the host. Check its errors in `run.sh`'s output.
- **No sound.** Check that the host has `/mnt/wslg/PulseServer`, and that `pactl info` in the guest shows a sink.
- **Sound plays in short bursts, far slower than real time.** WSLg's PulseAudio has jammed on its way to Windows: its sink latency (`pactl list sinks` on the host, with `PULSE_SERVER=unix:/mnt/wslg/PulseServer`) is over a second. Run `wsl --shutdown` from Windows. A guest microphone likely set it off: it overran WSLg's `rdp-source` (see `/mnt/wslg/pulseaudio.log`), so the VM's sound card is output-only.
