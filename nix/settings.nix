{
  lib,
  pkgs,
  config,
  ...
}:
let
  json = pkgs.formats.json { };
  mset = lib.getExe (pkgs.callPackage ../package.nix { });

  files = lib.mapAttrsToList (name: cfg: {
    inherit name;
    inherit (cfg) path;
    file = lib.escapeShellArg cfg.path;
    generated = json.generate "${name}-settings.json" cfg.json;
  }) config.settings;
in
{
  # create an option so other modules can generate settings files
  options.settings = lib.mkOption {
    description = "Settings files to generate, keeping local changes";
    default = { };
    type = lib.types.attrsOf (
      lib.types.submodule {
        options = {
          path = lib.mkOption {
            description = "Path of the settings file, relative to the devenv root";
            type = lib.types.str;
          };
          json = lib.mkOption {
            description = "JSON settings to generate";
            type = json.type;
            default = { };
          };
        };
      }
    );
  };

  # generate each settings file from the devenv settings, keeping local changes.
  # a snapshot of what was generated last time is kept in the devenv state,
  # so a three-way update can tell local changes (kept) from stale generated
  # values (updated), while preserving comments and formatting in the file
  config.tasks = lib.listToAttrs (
    map (
      f:
      lib.nameValuePair "gen:${f.name}" {
        description = "Generate ${f.name} ${f.path}, keeping local changes";
        exec = ''
          settings="$DEVENV_ROOT"/${f.file}
          snapshot="$DEVENV_STATE/settings"/${f.file}
          mkdir -p "$(dirname "$settings")"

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
          stale="$(${mset} difference <(printf '%s' "$unchanged") ${f.generated})" || exit 1
          kept="$(${mset} difference "$current" <(printf '%s' "$stale"))" || exit 1
          # then updated, new, and locally deleted values are filled in from generated.
          # $(...) drops the trailing newline, so it's added back
          ${mset} union <(printf '%s\n' "$kept") ${f.generated} -o "$settings" || exit 1

          # only record the new snapshot once the settings file is safely written
          install -Dm644 ${f.generated} "$snapshot"
        '';
        # the file may previously have been a devenv `files` symlink, let cleanup remove it first
        after = [ "devenv:files:cleanup" ];
        before = [ "devenv:enterShell" ];
      }
    ) files
  );

  # show which generated settings are being overridden locally
  config.enterShell = lib.concatMapStrings (f: ''
    overrides="$(${mset} difference ${f.generated} "$DEVENV_ROOT"/${f.file} || true)"
    if [ -n "$overrides" ] && [ "$overrides" != "{}" ]; then
      echo ${lib.escapeShellArg "${f.name}: ${f.path} overrides generated settings:"}
      printf '%s\n' "$overrides" | sed 's/^/  /'
    fi
  '') files;
}
