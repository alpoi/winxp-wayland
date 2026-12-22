#!/bin/sh
# Recent documents for the Start menu's My Recent Documents, as xp.sh probe recent makes XP's.
#
#   recent-test.sh add NAME...   make each ~/rd/NAME (a folder if it ends in /, else an empty
#                                file) and record them as the only ones used, in order, the
#                                last the most recent
#   recent-test.sh clear         delete ~/rd and the record (the whole of recently-used.xbel)
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/recent-test.sh add a.txt
# It writes GTK's recently-used.xbel itself, as programs do through GtkRecentManager, which the
# shell follows.
set -eu

xbel="${XDG_DATA_HOME:-$HOME/.local/share}/recently-used.xbel"
dir="$HOME/rd"

if [ "${1:-}" = clear ]; then
  rm -rf "$dir" "$xbel"
  exit
fi
if [ "${1:-}" != add ] || [ $# -lt 2 ]; then
  sed -n '2,/^$/s/^# \{0,1\}//p' "$0" >&2
  exit 2
fi
shift

mkdir -p "$dir" "$(dirname "$xbel")"
# Each item a second later than the last, starting now, so their order is the one given.
now=$(date +%s)
entries=
for name in "$@"; do
  case "$name" in
    */) mkdir -p "$dir/$name"; mime=inode/directory ;;
    *.txt) : > "$dir/$name"; mime=text/plain ;;
    *.rtf) : > "$dir/$name"; mime=application/rtf ;;
    *) : > "$dir/$name"; mime=application/octet-stream ;;
  esac
  path="$dir/${name%/}"
  href="file://$(printf %s "$path" | sed 's/%/%25/g; s/ /%20/g; s/#/%23/g; s/&/%26/g')"
  stamp=$(date -u -d "@$now" +%Y-%m-%dT%H:%M:%S.000000Z)
  now=$((now + 1))
  entries="$entries
  <bookmark href=\"$href\" added=\"$stamp\" modified=\"$stamp\" visited=\"$stamp\">
    <info>
      <metadata owner=\"http://freedesktop.org\">
        <mime:mime-type type=\"$mime\"/>
        <bookmark:applications>
          <bookmark:application name=\"recent-test\" exec=\"&apos;recent-test %u&apos;\" modified=\"$stamp\" count=\"1\"/>
        </bookmark:applications>
      </metadata>
    </info>
  </bookmark>"
done

tmp="$xbel.tmp"
cat > "$tmp" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<xbel version="1.0"
      xmlns:bookmark="http://www.freedesktop.org/standards/desktop-bookmarks"
      xmlns:mime="http://www.freedesktop.org/standards/shared-mime-info"
>
$entries
</xbel>
EOF
mv "$tmp" "$xbel"
