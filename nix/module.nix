# NixOS module: programs.winxp-wayland.enable = true adds the "Windows XP" session and what a
# wlroots session needs to run it. Later phases (greeter, Plymouth, sound events) add options here.
{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.programs.winxp-wayland;
in
{
  options.programs.winxp-wayland = {
    enable = lib.mkEnableOption "the winxp-wayland desktop session";

    package = lib.mkOption {
      type = lib.types.package;
      # The flake's nixosModules.default sets it: the package needs the flake's crane input.
      defaultText = lib.literalExpression "winxp-wayland from this flake";
      description = "The winxp-wayland package.";
    };

    assetsDir = lib.mkOption {
      # A string, not a path: a path would be copied into the world-readable Nix store, and
      # these are Microsoft's files.
      type = lib.types.str;
      default = "/var/lib/winxp-wayland/assets";
      description = ''
        Folder holding original Windows XP assets, laid out like share/ (winxp/wallpaper,
        fonts/winxp, sounds/winxp). Fill it with tools/extract-assets --to. They are read at
        runtime and never enter the Nix store. Without them the session uses look-alikes.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ];
    services.displayManager.sessionPackages = [ cfg.package ];
    # winxp-session.target, which the session starts to bring up graphical-session.target.
    systemd.packages = [ cfg.package ];
    environment.sessionVariables.WINXP_ASSETS = cfg.assetsDir;

    # Every app's text as wide and placed as XP's: swap in the patched Pango (pango.nix) and Qt
    # (qtbase.nix) system-wide. It rewrites the store paths that depend on them rather than
    # rebuilding them, as an overlay would. Built from the system's own, so they stay
    # ABI-compatible. `out`, the libraries and typelibs: Pango's default output is `bin`.
    system.replaceDependencies.replacements = [
      {
        oldDependency = pkgs.pango.out;
        newDependency = (pkgs.callPackage ./pango.nix { }).out;
      }
      {
        oldDependency = pkgs.qt6.qtbase.out;
        newDependency = (pkgs.callPackage ./qtbase.nix { }).out;
      }
    ];
    systemd.tmpfiles.rules = [ "d ${cfg.assetsDir} 0755 root root -" ];

    # What a wlroots session expects from the system.
    hardware.graphics.enable = lib.mkDefault true;
    security.polkit.enable = lib.mkDefault true;
    programs.dconf.enable = lib.mkDefault true;
    # trash:///, which the Recycle Bin opens and counts.
    services.gvfs.enable = lib.mkDefault true;
    xdg.portal = {
      enable = lib.mkDefault true;
      wlr.enable = lib.mkDefault true;
      extraPortals = [ pkgs.xdg-desktop-portal-gtk ];
      config.winxp.default = lib.mkDefault [
        "wlr"
        "gtk"
      ];
    };

    # XP without its sounds isn't XP.
    services.pipewire = {
      enable = lib.mkDefault true;
      pulse.enable = lib.mkDefault true;
    };
    security.rtkit.enable = lib.mkDefault true;
  };
}
