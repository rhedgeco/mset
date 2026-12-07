# mset

Merge and compare JSON/JSONC files. Comments and formatting in the base file are preserved.

## Usage

### Merge

```sh
mset merge base.jsonc overlay.json            # print to stdout
mset merge base.jsonc overlay.json -o out.jsonc
mset merge --keep-existing base.jsonc defaults.json
```

Deep-merges `overlay` into `base`. Nested objects are merged recursively; arrays and other values are replaced. New keys are appended to the end of their object.

With `--keep-existing`, only keys missing from `base` are added, and its existing values are never overwritten.

Comments in `base` are kept. Comments in `overlay` are not carried over.

### Check

```sh
mset check left.json right.json
```

Lists paths that exist in both files but have different values. Keys present in only one file are ignored.

```
.server.port: 8080 -> 9090
.server.tags[1]: "b" -> "c"
```

Exit codes: `0` no differences, `1` differences found, `2` error.

## Install

### Nix flake

```nix
{
  inputs.mset.url = "github:rhedgeco/mset";

  # use the package directly
  environment.systemPackages = [ inputs.mset.packages.${pkgs.system}.default ];

  # or via the overlay, which provides `pkgs.mset`
  nixpkgs.overlays = [ inputs.mset.overlays.default ];
}
```

Or run it directly with `nix run github:rhedgeco/mset -- --help`.

### Cargo

```sh
cargo install --path .
```

## Development

The dev environment is managed by [devenv](https://devenv.sh); with direnv it loads automatically, otherwise run `devenv shell`.

```sh
cargo build
cargo clippy
nix build   # build the flake package (files must be tracked by git)
```
