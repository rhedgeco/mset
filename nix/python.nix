{ pkgs, config, ... }:
let
  venv = "${config.env.DEVENV_STATE}/venv";
in
{
  # python for the project's helper scripts (see nix/_scripts).
  # packages come from nix so they're cached and don't need pypi. scripts and tasks
  # should use the base interpreter (config.languages.python.package.interpreter),
  # the venv in $DEVENV_STATE/venv is only for ad hoc pip installs in the shell
  languages.python = {
    enable = true;
    package = pkgs.python3.withPackages (ps: [
      ps.json5 # used by nix/_scripts/merge-json.py
    ]);
    venv.enable = true;
  };

  # python support is built into zed; no extension required
  zed.settings = {
    # use devenv's pyright instead of basedpyright, keeping zed's other defaults (e.g. ruff)
    languages.Python.language_servers = [
      "pyright"
      "!basedpyright"
      "..."
    ];
    lsp.pyright = {
      binary = {
        path = "${config.languages.python.lsp.package}/bin/pyright-langserver";
        arguments = [ "--stdio" ];
      };
      settings.python.pythonPath = "${venv}/bin/python";
    };
  };

  # requires the "ms-python.python" extension
  vscode.extensions = [ "ms-python.python" ];
  vscode.settings = {
    "python.defaultInterpreterPath" = "${venv}/bin/python";
  };
}
