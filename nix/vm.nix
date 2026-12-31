# The test VM: a NixOS system running the session. dev/vm/run.sh builds and boots it.
# It shares the host's /nix/store, so building it installs nothing, and every boot runs the
# current working tree. Throwaway and local-only, hence the fixed password.
{
  config,
  lib,
  pkgs,
  modulesPath,
  ...
}:

let
  # Fast iteration: if the host has run `make stage` (dev/vm/ctl reload does), run that build
  # from the shared repo instead of the packaged one, with the labwc it built into build/labwc
  # (the guest shares the host's /nix/store). Delete build/stage to test the package.
  vmSession = pkgs.writeShellScript "winxp-vm-session" ''
    # Draw the pointer into the frame, not on a cursor plane, so QEMU's screendumps
    # (dev/vm/ctl screenshot) show it, as XP's do.
    export WLR_NO_HARDWARE_CURSORS=1
    staged=/mnt/winxp/build/stage/usr/bin/winxp-session
    if [ -x "$staged" ]; then
      export WINXP_ASSETS=${config.programs.winxp-wayland.assetsDir}
      # The staged shell links the stock GTK, whose pangocairo and pangoft2 would be the stock
      # Pango's: the packaged session gets the patched Pango whole (module.nix), so this does too.
      export LD_LIBRARY_PATH=${(pkgs.callPackage ./pango.nix { }).out}/lib
      # The schemas the packaged winxp-xembed's wrapper gives it, for the staged one's XSETTINGS.
      export GSETTINGS_SCHEMA_DIR=${pkgs.glib.getSchemaPath pkgs.gsettings-desktop-schemas}
      # The Qt plugins ctl reload built (winxp-session puts the staged prefix's, none, first).
      if [ -d /mnt/winxp/build/qt/lib/qt-6/plugins ]; then
        export QT_PLUGIN_PATH=/mnt/winxp/build/qt/lib/qt-6/plugins
      fi
      if [ -x /mnt/winxp/build/labwc/bin/labwc ]; then
        export PATH="/mnt/winxp/build/labwc/bin:$PATH"
      fi
      exec "$staged"
    fi
    exec winxp-session
  '';

  # dev/vm/gtk-test.py, tray-test.py, xembed-test.py and qt-test.py, run from the shared repo, so
  # editing them rebuilds nothing: Python with PyGObject and the typelibs of both GTKs, or PySide6.
  gtkTest = pkgs.stdenv.mkDerivation {
    name = "gtk-test";
    dontUnpack = true;
    nativeBuildInputs = with pkgs; [
      wrapGAppsHook3
      gobject-introspection
      makeWrapper
    ];
    buildInputs = with pkgs; [
      gtk3
      gtk4
    ];
    installPhase = ''
      makeWrapper ${pkgs.python3.withPackages (p: [ p.pygobject3 ])}/bin/python3 $out/bin/gtk-test \
        --add-flags /mnt/winxp/dev/vm/gtk-test.py
      makeWrapper ${pkgs.python3.withPackages (p: [ p.pygobject3 ])}/bin/python3 $out/bin/tray-test \
        --add-flags /mnt/winxp/dev/vm/tray-test.py
      makeWrapper ${pkgs.python3.withPackages (p: [ p.pygobject3 ])}/bin/python3 $out/bin/xembed-test \
        --add-flags /mnt/winxp/dev/vm/xembed-test.py
      makeWrapper ${pkgs.python3.withPackages (p: [ p.pyside6 ])}/bin/python3 $out/bin/qt-test \
        --add-flags /mnt/winxp/dev/vm/qt-test.py
    '';
  };
in
{
  imports = [ "${modulesPath}/virtualisation/qemu-vm.nix" ];

  system.stateVersion = "26.11";
  networking.hostName = "winxp-test";
  # The reference XP's locale (English, United Kingdom), so the clock and dates compare.
  i18n.defaultLocale = "en_GB.UTF-8";

  programs.winxp-wayland.enable = true;

  users.users.winxp = {
    isNormalUser = true;
    password = "winxp";
    extraGroups = [
      "wheel"
      "video"
      "audio"
      "input"
    ];
  };
  security.sudo.wheelNeedsPassword = false;

  # Log straight into the session on boot. When it exits, greetd shows a text login that
  # starts it again (log in as winxp / winxp), or switch to tty2 for a plain console.
  # `systemctl restart greetd` (dev/vm/ctl reload) logs straight in again.
  services.greetd = {
    enable = true;
    settings = {
      initial_session = {
        command = "${vmSession}";
        user = "winxp";
      };
      default_session.command = "${lib.getExe' config.services.greetd.package "agreety"} --cmd ${vmSession}";
    };
  };

  # For Print (shell/src/print.rs). It has no printer until a scene adds one, which prints to
  # /dev/null (dev/vm/photos-test.sh).
  services.printing = {
    enable = true;
    extraFilesConf = "FileDevice Yes";
  };

  environment.systemPackages = with pkgs; [
    # Apps to test with.
    foot
    thunar
    gtkTest
    # What a staged build (build/stage) runs, which the package otherwise brings on its own PATH.
    config.programs.winxp-wayland.package.labwc
    libcanberra-gtk3
    dconf
    shared-mime-info
    xdg-user-dirs
    acl
    bubblewrap
  ];

  virtualisation = {
    # 1 GB, like the XP VM: the host is a WSL2 VM with 8 GB to share with builds.
    memorySize = 1024;
    cores = 4;
    diskSize = 8192;
    # 800x600 to match the XP reference VM, so screenshots compare pixel for pixel.
    qemu.options = [ "-device virtio-vga,xres=800,yres=600" ];
    # dev/vm/run.sh sets WINXP_REPO. The run script is a shell script, so this expands at boot.
    sharedDirectories = {
      repo = {
        source = ''"$WINXP_REPO"'';
        target = "/mnt/winxp";
      };
      # Original XP assets from tools/extract-assets, shared at runtime so they never enter the store.
      assets = {
        source = ''"$WINXP_REPO"/extracted/share'';
        target = config.programs.winxp-wayland.assetsDir;
      };
    };
    forwardPorts = [
      {
        from = "host";
        host.address = "127.0.0.1";
        host.port = 2222;
        guest.port = 22;
      }
    ];
  };

  # XP's 800x600. The guest's screen follows the size of QEMU's window, which first opens at the
  # boot console's size, so set the mode once the session is up; the unscaled window
  # (dev/vm/run.sh) then resizes to match. dev/vm/ctl mode changes it for the session.
  systemd.user.services.winxp-vm-mode = {
    description = "Set the test VM's screen to 800x600";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    serviceConfig.Type = "oneshot";
    script = ''
      output=$(${lib.getExe pkgs.wlr-randr} | head -1 | cut -d' ' -f1)
      ${lib.getExe pkgs.wlr-randr} --output "$output" --custom-mode 800x600
    '';
  };

  # SSH with the key dev/vm/run.sh makes for this VM (dev/vm/ssh.sh). The key is read from the
  # shared repo at boot because a pure flake can't see the git-ignored images/ folder.
  services.openssh.enable = true;
  systemd.services.winxp-ssh-key = {
    description = "Authorize the dev/vm SSH key";
    wantedBy = [ "multi-user.target" ];
    before = [ "sshd.service" ];
    unitConfig.RequiresMountsFor = "/mnt/winxp";
    serviceConfig.Type = "oneshot";
    script = ''
      key=/mnt/winxp/dev/vm/images/id_ed25519.pub
      if [ -f "$key" ]; then
        install -d -m700 -o winxp -g users /home/winxp/.ssh
        install -m600 -o winxp -g users "$key" /home/winxp/.ssh/authorized_keys
      fi
    '';
  };
}
