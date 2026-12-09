{
  lib,
  pkgs,
  config,
  ...
}:
let
  vscode = config.vscode;
  json = pkgs.formats.json { };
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

  # generate settings.json from the devenv settings, keeping local changes
  config.settings.vscode = {
    path = ".vscode/settings.json";
    json = vscode.settings;
  };
}
