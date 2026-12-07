"""Merge an overrides JSON file on top of a base JSON file.

Usage:
  merge-json.py diff BASE CURRENT      print the values CURRENT adds or changes vs BASE
  merge-json.py gen BASE OVERRIDES     print the merged JSON to stdout
  merge-json.py check BASE OVERRIDES   print the values OVERRIDES replaces in BASE
                                       (colored when printing to a terminal, unless NO_COLOR is set)

`diff` and `gen` are inverses: `gen BASE (diff BASE CURRENT)` reproduces CURRENT,
except for keys CURRENT removed, which can't be expressed as overrides.

All files may contain comments and trailing commas (JSONC/JSON5). Objects are
merged recursively and values from OVERRIDES win; anything else (including arrays)
is replaced as a whole. A missing or empty file is treated as `{}`.
"""

import argparse
import json
import os
import re
import sys

import json5


def load(path):
    """Load a JSONC object, treating a missing or empty file as an empty object."""
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as file:
        text = file.read()
    try:
        value = json5.loads(text) if text.strip() else {}
    except ValueError as error:
        sys.exit(f"merge-json: couldn't parse {path}: {error}")
    if not isinstance(value, dict):
        sys.exit(f"merge-json: {path} must contain a JSON object")
    return value


def merge(base, overrides, path=(), replaced=None):
    """Recursively merge overrides into base.

    Every value in overrides that replaces a different value in base is appended
    to `replaced` as (path, base value, override value).
    """
    if replaced is None:
        replaced = []
    merged = dict(base)
    for key, value in overrides.items():
        key_path = (*path, key)
        if key not in base:
            merged[key] = value
        elif isinstance(base[key], dict) and isinstance(value, dict):
            merged[key] = merge(base[key], value, key_path, replaced)
        else:
            if value != base[key]:
                replaced.append((key_path, base[key], value))
            merged[key] = value
    return merged


def changes(base, current):
    """Return the parts of current that are new or different from base."""
    result = {}
    for key, value in current.items():
        if key not in base:
            result[key] = value
        elif isinstance(base[key], dict) and isinstance(value, dict):
            nested = changes(base[key], value)
            if nested:
                result[key] = nested
        elif value != base[key]:
            result[key] = value
    return result


def diff(base, current):
    json.dump(changes(base, current), sys.stdout, indent=2)
    sys.stdout.write("\n")


def gen(base, overrides):
    json.dump(merge(base, overrides), sys.stdout, indent=2)
    sys.stdout.write("\n")


def check(base, overrides, label=None):
    replaced = []
    merge(base, overrides, replaced=replaced)
    if not replaced:
        return

    color = sys.stdout.isatty() and not os.environ.get("NO_COLOR")

    def style(text, code):
        return f"\033[{code}m{text}\033[0m" if color else text

    def show(value):
        # nix store hashes are long and meaningless to a reader, so elide them
        return re.sub(r"/nix/store/[a-z0-9]{32}-", "/nix/store/...-", json.dumps(value))

    count = len(replaced)
    header = f"user overrides {count} generated setting{'' if count == 1 else 's'}"
    print(f"{style(label + ':', '1;35')} {header}" if label else header)
    for path, old, new in replaced:
        key = style(".".join(path), "1;36")
        print(f"  {key} = {style(show(new), '32')} {style(f'(was {show(old)})', '2')}")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    modes = parser.add_subparsers(dest="mode", required=True)
    for name, run, help, second in (
        ("diff", diff, "print the values CURRENT adds or changes vs BASE", "current"),
        ("gen", gen, "print the merged JSON to stdout", "overrides"),
        ("check", check, "print the values OVERRIDES replaces in BASE", "overrides"),
    ):
        mode = modes.add_parser(name, help=help)
        mode.add_argument("base", help="base JSON file")
        mode.add_argument("other", metavar=second.upper(), help=f"{second} JSON file")
        mode.set_defaults(run=run)
    modes.choices["check"].add_argument("--label", help="name to prefix the output with")

    args = vars(parser.parse_args())
    run = args.pop("run")
    del args["mode"]
    run(load(args.pop("base")), load(args.pop("other")), **args)


if __name__ == "__main__":
    main()
