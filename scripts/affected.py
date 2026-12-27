#!/usr/bin/env python3
"""Select the crates of a change, and run the checks of the PR lane on them.

The `changes` job of `.github/workflows/ci.yaml` and the local run call this script, so both
select the same crates for the same changed files.

A selection is one of three values:

- `all`: the whole workspace. A file that forces a full run, or a file outside every crate and
  outside the paths with no Rust, selects it.
- a list of crate names: each crate with a changed file, and each crate that depends on one of
  them, directly or through another crate.
- empty: no file of the change feeds Rust code, for example a change to Markdown only.

The script also prints the input key of each image. The key is a hash of every file that the
binary of the image is built from and of the digests of the base images. So two commits with the
same key build the same image, and a change to one crate keeps the key of an image that does not
depend on it. A dev-dependency feeds only tests, so it selects a crate but does not enter a key. CD
reuses the image of a key that the registry holds. The command `image-keys` needs `docker buildx`
and access to the registries of the base images.

Commands:

    python3 scripts/affected.py select [--files-from FILE] [--base REF]
    python3 scripts/affected.py test [--profile NAME] [--crates SELECTION] [--base REF]
    python3 scripts/affected.py clippy [--crates SELECTION] [--base REF]
    python3 scripts/affected.py doc [--crates SELECTION] [--base REF]
    python3 scripts/affected.py image-keys

Without `--crates`, a command selects the crates from the files that differ from the merge base
with `--base` (default `origin/main`): committed, staged, unstaged, and untracked files.
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys
from collections import deque
from dataclasses import dataclass
from pathlib import PurePosixPath

ALL = "all"

# A change to one of these files can change the build or the tests of every crate.
FULL_RUN_PATHS = re.compile(
    r"^Cargo\.lock$"
    r"|^Cargo\.toml$"
    r"|^rust-toolchain\.toml$"
    r"|^\.config/"
    r"|^\.cargo/"
    r"|^\.github/workflows/ci\.yaml$"
    r"|^scripts/"
    # The tests of `api` read the fixtures, and `api` supports one version of each schema. It does
    # not depend on `gold`.
    r"|^gold/(?:contract|fixtures)/"
)

# A change to one of these files changes no Rust code and no test.
NO_RUST_PATHS = re.compile(r"\.md$|^docs/|^\.claude/")

# The files and folders outside the crate folders that every image is built from. `cd.yaml` holds
# the flags of `docker buildx build`.
IMAGE_ROOT_PATHS = (
    ".cargo",
    ".dockerignore",
    ".github/workflows/cd.yaml",
    "Cargo.lock",
    "Cargo.toml",
    "Dockerfile",
    "rust-toolchain.toml",
)

# The paths in a crate folder that no binary is built from: tests, benchmarks, examples, design
# documents, and Markdown. The path is relative to the crate folder.
NO_BUILD_PATHS = re.compile(r"^(?:tests|benches|examples|design)/|\.md$")

# An instruction of the `Dockerfile` that copies a binary from the build stage into an image.
COPY_BINARY = re.compile(r"^COPY\s+--from=build\s+\S*/release/([\w-]+)\s", re.IGNORECASE)

# An instruction `FROM` of the `Dockerfile`: its image and its stage name, if any.
FROM_INSTRUCTION = re.compile(
    r"^FROM\s+(?:--platform=\S+\s+)?(\S+)(?:\s+AS\s+(\S+))?", re.MULTILINE | re.IGNORECASE
)


@dataclass(frozen=True)
class Crate:
    """A crate of the workspace: its name, its folder relative to the root, and its dependencies.

    `dependencies` holds the workspace crates its binaries are built from: the normal and the build
    dependencies. `dev_dependencies` holds the workspace crates that only its tests, benchmarks, and
    examples use. A crate that is both a normal and a dev-dependency is in both sets.
    """

    name: str
    folder: str
    dependencies: frozenset
    dev_dependencies: frozenset = frozenset()


def crates_from_metadata(metadata):
    """Read the workspace crates from the output of `cargo metadata --no-deps`."""
    root = PurePosixPath(metadata["workspace_root"])
    folders = {}
    for package in metadata["packages"]:
        folder = PurePosixPath(package["manifest_path"]).parent
        folders[str(folder)] = package["name"]
    crates = []
    for package in metadata["packages"]:
        folder = PurePosixPath(package["manifest_path"]).parent
        dependencies = set()
        dev_dependencies = set()
        for dependency in package["dependencies"]:
            name = folders.get(dependency.get("path"))
            if name is None or name == package["name"]:
                continue
            (dev_dependencies if dependency["kind"] == "dev" else dependencies).add(name)
        crates.append(
            Crate(
                package["name"],
                str(folder.relative_to(root)),
                frozenset(dependencies),
                frozenset(dev_dependencies),
            )
        )
    return crates


def select(changed_files, crates):
    """Return the selection for the changed files: `ALL`, or a sorted list of crate names."""
    changed_crates = set()
    for path in changed_files:
        if FULL_RUN_PATHS.search(path):
            return ALL
        if NO_RUST_PATHS.search(path):
            continue
        crate = owning_crate(path, crates)
        # A file outside every crate can still feed one. For example, a test of `sec` reads
        # `deploy/workflows/`. So the whole workspace runs.
        if crate is None:
            return ALL
        changed_crates.add(crate)
    return sorted(with_dependents(changed_crates, crates))


def owning_crate(path, crates):
    """Return the name of the crate whose folder holds the path, or `None`."""
    owners = [
        crate for crate in crates if crate.folder != "." and path.startswith(crate.folder + "/")
    ]
    if not owners:
        return None
    return max(owners, key=lambda crate: len(crate.folder)).name


def with_dependents(names, crates):
    """Return the crates named, and each crate that depends on one of them, at any depth.

    A dev-dependency counts too, because a change to it can break the tests of the dependent.
    """
    dependents = {crate.name: set() for crate in crates}
    for crate in crates:
        for dependency in crate.dependencies | crate.dev_dependencies:
            dependents[dependency].add(crate.name)
    selected = set(names)
    queue = deque(names)
    while queue:
        for dependent in dependents[queue.popleft()]:
            if dependent not in selected:
                selected.add(dependent)
                queue.append(dependent)
    return selected


def with_dependencies(names, crates):
    """Return the crates named, and each workspace crate they are built from, at any depth.

    A dev-dependency does not count, because cargo builds no binary from it.
    """
    dependencies = {crate.name: crate.dependencies for crate in crates}
    selected = set(names)
    queue = deque(names)
    while queue:
        for dependency in dependencies[queue.popleft()]:
            if dependency not in selected:
                selected.add(dependency)
                queue.append(dependency)
    return selected


def image_binaries(dockerfile):
    """Return the pairs of image and binary of the `Dockerfile`, in order.

    An image is a stage that copies one binary from the stage `build`.
    """
    pairs = []
    stage = None
    for line in dockerfile.splitlines():
        instruction = FROM_INSTRUCTION.match(line)
        if instruction:
            stage = instruction.group(2)
            continue
        copy = COPY_BINARY.match(line)
        if copy and stage:
            pairs.append((stage, copy.group(1)))
    if not pairs:
        raise ValueError("the Dockerfile has no stage that copies a binary from the stage `build`")
    return pairs


def binary_packages(metadata):
    """Return the package of each binary of the workspace, from `cargo metadata --no-deps`."""
    return {
        target["name"]: package["name"]
        for package in metadata["packages"]
        for target in package["targets"]
        if "bin" in target["kind"]
    }


def base_images(dockerfile):
    """Return the images that the `FROM` instructions of the `Dockerfile` pull, in order.

    A `FROM` that names an earlier stage pulls no image.
    """
    stages = set()
    images = []
    for image, stage in FROM_INSTRUCTION.findall(dockerfile):
        if image not in stages and image not in images:
            images.append(image)
        if stage:
            stages.add(stage)
    return images


def image_input_files(package, crates, files):
    """Return the files that the binaries of the package are built from, sorted by path.

    `files` holds pairs of path and git object ID of every file of the commit. The result keeps
    the files of the package and of its normal and build dependencies, except `NO_BUILD_PATHS`,
    the manifest of every other crate, which cargo reads to load the workspace, and
    `IMAGE_ROOT_PATHS`.
    """
    built = with_dependencies({package}, crates)
    folders = [crate.folder for crate in crates if crate.name in built]
    manifests = {f"{crate.folder}/Cargo.toml" for crate in crates if crate.name not in built}

    def feeds_the_build(path):
        if path in manifests:
            return True
        if any(path == root or path.startswith(root + "/") for root in IMAGE_ROOT_PATHS):
            return True
        for folder in folders:
            if path.startswith(folder + "/"):
                return not NO_BUILD_PATHS.search(path[len(folder) + 1 :])
        return False

    return sorted((path, object_id) for path, object_id in files if feeds_the_build(path))


def image_key(objects, bases):
    """Return the SHA-256 of the image inputs and the base images, as 64 hex digits.

    `objects` holds pairs of path and git object ID. `bases` holds pairs of base image and the
    digest it resolves to.
    """
    lines = "".join(f"{path} {object_id}\n" for path, object_id in objects)
    lines += "".join(f"FROM {image} {digest}\n" for image, digest in bases)
    return hashlib.sha256(lines.encode("utf-8")).hexdigest()


def format_selection(selection):
    """Write a selection as one line: `all`, the crate names separated by spaces, or nothing."""
    if selection == ALL:
        return ALL
    return " ".join(selection)


def parse_selection(text):
    """Read a selection that `format_selection` wrote."""
    text = text.strip()
    if text == ALL:
        return ALL
    return sorted(text.split())


def package_flags(selection):
    """Return the cargo flags that build the selection."""
    if selection == ALL:
        return ["--workspace"]
    return [flag for name in selection for flag in ("-p", name)]


def test_commands(selection, profile):
    """Return the commands of the tests: nextest with the profile, then the doctests."""
    flags = package_flags(selection)
    nextest = ["cargo", "nextest", "run", *flags, "--all-features"]
    if profile != "default":
        nextest += ["--profile", profile]
    doctests = ["cargo", "test", "--doc", *flags, "--all-features"]
    return [nextest, doctests]


def clippy_commands(selection):
    """Return the command of clippy, which also fails on a compile error."""
    flags = package_flags(selection)
    return [["cargo", "clippy", *flags, "--all-targets", "--all-features", "--", "-D", "warnings"]]


def doc_commands(selection):
    """Return the command that builds the documentation."""
    flags = package_flags(selection)
    return [["cargo", "doc", "--no-deps", "--document-private-items", *flags, "--all-features"]]


def changed_files_from_git(base):
    """Return the files that differ from the merge base with `base`, untracked files included."""
    merge_base = git("merge-base", base, "HEAD").strip()
    tracked = git("diff", "--name-only", "--no-renames", merge_base).splitlines()
    untracked = git("ls-files", "--others", "--exclude-standard").splitlines()
    return sorted(set(tracked) | set(untracked))


def git(*arguments):
    """Run git and return its output."""
    return subprocess.run(["git", *arguments], check=True, capture_output=True, text=True).stdout


def git_files():
    """Return the pairs of path and git object ID of every file of `HEAD`."""
    return parse_ls_tree(git("ls-tree", "-r", "-z", "--full-tree", "HEAD"))


def parse_ls_tree(output):
    """Return the pairs of path and object ID from the output of `git ls-tree -r -z`.

    `-z` ends each entry with NUL and leaves each path unquoted, so a path with a tab, a quote, or
    a character outside ASCII comes out as it is in the tree.
    """
    files = []
    for entry in output.split("\0"):
        if entry:
            meta, path = entry.split("\t", 1)
            files.append((path, meta.split()[2]))
    return files


def base_image_digest(image):
    """Return the digest that the registry resolves the base image to now."""
    return subprocess.run(
        ["docker", "buildx", "imagetools", "inspect", image, "--format", "{{ .Manifest.Digest }}"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


def image_keys_of_head():
    """Return the image, the binary, and the input key of each image of `HEAD`."""
    dockerfile = git("show", "HEAD:Dockerfile")
    metadata = workspace_metadata()
    crates = crates_from_metadata(metadata)
    packages = binary_packages(metadata)
    files = git_files()
    bases = [(image, base_image_digest(image)) for image in base_images(dockerfile)]
    return [
        (image, binary, image_key(image_input_files(packages[binary], crates, files), bases))
        for image, binary in image_binaries(dockerfile)
    ]


def workspace_metadata():
    """Return the output of `cargo metadata --no-deps`."""
    output = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    return json.loads(output)


def workspace_crates():
    """Read the workspace crates from `cargo metadata`."""
    return crates_from_metadata(workspace_metadata())


def resolve_selection(arguments):
    """Return the selection that `--crates` names, or select it from the files of the change."""
    if getattr(arguments, "crates", None) is not None:
        return parse_selection(arguments.crates)
    if getattr(arguments, "files_from", None) == "-":
        files = read_paths(sys.stdin)
    elif getattr(arguments, "files_from", None) is not None:
        with open(arguments.files_from, encoding="utf-8") as source:
            files = read_paths(source)
    else:
        files = changed_files_from_git(arguments.base)
    return select(files, workspace_crates())


def read_paths(source):
    """Read one path per line, and skip empty lines."""
    return [line.strip() for line in source if line.strip()]


def run(commands):
    """Print and run each command. Stop at the first that fails, and return its exit code."""
    for command in commands:
        print("+ " + " ".join(command), file=sys.stderr, flush=True)
        code = subprocess.run(command, check=False).returncode
        if code != 0:
            return code
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    subcommands = parser.add_subparsers(dest="command", required=True)

    select_parser = subcommands.add_parser("select", help="print the selection")
    select_parser.add_argument(
        "--files-from", help="read the changed files from this file, one per line, or '-' for stdin"
    )
    select_parser.add_argument("--base", default="origin/main")

    for name in ("test", "clippy", "doc"):
        command_parser = subcommands.add_parser(name, help=f"run {name} on the selection")
        command_parser.add_argument(
            "--crates", help="the selection to use: 'all', or crate names separated by spaces"
        )
        command_parser.add_argument("--base", default="origin/main")
        if name == "test":
            command_parser.add_argument("--profile", default="default")

    subcommands.add_parser(
        "image-keys", help="print the image, the binary, and the input key of each image of HEAD"
    )

    arguments = parser.parse_args(argv)
    if arguments.command == "image-keys":
        for image, binary, key in image_keys_of_head():
            print(f"{image} {binary} {key}")
        return 0
    if getattr(arguments, "crates", None) is not None and not arguments.crates.strip():
        parser.error("--crates is empty: pass 'all' or crate names")
    selection = resolve_selection(arguments)

    if arguments.command == "select":
        print(format_selection(selection))
        return 0

    print(f"Selection: {format_selection(selection) or '(none)'}", file=sys.stderr, flush=True)
    if not selection:
        print("No changed file feeds Rust code, so nothing runs.", file=sys.stderr)
        return 0
    if arguments.command == "test":
        return run(test_commands(selection, arguments.profile))
    if arguments.command == "clippy":
        return run(clippy_commands(selection))
    return run(doc_commands(selection))


if __name__ == "__main__":
    sys.exit(main())
