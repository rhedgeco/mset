{ pkgs, ... }: {
  packages = with pkgs; [
    biome # formatter
  ];

  # JSON/JSONC support is built into zed; no extension required
  zed.settings.languages = {
    JSON.formatter.external = {
      command = "${pkgs.biome}/bin/biome";
      arguments = [
        "format"
        "--stdin-file-path={buffer_path}"
      ];
    };
    JSONC.formatter.external = {
      command = "${pkgs.biome}/bin/biome";
      arguments = [
        "format"
        "--stdin-file-path={buffer_path}"
      ];
    };
  };

  # requires the "biomejs.biome" extension
  vscode.extensions = [ "biomejs.biome" ];
  vscode.settings = {
    "biome.lsp.bin" = "${pkgs.biome}/bin/biome";
    "[json]"."editor.defaultFormatter" = "biomejs.biome";
    "[jsonc]"."editor.defaultFormatter" = "biomejs.biome";
  };
}
