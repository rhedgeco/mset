{
  lib,
  pkgs,
  config,
  ...
}:
let
  zed = config.zed;
  json = pkgs.formats.json { };
  mset = lib.getExe (pkgs.callPackage ../package.nix { });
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
  # so a three-way update can tell local changes (kept) from stale generated
  # values (updated), while preserving comments and formatting in settings.json
  config.tasks."gen:zed" = {
    description = "Generate zed settings.json, keeping local changes";
    exec = ''
      settings="$DEVENV_ROOT/.zed/settings.json"
      snapshot="$DEVENV_STATE/zed/settings.json"
      mkdir -p "$DEVENV_ROOT/.zed"

      # missing files are read as empty. without a settings file there are no
      # local changes to keep, so it's generated from scratch
      current="$settings"
      from="$snapshot"
      if [ ! -e "$settings" ]; then
        current=/dev/null
        from=/dev/null
      fi
      [ -e "$snapshot" ] || from=/dev/null

      ${mset} update "$current" --from "$from" --to ${generated} -o "$settings" --restore || exit 1

      # only record the new snapshot once settings.json is safely written
      install -Dm644 ${generated} "$snapshot"
    '';
    before = [ "devenv:enterShell" ];
  };

  # show which generated settings are being overridden locally
  config.enterShell = ''
    overrides="$(${mset} check ${generated} "$DEVENV_ROOT/.zed/settings.json" || true)"
    if [ -n "$overrides" ]; then
      echo "zed: settings.json overrides generated settings:"
      printf '%s\n' "$overrides" | sed 's/^/  /'
    fi
  '';
}
