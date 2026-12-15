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

{
  imports = [ "${modulesPath}/virtualisation/qemu-vm.nix" ];

  system.stateVersion = "26.11";
  networking.hostName = "winxp-test";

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
  services.greetd = {
    enable = true;
    settings = {
      initial_session = {
        command = "winxp-session";
        user = "winxp";
      };
      default_session.command = "${lib.getExe' config.services.greetd.package "agreety"} --cmd winxp-session";
    };
  };

  # Apps to test with.
  environment.systemPackages = with pkgs; [
    foot
    thunar
  ];

  virtualisation = {
    memorySize = 4096;
    cores = 4;
    diskSize = 8192;
    qemu.options = [ "-device virtio-vga" ];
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
