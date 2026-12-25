self:
{ config, lib, pkgs, ... }:
let cfg = config.programs.asciiwm;
in {
  options.programs.asciiwm = {
    enable = lib.mkEnableOption "AsciiWm, an infinite canvas drawn in characters: the asciiwm command and an entry on the login screen";
    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalMD "the package of this flake";
      description = "The AsciiWm package to use.";
    };
  };
  config = lib.mkIf cfg.enable {
    environment.systemPackages = [ cfg.package ] ++ (with pkgs; [ swayidle brightnessctl playerctl ]);
    services.displayManager.sessionPackages = [ cfg.package ];
    fonts.packages = cfg.package.fonts;
    hardware.graphics.enable = lib.mkDefault true;
    security.polkit.enable = lib.mkDefault true;
    security.pam.services.awm-lock = { };  # without it no password opens the lock screen
    xdg.portal = {
      enable = lib.mkDefault true;
      extraPortals = [ pkgs.xdg-desktop-portal-gtk pkgs.xdg-desktop-portal-wlr ];
      configPackages = [ cfg.package ];
    };
  };
}
