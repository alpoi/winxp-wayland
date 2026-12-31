# xpprobe.exe, a Win32 agent that reports Windows XP's own metrics over a serial port, and a CD
# image holding it that starts it by autorun, with xpmail.dll, a mail program that logs its messages. Built with MinGW, without a C runtime, for the
# reference XP VM (dev/vm/xp.sh probe). Callable from pkgsCross.mingw-msvcrt-i686.
{
  lib,
  stdenv,
  xorriso,
}:
stdenv.mkDerivation {
  pname = "xp-probe";
  version = "1";
  src = lib.fileset.toSource {
    root = ../dev/vm/xp-probe;
    fileset = ../dev/vm/xp-probe;
  };
  nativeBuildInputs = [ xorriso ];
  hardeningDisable = [ "all" ];
  buildPhase = ''
    runHook preBuild
    ${stdenv.cc.targetPrefix}windres -O coff -o probe-res.o probe.rc
    $CC -Os -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -mno-stack-arg-probe \
      -fno-asynchronous-unwind-tables -nostdlib -s -o xpprobe.exe probe.c probe-res.o \
      -Wl,-e,_entry -Wl,--subsystem,windows:5.01 \
      -Wl,--major-os-version,5,--minor-os-version,1 \
      -lkernel32 -luser32 -lgdi32 -luxtheme -lcomctl32 -lshell32 -ladvapi32
    $CC -Os -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -mno-stack-arg-probe \
      -fno-asynchronous-unwind-tables -nostdlib -s -shared -o xpmail.dll mail.c \
      -Wl,-e,_entry@12 -Wl,--kill-at -Wl,--major-os-version,5,--minor-os-version,1 \
      -lkernel32 -luser32
    mkdir cd
    cp xpprobe.exe xpmail.dll autorun.inf cd/
    xorriso -as mkisofs -quiet -V XPPROBE -J -o xpprobe.iso cd
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    install -Dm644 -t $out xpprobe.exe xpmail.dll xpprobe.iso
    runHook postInstall
  '';
}
