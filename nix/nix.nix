{ pkgs, ... }:
let
  # nix-ide can't pass args to the server, so wrap `devenv lsp` in a script
  nixd-wrapper = pkgs.writeShellScript "nixd-wrapper" ''
    exec ${pkgs.devenv}/bin/devenv lsp "$@"
  '';
in
{
  packages = with pkgs; [
    # language servers and static analyzers
    statix
    deadnix
    nixd
  ];

  # requires the "nix" zed extension
  # uses devenv's nixd integration https://devenv.sh/lsp/
  zed.settings = {
    languages.Nix.language_servers = [ "nixd" ];
    lsp.nixd.binary = {
      path = "${pkgs.devenv}/bin/devenv";
      arguments = [ "lsp" ];
    };
  };

  # requires the "jnoortheen.nix-ide" extension
  vscode.extensions = [ "jnoortheen.nix-ide" ];
  vscode.settings = {
    "nix.enableLanguageServer" = true;
    "nix.serverPath" = "${nixd-wrapper}";
    "nix.serverSettings.nixd" = { };
  };
}
