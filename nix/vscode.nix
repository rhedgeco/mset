{
  lib,
  pkgs,
  config,
  ...
}:
let
  vscode = config.vscode;
  json = pkgs.formats.json { };
  mset = lib.getExe (pkgs.callPackage ../package.nix { });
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
  # so a three-way update can tell local changes (kept) from stale generated
  # values (updated), while preserving comments and formatting in settings.json
  config.tasks."gen:vscode" = {
    description = "Generate vscode settings.json, keeping local changes";
    exec = ''
      settings="$DEVENV_ROOT/.vscode/settings.json"
      snapshot="$DEVENV_STATE/vscode/settings.json"
      mkdir -p "$DEVENV_ROOT/.vscode"

      # missing files are read as empty. without a settings file it's generated
      # from scratch, and without a snapshot every existing value is kept
      current="$settings"
      from="$snapshot"
      [ -e "$settings" ] || current=/dev/null
      [ -e "$snapshot" ] || from=/dev/null

      # stale values are the ones still as last generated, but generated
      # differently now. only those are removed, so local changes and untouched
      # values keep their place and comments
      unchanged="$(${mset} intersect "$current" "$from")" || exit 1
      stale="$(${mset} difference <(printf '%s' "$unchanged") ${generated})" || exit 1
      kept="$(${mset} difference "$current" <(printf '%s' "$stale"))" || exit 1
      # then updated, new, and locally deleted values are filled in from generated.
      # $(...) drops the trailing newline, so it's added back
      ${mset} union <(printf '%s\n' "$kept") ${generated} -o "$settings" || exit 1

      # only record the new snapshot once settings.json is safely written
      install -Dm644 ${generated} "$snapshot"
    '';
    # settings.json used to be a devenv `files` symlink, let cleanup remove it first
    after = [ "devenv:files:cleanup" ];
    before = [ "devenv:enterShell" ];
  };

  # show which generated settings are being overridden locally
  config.enterShell = ''
    overrides="$(${mset} difference ${generated} "$DEVENV_ROOT/.vscode/settings.json" || true)"
    if [ -n "$overrides" ] && [ "$overrides" != "{}" ]; then
      echo "vscode: settings.json overrides generated settings:"
      printf '%s\n' "$overrides" | sed 's/^/  /'
    fi
  '';
}
