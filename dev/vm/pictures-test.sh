#!/bin/sh
# A folder of pictures in My Documents for the Open dialog's Thumbnails: see-through, upright,
# broken, by a link, and in folders. What the scene `open-dialog-pictures-odd` makes in XP, byte for
# byte.
#
#   pictures-test.sh        make it
#   pictures-test.sh undo   delete it
#
# Run it in the test VM's session: dev/vm/ctl run sh /mnt/winxp/dev/vm/pictures-test.sh
set -eu

odd="$HOME/Documents/odd"
wallpaper=/var/lib/winxp-wayland/assets/winxp/wallpaper

if [ "${1:-}" = undo ]; then
  rm -r "$odd"
  exit
fi

mkdir -p "$odd/f" "$odd/t"
cd "$odd"
cp "$wallpaper/Autumn.jpg" f/folder.jpg
cp "$wallpaper/Azul.jpg" f
for name in Ascent Autumn Azul Crystal Follow; do
  cp "$wallpaper/$name.jpg" t
done
touch -d 2001-08-23 t/*
touch t/Crystal.jpg t/Follow.jpg
touch -r t/Crystal.jpg t/Follow.jpg
for i in $(seq 8); do truncate -s 3 "h$i.xyz"; done
echo bad > bad.jpg
# 48x24, red, then see-through; and 120x60, blue, from see-through to solid.
base64 -d > g.gif << END
R0lGODlhMAAYAIEAAP8AAAAA/wAAAAAAACH5BAEAAAEALAAAAAAwABgAQAhsAAEIHEiwoMGBARIqXMiwocKDECM6nEgx
osWCFDMyvMgRgMaPATpeBKlRpEWSGU1KRDlRJUSWLV0ahOlQ5kyaG20SxJlTp0CeC30iBJpQ6E+iIY0iTSp0qVGPSJ86
VRqVKlGpVZtm9TlVK9GAADs=
END
base64 -d > p.png << END
iVBORw0KGgoAAAANSUhEUgAAAHgAAAA8CAYAAACtrX6oAAAAeklEQVR42u3RMREAMAzEsE8ZlD/YFkLm5OTVoyp5abr+
3H+i1QEGLMACLMACLMACDFiABViABViABRiwAAuwAAuwAAuwAAMWYAEWYAEWYAEGLMACLMACLMACDFiABViABViABViA
AQuwAAuwAAuwAAMWYAEWYAEWYPV9H0ACZX9LqawAAAAASUVORK5CYII=
END
# 120x160, blue above yellow, as photos-test.sh's.
{
  printf 'BM\076\012\0\0\0\0\0\0\076\0\0\0\050\0\0\0\170\0\0\0\240\0\0\0\001\0\001\0'
  head -c 24 /dev/zero
  printf '\300\100\0\0\0\300\377\0'
  head -c 1280 /dev/zero | tr '\0' '\377'
  head -c 1280 /dev/zero
} > e.bmp
ln -s e.bmp s
ln -s h1.xyz c
