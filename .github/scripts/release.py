"""Prepare native Symplex builds and guard draft creation in GitHub Actions."""

import json
import os
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path
from tempfile import TemporaryDirectory

# Public package name, GitHub runner and required native Rust host.
TARGETS = {
    "linux-x86_64": ("ubuntu-24.04", "x86_64-unknown-linux-gnu"),
    "linux-arm64": ("ubuntu-24.04-arm", "aarch64-unknown-linux-gnu"),
    "macos-arm64": ("macos-15", "aarch64-apple-darwin"),
    "macos-x86_64": ("macos-15-intel", "x86_64-apple-darwin"),
    "windows-x86_64": ("windows-2025", "x86_64-pc-windows-msvc"),
}


def archive_name(version, target):
    extension = "zip" if target.startswith("windows-") else "tar.gz"
    return f"symplex-{version}-{target}.{extension}"


def release_tag(event, ref, version):
    if event == "workflow_dispatch":
        return None
    tag = f"v{version}"
    if event != "push" or ref != f"refs/tags/{tag}":
        raise ValueError(f"Expected a push of {tag} to match symplex-cli")
    return tag


def prepare():
    command = ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]
    metadata = json.loads(subprocess.check_output(command, timeout=60))
    (version,) = [p["version"] for p in metadata["packages"] if p["name"] == "symplex-cli"]
    tag = release_tag(os.environ["GITHUB_EVENT_NAME"], os.environ["GITHUB_REF"], version)
    builds = [
        {"target": key, "runner": runner, "archive": archive_name(version, key)}
        for key, (runner, _) in TARGETS.items()
    ]
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"version={version}", file=output)
        print(f"tag={tag or ''}", file=output)
        print(f"builds={json.dumps(builds)}", file=output)


def gh(*args):
    output = subprocess.check_output(["gh", *args], timeout=180)
    if args[0] == "api":
        return json.loads(output)
    print(output.decode().strip())


def releases_for(tag):
    # The by-tag endpoint only returns published releases. Include private drafts.
    pages = gh("api", "repos/{owner}/{repo}/releases", "--paginate", "--slurp")
    return [r for page in pages for r in page if r["tag_name"] == tag]


def create_draft(tag, commit, directory):
    files = sorted(directory / archive_name(tag[1:], target) for target in TARGETS)
    if sorted(directory.iterdir()) != files or not all(
        p.is_file() and p.stat().st_size for p in files
    ):
        raise ValueError("Expected five nonempty release archives")

    git = "repos/{owner}/{repo}/git"
    ref = gh("api", f"{git}/ref/tags/{tag}")["object"]
    if ref["type"] == "tag":  # Peel an annotated tag to its target.
        ref = gh("api", f"{git}/tags/{ref['sha']}")["object"]
    if ref["type"] != "commit" or ref["sha"] != commit:
        raise ValueError(f"{tag} no longer points to the build commit")
    if releases_for(tag):
        raise ValueError(f"A draft or published release already exists for {tag}")

    # Creation and uploads are separate requests. Never delete or replace assets.
    review = f"Please review the possible partial draft for {tag} before retrying"
    try:
        gh("release", "create", tag, "--draft", "--verify-tag", "--title", tag, *map(str, files))
        matches = releases_for(tag)
    except (subprocess.SubprocessError, ValueError) as error:
        raise RuntimeError(review) from error
    if len(matches) != 1 or not matches[0]["draft"]:
        raise RuntimeError(review)
    assets = matches[0]["assets"]
    if sorted(a["name"] for a in assets) != sorted(p.name for p in files) or any(
        a["state"] != "uploaded" for a in assets
    ):
        raise RuntimeError(review)


def package(root, version, target):
    windows = target.startswith("windows-")
    binary = "symplex.exe" if windows else "symplex"
    files = [root / "target/release" / binary, root / "LICENSE"]
    archive = root / "dist" / archive_name(version, target)
    archive.parent.mkdir(exist_ok=True)
    if windows:
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as output:
            for path in files:
                output.write(path, path.name)
    else:
        with tarfile.open(archive, "w:gz") as output:
            for path in files:
                output.add(path, arcname=path.name)
    return archive


def smoke_test(root, version):
    binary = root / ("symplex.exe" if os.name == "nt" else "symplex")
    actual = subprocess.check_output([binary, "--version"], timeout=15)
    if actual.strip() != f"symplex {version}".encode():
        raise ValueError("Packaged version does not match Cargo")
    (root / "fixture.rs").write_bytes(b"fn main() {}\n")
    report = subprocess.check_output(
        [binary, "scan", ".", "--local", "--mode", "advisory", "--format", "json"],
        cwd=root,
        timeout=30,
    )
    coverage = json.loads(report)["coverage"]
    if not coverage["complete"] or coverage["analyzed"] != 1:
        raise ValueError("Expected complete coverage of one Rust file")


def package_and_check(target, version):
    host = TARGETS[target][1]
    rust = subprocess.check_output(["rustc", "-vV"], text=True)
    if f"host: {host}" not in rust.splitlines():
        raise ValueError(f"Expected native Rust host {host}, got {rust}")
    print(f"Packaging {host}")
    archive = package(Path.cwd(), version, target)
    with TemporaryDirectory() as temp:
        shutil.unpack_archive(archive, temp)
        if (Path(temp) / "LICENSE").read_bytes() != Path("LICENSE").read_bytes():
            raise ValueError("Incorrect packaged license")
        smoke_test(Path(temp), version)


if __name__ == "__main__":
    args = sys.argv[1:]
    if args == ["prepare"]:
        prepare()
    elif len(args) == 2 and args[0] == "package":
        package_and_check(args[1], os.environ["VERSION"])
    elif args == ["draft"]:
        tag = release_tag(
            os.environ["GITHUB_EVENT_NAME"], os.environ["GITHUB_REF"], os.environ["VERSION"]
        )
        if tag:
            create_draft(tag, os.environ["GITHUB_SHA"], Path("dist"))
    else:
        sys.exit("Expected prepare, package TARGET or draft")
