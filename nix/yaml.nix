{ pkgs, ... }: {
  packages = with pkgs; [
    yaml-language-server
  ];

  # YAML support is built into zed; no extension required
  zed.settings = {
    languages.YAML.language_servers = [ "yaml-language-server" ];
    lsp.yaml-language-server.binary = {
      path = "${pkgs.yaml-language-server}/bin/yaml-language-server";
      arguments = [ "--stdio" ];
    };
  };

  # requires the "redhat.vscode-yaml" extension
  vscode.extensions = [ "redhat.vscode-yaml" ];
  vscode.settings = {
    "yaml.server.path" = "${pkgs.yaml-language-server}/bin/yaml-language-server";
    "[yaml]"."editor.defaultFormatter" = "redhat.vscode-yaml";
  };
}
