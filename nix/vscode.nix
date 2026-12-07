{
  lib,
  pkgs,
  config,
  ...
}:
let
  vscode = config.vscode;
  json = pkgs.formats.json { };
  python = config.languages.python.package.interpreter;
  merge-json = "${python} ${./_scripts/merge-json.py}";
  generated = json.generate "vscode-settings.json" vscode.settings;
in
{
  # create an option so other modules can define vscode config
  options.vscode = {
    settings = lib.mkOption {
      description = "Settings to generate for vscode with devenv";
      type = json.type;
      default = { };
    };
    extensions = lib.mkOption {
      description = "Extension IDs to recommend in vscode";
      type = lib.types.listOf lib.types.str;
      default = [ ];
    };
  };

  # generate the recommended extensions file so vscode prompts to install them
  config.files.".vscode/extensions.json".json = {
    recommendations = lib.unique vscode.extensions;
  };

  # generate settings.json from the devenv settings, keeping local changes.
  # a snapshot of what was generated last time is kept in the devenv state,
  # so anything in settings.json that differs from it is a local change,
  # is carried over on top of the newly generated settings
  config.tasks."gen:vscode" = {
    description = "Generate vscode settings.json, keeping local changes";
    exec = ''
      settings="$DEVENV_ROOT/.vscode/settings.json"
      snapshot="$DEVENV_STATE/vscode/settings.json"
      mkdir -p "$DEVENV_ROOT/.vscode"

      # if there is no existing snapshot, then backup the current settings file
      if [ ! -e "$snapshot" ] && [ -e "$settings" ]; then
        mv "$settings" "$settings.bak"
      fi

      # generate the new settings file, merging the json to preserve overriden values
      changes="$(${merge-json} diff "$snapshot" "$settings")"
      merged="$(${merge-json} gen ${generated} /dev/stdin <<< "$changes")"
      printf '%s\n' "$merged" > "$settings"

      # only record the new snapshot once settings.json is safely written
      install -Dm644 ${generated} "$snapshot"
    '';
    # settings.json used to be a devenv `files` symlink, let cleanup remove it first
    after = [ "devenv:files:cleanup" ];
    before = [ "devenv:enterShell" ];
  };

  # show which generated settings are being overridden locally
  config.enterShell = ''
    ${merge-json} check --label vscode ${generated} "$DEVENV_ROOT/.vscode/settings.json"
  '';
}
