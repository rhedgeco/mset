{
  lib,
  pkgs,
  config,
  ...
}:
let
  json = pkgs.formats.json { };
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

  # generate settings.json from the devenv settings, keeping local changes
  config.settings.zed = {
    path = ".zed/settings.json";
    json = config.zed.settings;
  };
}
