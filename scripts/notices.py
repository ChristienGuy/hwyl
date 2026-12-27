#!/usr/bin/env python3
"""Licence notices for everything in the shipped app.

usage: notices.py <out dir> <Sparkle's LICENSE>
       notices.py --check    only check that the tools it needs are installed

Writes third-party-notices.txt (crates, from cargo-about),
rust-standard-library-notices.html (from the Rust toolchain) and sparkle-license.txt
(which includes the licences of what Sparkle includes).
Exits 1 when a crate's licence isn't accepted in about.toml, its text can't be found, or it has a
licence file nobody has looked at. What was settled by reading is in resources/licenses/reviewed.json,
for exact crate versions, so an update has to be read again. Each entry there has:

  crates  "name version", one or more
  covers  licence ids whose text cargo-about can't find, and which the files below provide
  add     files under resources/licenses, copied from upstream because the crate lacks them
  ship    the crate's own files to include
  skip    the crate's own files that aren't needed; say why in `why`
  source  notices in comments of the crate's source, by the name this script prints for them:
          "ship" includes the comments, anything else is the reason not to
  say     a sentence the licence wants in the documentation
"""

import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LICENSES = ROOT / "resources/licenses"

# Anything that could carry a licence or a credit
LICENSE_LIKE = re.compile(
    r"licen[cs]e|copying|copyright|notice|third.?party|authors|attribution|patents|\bofl\b", re.I
)
SOURCE_FILE = re.compile(r"\.(rs|c|h|m|mm|cpp|metal|s|py|js|json|toml|ya?ml|sh)$", re.I)
# Files that credit or add to a crate's licence: always shipped
CREDITS = re.compile(
    r"((licen[cs]e[-_.])?third[-_.]?party([-_.]\w+)?|licen[cs]e-unicode|copying|copyright|notices?|authors)"
    r"(\.(txt|md))?$",
    re.I,
)
# Not linked into the binary
NOT_LINKED = {"tests", "examples", "benches", "docs"}
# What a crate calls the file of each licence it offers
ALTERNATIVES = {
    "mit": "MIT",
    "apache": "Apache-2.0",
    "apache2": "Apache-2.0",
    "apache-2.0": "Apache-2.0",
    "apache-2.0_with_llvm-exception": "Apache-2.0 WITH LLVM-exception",
    "zlib": "Zlib",
    "0bsd": "0BSD",
    "bsd": "BSD-2-Clause",
    "bsd-3-clause": "BSD-3-Clause",
    "boost": "BSL-1.0",
    "unlicense": "Unlicense",
}

# --- Notices in source comments ---

# .txt: data that tables are generated from, with # comments
CODE_FILE = re.compile(r"\.(txt|rs|metal|c|cc|cpp|h|hpp|m|mm|s|asm|inc|wgsl|glsl|hlsl)$", re.I)
COMMENT = re.compile(r"/\*.*?\*/|(?:^[ \t]*//[^\n]*(?:\n|\Z))+", re.S | re.M)
DATA_COMMENT = re.compile(r"(?:^#[^\n]*(?:\n|\Z))+", re.M)
NOTICE = re.compile(
    r"\bcopyright\b|\(c\) *\d{4}|©|all rights reserved|permission is hereby|permission to use"
    r"|redistribution and use|spdx-license|public domain|licen[cs]ed? ?:"
    r"|(licen[cs]ed|released|distributed|available|used) (under|by)|under [^.]{0,60}\blicen[cs]e"
    r"|licen[cs]e (that|which) can be",
    re.I,
)
# Who holds a copyright. Needs a year, a (c) or a capital: "copyright of the content" names nobody.
HOLDER = re.compile(
    r"(?P<mark>\b(?i:copyright)\b[\s:]*(?:\([cC]\)|©)?|©|\([cC]\))[\s:]*"
    r"(?P<years>(?:\d{4}|present|[-–, ])*)\s*(?:(?:\([cC]\)|(?i:by))\s*)*"
    r"(?P<who>.{2,90}?)"
    r"(?=\.(?:\s|$)|(?i:all rights|licen[cs]ed|see the|permission|redistribution|use of this|spdx-"
    r"|\bcopyright\b|\([cC]\)|this )|$)"
)
NOT_A_HOLDER = re.compile(r"(holders?|notices?|owners?|and|laws?|licen[cs]e|statement|interest|file)\b", re.I)
# Licences a comment can name, and how the crate's own licence expression names them
NAMED = {
    "MIT": r"\bmit\b|permission is hereby granted, free",
    "Apache": r"\bapache\b",
    "BSD": r"\bbsd\b|redistribution and use",
    "MPL": r"\bmpl\b|mozilla public",
    "GPL": r"\b[al]?gpl|gnu (lesser |affero )?general",
    "Zlib": r"\bzlib licen",
    "BSL": r"boost software|\bbsl\b",
    "ISC": r"\bisc licen",
    "CC": r"creative ?commons|\bcc0|\bcc.by",
    "public domain": r"public domain",
}

RULE = "=" * 80


def run(*command):
    return subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout


def fail(message):
    sys.exit(f"notices: {message}")


def read(path):
    return path.read_text(encoding="utf-8", errors="replace")


def licence_like_files(crate):
    """The crate's files that could carry a licence or credit, by path in the crate."""
    root = Path(crate["manifest_path"]).parent
    for path in sorted(root.rglob("*")):
        relative = path.relative_to(root)
        if (
            path.is_file()
            and LICENSE_LIKE.search(relative.as_posix())
            and not SOURCE_FILE.search(path.name)
            and relative.parts[0] not in NOT_LINKED
        ):
            yield relative.as_posix(), path


def is_unchosen(name, crate, chosen):
    """Whether a file is a licence the crate offers as an alternative to the chosen one."""
    if "/" in name:
        return False
    stem = re.sub(r"\.(txt|md)$", "", name.lower())
    licence = ALTERNATIVES.get(re.sub(r"^licen[cs]e[-_.]", "", stem))
    # cargo-about's choice satisfies the whole expression, so any other licence in it is optional.
    offered = re.split(r"\s+(?:OR|AND)\s+|\s*/\s*|[()]", crate["license"] or "")
    return licence in offered and licence not in chosen


def uncomment(block):
    lines = (re.sub(r"^\s*(/\*+!?|\*+/|\*)?\s?(//+)?!? ?", "", line) for line in block.splitlines())
    return "\n".join(re.sub(r"\s*\*+/\s*$", "", line) for line in lines)


def words(text):
    """Lower-case words without years, addresses and punctuation, to compare names."""
    return " ".join(re.findall(r"[a-z]+", re.sub(r"<[^>]*>", "", text.lower())))


def source_notices(crate, shipped):
    """Notices in the crate's linked source that name a holder or licence of somebody else's.

    `shipped` is the licence text already shipped for the crate. Returns {name: [(place, comment)]},
    where the name says who and which licence: the same notice in many files is one entry.
    """
    root = Path(crate["manifest_path"]).parent
    known = words(" ".join([shipped, *crate["authors"], (crate["repository"] or "")]))
    own_names = words(f"{crate['name']} {crate['repository']}").replace(" ", "")
    licence = (crate["license"] or "").lower()

    def is_known(holder):
        name = re.sub(r"^the ", "", words(holder))
        # "The Kurbo Authors" in kurbo
        project = re.sub(r"( project)? (developers|authors|contributors)$", "", name)
        own = project != name and project != "rust" and project.replace(" ", "") in own_names
        return not name or own or f" {name} " in f" {known} "

    found = {}
    for path in sorted(root.rglob("*")):
        parts = path.relative_to(root).parts
        if (
            not CODE_FILE.search(path.name)
            or not path.is_file()
            or parts[0] in NOT_LINKED | {"build.rs", "fuzz"}
            or {"tests", "tests.rs", "benches"} & set(parts)
        ):
            continue
        source = read(path)
        data = path.suffix.lower() == ".txt"
        for match in (DATA_COMMENT if data else COMMENT).finditer(source):
            comment = re.sub(r"^# ?", "", match.group(), flags=re.M) if data else uncomment(match.group())
            joined = " ".join(comment.split())
            if not NOTICE.search(joined):
                continue
            holders = set()
            for holder in HOLDER.finditer(joined):
                who = holder["who"].strip(" ,;.")
                named = (
                    re.search(r"\d", holder["years"])
                    or re.search(r"\([cC]\)|©", holder["mark"])
                    or re.match(r"[A-Z]|the [A-Z]", who)
                )
                if named and not NOT_A_HOLDER.match(who) and not is_known(who):
                    holders.add(words(who))
            others = [n for n, pattern in NAMED.items()
                      if re.search(pattern, joined, re.I) and n.lower() not in licence]
            if holders or others:
                name = "; ".join([*sorted(holders), *(f"[{o}]" for o in others)])
                line = source.count("\n", 0, match.start()) + 1
                found.setdefault(name, []).append((f"{'/'.join(parts)}:{line}", comment))
    return found


def licence_comments(source):
    """The licence comments of a source file: cargo-about returns the whole file."""
    kept = [b for b in COMMENT.findall(source) if re.search(r"copyright|permission is hereby granted", b, re.I)]
    return "\n".join(uncomment(block) for block in kept)


def load_reviewed(shipped, problems):
    """reviewed.json by crate, checked against the crates that ship."""
    reviewed = {}
    for entry in json.loads(read(LICENSES / "reviewed.json")):
        for crate in entry["crates"]:
            if crate in reviewed:
                problems.append(f"{crate}: twice in reviewed.json")
            if crate not in shipped:
                problems.append(f"{crate}: in reviewed.json but not shipped. Remove it there, or read "
                                "the new version's licences and update it")
            reviewed[crate] = entry
    return reviewed


def tidy(text):
    """Without trailing spaces and blank edges, so that equal licences compare equal."""
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def main():
    check = sys.argv[1:] == ["--check"]
    if len(sys.argv) != 3 and not check:
        sys.exit(__doc__)
    if subprocess.run(["cargo", "about", "--version"], capture_output=True).returncode != 0:
        fail("cargo-about is missing. Install it:\n    cargo install --locked cargo-about --features cli")
    toolchain = run("rustc", "-vV")
    target = re.search(r"^host: (.+)$", toolchain, re.M).group(1)
    std = Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust/COPYRIGHT-library.html"
    if not std.is_file():
        fail(f"the Rust toolchain has no standard library notices at {std}")
    if check:
        return
    out, sparkle = Path(sys.argv[1]), Path(sys.argv[2])

    # --offline below: the result depends on Cargo.lock only. The build needs the same crates anyway.
    fetch = subprocess.run(["cargo", "fetch", "--locked", "--target", target], cwd=ROOT)
    if fetch.returncode != 0:
        fail("`cargo fetch --locked` failed, see above. If Cargo.lock is out of date: cargo update --workspace")
    try:
        about = json.loads(
            run(
                *("cargo", "about", "generate", "--locked", "--offline", "--fail"),
                *("--format", "json", "--target", target),
                *("--config", "about.toml", "--manifest-path", "app/Cargo.toml"),
            )
        )
    except subprocess.CalledProcessError:
        fail("cargo-about failed, see above. If a licence isn't accepted: read it, then add it to about.toml")

    crates = {entry["package"]["id"]: entry["package"] for entry in about["crates"]}
    # The notices promise unmodified crates.io sources.
    elsewhere = [c["name"] for c in crates.values()
                 if c["source"] != "registry+https://github.com/rust-lang/crates.io-index"]
    if elsewhere:
        fail(f"not from crates.io, so the notices' source addresses would be wrong: {elsewhere}")
    labels = {i: f"{c['name']} {c['version']}" for i, c in crates.items()}
    problems = []
    reviewed = load_reviewed(set(labels.values()), problems)
    used_by = {}  # text -> {crate label}
    texts_of = {i: set() for i in crates}
    chosen = {i: set() for i in crates}

    def ship(crate_id, text):
        text = tidy(text)
        used_by.setdefault(text, set()).add(labels[crate_id])
        texts_of[crate_id].add(text)

    for licence in about["licenses"]:
        source = licence["source_path"]
        for user in licence["used_by"]:
            i = user["crate"]["id"]
            chosen[i].add(licence["id"])
            if source and not SOURCE_FILE.search(source):
                ship(i, licence["text"])
            elif source:
                comments = licence_comments(licence["text"])
                if comments.strip():
                    ship(i, comments)
                else:
                    problems.append(f"{labels[i]}: can't find the licence in {source}")
            elif licence["id"] not in reviewed.get(labels[i], {}).get("covers", []):
                problems.append(
                    f"{labels[i]}: no {licence['id']} text found. Get it from {user['crate']['repository']} "
                    "and add it to resources/licenses and reviewed.json"
                )

    for i, crate in crates.items():
        review = reviewed.get(labels[i], {})
        files = dict(licence_like_files(crate))
        for name in review.get("ship", []) + review.get("skip", []):
            if name not in files:
                problems.append(f"{labels[i]}: reviewed.json names {name}, which isn't in the crate")
        for name, path in files.items():
            if name in review.get("skip", []) or tidy(read(path)) in texts_of[i]:
                continue
            if name in review.get("ship", []) or CREDITS.match(path.name):
                ship(i, read(path))
            elif not is_unchosen(name, crate, chosen[i]):
                problems.append(f"{labels[i]}: unknown licence file {name}. Read it, then add it to "
                                f"reviewed.json\n    {path}")
        # Before `add`, which would hide the names it was added for.
        notices = source_notices(crate, "\n".join(texts_of[i]))
        for name in review.get("add", []):
            ship(i, read(LICENSES / name))
        decided = review.get("source", {})
        for name in decided.keys() - notices.keys():
            problems.append(f"{labels[i]}: reviewed.json names the source notice \"{name}\", which isn't there")
        for name, places in notices.items():
            if decided.get(name) == "ship":
                for _, comment in places:
                    ship(i, comment)
            elif name not in decided:
                place, comment = places[0]
                more = f" and {len(places) - 1} more" if len(places) > 1 else ""
                problems.append(f"{labels[i]}: unread notice \"{name}\" in {place}{more}. Read it, then add it "
                                f"to `source` in reviewed.json\n    {' '.join(comment.split())[:300]}")
        if not texts_of[i]:
            problems.append(f"{labels[i]}: no licence text")
    if problems:
        fail("licences to settle:\n  " + "\n  ".join(sorted(problems)))
    if not crates:
        fail("cargo-about listed no crates")

    rows = sorted(crates.values(), key=lambda c: (c["name"], c["version"]))
    parts = [
        "THIRD-PARTY NOTICES\n\n"
        "This app includes the open-source Rust crates listed here, under the licences that\n"
        "follow. It also includes the Rust standard library: see\n"
        "rust-standard-library-notices.html. And Sparkle: see sparkle-license.txt.\n\n"
        "Every crate is used unmodified. Its source code, including that of crates under the\n"
        "Mozilla Public License 2.0, is available at the address next to its name.\n"
    ]
    parts += sorted({entry["say"] + "\n" for entry in reviewed.values() if "say" in entry})
    for crate in rows:
        authors = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in crate["authors"])
        parts.append(
            f"{crate['name']} {crate['version']}  ({crate['license']})\n"
            f"    https://crates.io/crates/{crate['name']}/{crate['version']}\n"
            + (f"    Authors: {authors}\n" if authors else "")
        )
    for text, users in sorted(used_by.items(), key=lambda item: sorted(item[1])):
        parts.append(f"{RULE}\n{', '.join(sorted(users))}\n{RULE}\n\n{text}\n")

    out.mkdir(parents=True, exist_ok=True)
    (out / "third-party-notices.txt").write_text("\n".join(parts), encoding="utf-8")
    shutil.copyfile(std, out / "rust-standard-library-notices.html")
    shutil.copyfile(sparkle, out / "sparkle-license.txt")
    print(f"notices for {len(crates)} crates, {len(used_by)} licence texts")
    copyleft = [f"{c['name']} {c['version']} ({c['license']})" for c in rows
                if re.search(r"MPL|GPL|EPL|CDDL", c["license"] or "")]
    if copyleft:
        print("mentions copyleft: " + ", ".join(copyleft))


main()
