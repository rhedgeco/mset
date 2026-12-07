{ pkgs, ... }: {
  packages = with pkgs; [
    just # command runner
    just-lsp # language server
    just-formatter # formatter
  ];

  # requires the "just" zed extension
  zed.settings = {
    lsp.just-lsp.binary.path = "${pkgs.just-lsp}/bin/just-lsp";
    languages.Just = {
      language_servers = [ "just-lsp" ];
      formatter.external = {
        command = "${pkgs.just-formatter}/bin/just-formatter";
        arguments = [ "-" ];
      };
    };
  };
}
