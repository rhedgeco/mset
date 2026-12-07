{ pkgs, ... }: {
  packages = with pkgs; [
    tombi # toml language server
  ];

  # requires the "toml" zed extension
  zed.settings = {
    languages.TOML.language_servers = [ "tombi" ];
    lsp.tombi.binary = {
      path = "${pkgs.tombi}/bin/tombi";
      arguments = [ "lsp" ];
    };
  };

  # requires the "tombi-toml.tombi" extension
  vscode.extensions = [ "tombi-toml.tombi" ];
  vscode.settings = {
    "tombi.lsp.server.path" = "${pkgs.tombi}/bin/tombi";
    "[toml]"."editor.defaultFormatter" = "tombi-toml.tombi";
  };
}
