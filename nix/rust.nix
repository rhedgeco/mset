{
  pkgs,
  config,
  inputs,
  ...
}:
{
  # apply the rust overlay to get rust-bin in pkgs
  overlays = [ inputs.rust-overlay.overlays.default ];

  packages = with pkgs; [
    cargo-show-asm # analyzes rust assembly output
    cargo-nextest # fancier testing harness
  ];

  # stable owns the default cargo/rustc on PATH.
  languages.rust = {
    enable = true;
    channel = "stable";
    components = [
      "rustc"
      "cargo"
      "rust-std"
      "clippy"
      "rustfmt"
      "rust-analyzer"
    ];
  };

  # rust support is built into zed; no extension required
  zed.settings = {
    languages.Rust.language_servers = [ "rust-analyzer" ];
    lsp.rust-analyzer.binary.path = "${config.languages.rust.toolchain.rust-analyzer}/bin/rust-analyzer";
  };

  # requires the "rust-lang.rust-analyzer" extension
  vscode.extensions = [ "rust-lang.rust-analyzer" ];
  vscode.settings = {
    "rust-analyzer.server.path" = "${config.languages.rust.toolchain.rust-analyzer}/bin/rust-analyzer";
  };
}
