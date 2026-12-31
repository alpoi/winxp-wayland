#!/bin/sh
# A mail program that only logs what it's asked to send, as xpmail.dll in XP (xp.sh probe mail),
# and Send To targets (tools/scenes/mail*, send-to-folder).
#
#   mail-test.sh        make it the user's mail program, and fill Send To's folder: a program, a
#                       link to a folder, a folder, a link that leads nowhere and a plain file
#   mail-test.sh undo   delete them
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/mail-test.sh
# What it's given goes to /tmp/mail-test.log.
set -eu

apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
targets="${XDG_CONFIG_HOME:-$HOME/.config}/winxp-wayland/SendTo"
log=/tmp/mail-test.log

case "${1:-}" in
  undo)
    rm -f "$apps/mail-test.desktop" "$log" "$targets/Beta pad.desktop" "$targets/Delta" \
      "$targets/nope" "$targets/zfile.txt"
    if [ -d "$targets/Cfolder" ]; then rmdir "$targets/Cfolder"; fi
    if [ -d "$HOME/mail-test" ]; then rm -f "$HOME/mail-test/a.txt"; rmdir "$HOME/mail-test"; fi
    if [ -e "$HOME/.config/mimeapps.list" ]; then
      sed -i '/^x-scheme-handler\/mailto=mail-test/d' "$HOME/.config/mimeapps.list"
    fi
    ;;
  open)
    shift
    for arg; do printf '%s\n' "$arg" >> "$log"; done
    ;;
  *)
    mkdir -p "$apps" "$targets/Cfolder" "$HOME/mail-test"
    cat > "$apps/mail-test.desktop" <<END
[Desktop Entry]
Type=Application
Name=Mail Test
Exec=sh /mnt/winxp/dev/vm/mail-test.sh open %u
MimeType=x-scheme-handler/mailto;
NoDisplay=true
END
    xdg-mime default mail-test.desktop x-scheme-handler/mailto
    cat > "$targets/Beta pad.desktop" <<END
[Desktop Entry]
Type=Application
Name=Beta pad
Icon=accessories-text-editor
Exec=sh /mnt/winxp/dev/vm/mail-test.sh open pad %F
END
    ln -sfn "$HOME/mail-test" "$targets/Delta"
    ln -sfn "$HOME/mail-test/none.exe" "$targets/nope"
    echo x > "$targets/zfile.txt"
    ;;
esac
