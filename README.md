# mset

Union, intersect, and difference JSON/JSONC files, preserving comments and formatting.

## Usage

```sh
mset union first.json second.json                # print to stdout
mset intersect first.json second.json -o out.json
mset difference first.json second.json
```

The output is written from `FIRST` as it is read, so its comments, formatting, and key order are kept. Objects are handled recursively, key by key. Arrays and other values are compared as a whole. Numbers that are numerically equal (e.g. `1` and `1.0`) count as the same.

Commas are only written between keys, so objects in the output never have trailing commas. All inputs are read before writing, so `-o` can point at either input. An empty file is treated as having no value.

### Union

Every key from both files. When a key is in both, the value from `FIRST` is kept. Keys only in `SECOND` are appended to the end of their object, with the comment lines directly above them and the comments inside their values, re-indented to match `FIRST`. If `FIRST` writes the object on one line, they're added on that line without the comment lines above them.

### Intersect

Only the keys that are in both files with the same value. A key whose values differ is dropped, along with the comment lines directly above it and the comments after it on the same line. A nested object is kept with just its matching keys, and dropped if none match.

```jsonc
// first.json          // second.json           // mset intersect first.json second.json
{                      {                        {
  "a": 1,                "a": 1,                  "a": 1,
  "b": 2,                "b": 3,                  "server": {
  "server": {            "server": {                "host": "x"
    "host": "x",           "host": "x",           }
    "port": 80             "port": 81           }
  }                      }
}                      }
```

### Difference

The opposite of intersect: `FIRST` without the keys that are in `SECOND` with the same value. Keys missing from `SECOND`, or whose values differ, are kept. A nested object is kept with just its differing keys, and dropped if none differ. If nothing is left, the result is `{}`.

### Three-way update

To update a generated file that may also be edited by hand, keep a snapshot of what was generated last time and combine the commands:

```sh
mset intersect settings.json snapshot.json -o unchanged.json  # values not edited locally
mset difference unchanged.json generated.json -o stale.json   # ...that were generated differently now
mset difference settings.json stale.json -o kept.json         # drop only those
mset union kept.json generated.json -o settings.json          # fill in new and updated values
cp generated.json snapshot.json
```

Local edits are kept, untouched values follow the generated file, and keys the generated file dropped are removed. Keys deleted locally come back from the generated file. A value that is regenerated moves to the end of its object.

Exit codes: `0` success, `1` error.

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
