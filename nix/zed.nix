{
  lib,
  pkgs,
  config,
  ...
}:
let
  zed = config.zed;
  json = pkgs.formats.json { };
  python = config.languages.python.package.interpreter;
  merge-json = "${python} ${./_scripts/merge-json.py}";
  generated = json.generate "zed-settings.json" zed.settings;
in
{
  # create an option so other modules can define zed config
  options.zed = {
    settings = lib.mkOption {
      description = "Settings to generate for zed with devenv";
      type = json.type;
      default = { };
    };
  };

  # generate settings.json from the devenv settings, keeping local changes.
  # a snapshot of what was generated last time is kept in the devenv state,
  # so anything in settings.json that differs from it is a local change,
  # is carried over on top of the newly generated settings
  config.tasks."gen:zed" = {
    description = "Generate zed settings.json, keeping local changes";
    exec = ''
      settings="$DEVENV_ROOT/.zed/settings.json"
      snapshot="$DEVENV_STATE/zed/settings.json"
      mkdir -p "$DEVENV_ROOT/.zed"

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
    before = [ "devenv:enterShell" ];
  };

  # show which generated settings are being overridden locally
  config.enterShell = ''
    ${merge-json} check --label zed ${generated} "$DEVENV_ROOT/.zed/settings.json"
  '';
}
