#!/usr/bin/env python3
"""Licence notices for everything linked into the shipped binary.

usage: notices.py <out dir>
       notices.py --check    only check that the tools it needs are installed

Writes third-party-notices.txt (crates, from cargo-about) and
rust-standard-library-notices.html (from the Rust toolchain).
Exits 1 when a crate's licence isn't accepted in about.toml or its text can't be found.
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Upstream licence texts for crates published without one: <repository>.<SPDX id>.txt
FALLBACKS = ROOT / "resources/licenses"
# Crates whose own licence files cargo-about can't match. Read by hand: together, a crate's
# files cover its whole licence, so they ship as they are.
READ_BY_HAND = {"dpi", "exr", "libm"}

LICENSE_FILE = re.compile(r"(un)?licen[cs]e|copying", re.I)
NOTICE_FILE = re.compile(r"(notice|copyright)(\.(txt|md))?$", re.I)
RULE = "=" * 80


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def fail(message):
    sys.exit(f"notices: {message}")


def read(path):
    return path.read_text(encoding="utf-8", errors="replace")


def package_files(crate, pattern):
    folder = Path(crate["manifest_path"]).parent
    return [read(f) for f in sorted(folder.iterdir()) if f.is_file() and pattern.match(f.name)]


def licence_comments(source):
    """The licence comments of a source file: cargo-about returns the whole file."""
    blocks = re.findall(r"/\*.*?\*/|(?:^[ \t]*//[^\n]*\n?)+", source, re.S | re.M)
    kept = [b for b in blocks if re.search(r"copyright|permission is hereby granted", b, re.I)]
    lines = "\n".join(kept).splitlines()
    return "\n".join(re.sub(r"^\s*(/\*+|\*+/|\*)?\s?(//+)?!? ?", "", line) for line in lines)


def fallback(crate, licence):
    repository = re.sub(r"^https?://|\.git$", "", (crate["repository"] or "").rstrip("/"))
    # Some crates link to their folder in the repository.
    repository = re.sub(r"/tree/.*", "", repository)
    return FALLBACKS / f"{repository.replace('/', '-')}.{licence}.txt"


def licence_texts(licence, crate):
    """The texts to ship for one crate under one licence, or None if there are none."""
    if licence["source_path"]:
        if LICENSE_FILE.match(Path(licence["source_path"]).name):
            return [licence["text"]]
        text = licence_comments(licence["text"])
        return [text] if text.strip() else None
    if crate["name"] in READ_BY_HAND:
        return package_files(crate, LICENSE_FILE) or None
    path = fallback(crate, licence["id"])
    return [read(path)] if path.is_file() else None


def tidy(text):
    """Without trailing spaces and blank edges, so that equal licences compare equal."""
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    if subprocess.run(["cargo", "about", "--version"], capture_output=True).returncode != 0:
        fail("cargo-about is missing. Install it:\n    cargo install --locked cargo-about --features cli")
    toolchain = run("rustc", "-vV")
    target = re.search(r"^host: (.+)$", toolchain, re.M).group(1)
    std = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust/COPYRIGHT-library.html"
    if not std.is_file():
        fail(f"the Rust toolchain has no standard library notices at {std}")
    if sys.argv[1] == "--check":
        return
    out = Path(sys.argv[1])

    try:
        # --offline: the result depends on Cargo.lock only. The build needs the same crates anyway.
        run("cargo", "fetch", "--locked", "--target", target)
        about = json.loads(
            run(
                *("cargo", "about", "generate", "--locked", "--offline", "--fail"),
                *("--format", "json", "--target", target),
                *("--config", "about.toml", "--manifest-path", "app/Cargo.toml"),
            )
        )
    except subprocess.CalledProcessError as error:
        fail(f"`{' '.join(error.cmd[:3])}` failed. A licence that isn't accepted: see about.toml")

    crates = {entry["package"]["id"]: entry["package"] for entry in about["crates"]}
    # The notices promise unmodified crates.io sources.
    elsewhere = [c["name"] for c in crates.values()
                 if c["source"] != "registry+https://github.com/rust-lang/crates.io-index"]
    if elsewhere:
        fail(f"not from crates.io, so the notices' source addresses would be wrong: {elsewhere}")
    used_by = {}  # text -> {crate label}
    covered = set()
    missing = []
    for licence in about["licenses"]:
        for user in licence["used_by"]:
            crate = user["crate"]
            label = f"{crate['name']} {crate['version']}"
            texts = licence_texts(licence, crate)
            if texts is None:
                missing.append(
                    f"{label}: no {licence['id']} text. Save the one from "
                    f"{crate['repository']} as {fallback(crate, licence['id'])}"
                )
                continue
            covered.add(crate["id"])
            for text in texts:
                used_by.setdefault(tidy(text), set()).add(label)
    missing += [f"{crates[i]['name']}: no licence found" for i in crates.keys() - covered
                if not any(m.startswith(crates[i]["name"] + " ") for m in missing)]
    if missing:
        fail("licence texts missing:\n  " + "\n  ".join(sorted(missing)))
    if not crates:
        fail("cargo-about listed no crates")

    for crate in crates.values():
        for text in package_files(crate, NOTICE_FILE):
            used_by.setdefault(tidy(text), set()).add(f"{crate['name']} {crate['version']}")

    rows = sorted(crates.values(), key=lambda c: (c["name"], c["version"]))
    parts = [
        "THIRD-PARTY NOTICES\n\n"
        "This app includes the open-source Rust crates listed here, under the licences that\n"
        "follow. It also includes the Rust standard library: see\n"
        "rust-standard-library-notices.html.\n\n"
        "Every crate is used unmodified. Its source code, including that of crates under the\n"
        "Mozilla Public License 2.0, is available at the address next to its name.\n"
    ]
    for crate in rows:
        authors = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in crate["authors"])
        parts.append(
            f"{crate['name']} {crate['version']}  ({crate['license']})\n"
            f"    https://crates.io/crates/{crate['name']}/{crate['version']}\n"
            + (f"    Authors: {authors}\n" if authors else "")
        )
    for text, labels in sorted(used_by.items(), key=lambda item: sorted(item[1])):
        parts.append(f"{RULE}\n{', '.join(sorted(labels))}\n{RULE}\n\n{text}\n")

    out.mkdir(parents=True, exist_ok=True)
    (out / "third-party-notices.txt").write_text("\n".join(parts), encoding="utf-8")
    shutil.copyfile(std, out / "rust-standard-library-notices.html")
    print(f"notices for {len(crates)} crates, {len(used_by)} licence texts")
    copyleft = [f"{c['name']} {c['version']} ({c['license']})" for c in rows
                if re.search(r"MPL|GPL|EPL|CDDL", c["license"] or "")]
    if copyleft:
        print("mentions copyleft: " + ", ".join(copyleft))


main()
