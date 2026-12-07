# mset

Update and compare JSON/JSONC files, preserving comments and formatting.

## Usage

### Update

```sh
mset update settings.json --from snapshot.json --to generated.json            # print to stdout
mset update settings.json --from snapshot.json --to generated.json -o settings.json
```

A three-way update for files that are generated but also edited by hand. `--from` is what the file was last generated from, and `--to` is the new generated version:

| Key in `FILE`            | Result                                                   |
| ------------------------ | -------------------------------------------------------- |
| Unchanged from `--from`  | Updated to `--to`, or removed if `--to` dropped it       |
| Changed or added locally | Kept                                                     |
| Deleted locally          | Stays deleted (use `--restore-deleted` to bring it back) |
| New in `--to`            | Appended to the end of its object                        |

Objects are updated recursively; arrays and other values are replaced as a whole. The file is edited in place in memory, so its comments, formatting, and key order are kept. Removed keys take the comment lines directly above them along.

All inputs are read before writing, so `-o` can point at `FILE` itself. An empty file is treated as having no value (`--from /dev/null` when there is no snapshot yet).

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
