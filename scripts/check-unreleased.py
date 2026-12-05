#!/usr/bin/env python3
"""Refuse shipped code that sits on main at a version already released.

The release workflow writes a release's notes from the CHANGELOG section named by its tag.
So a note written into a section that has already shipped is never read again: the change
goes out in the next release with nothing said about it. Nothing catches that on its own.
The app's own test only asks that the newest `## ` section matches Cargo.toml, which is
just as true before a release as after it.

This asks the question that tells the two apart: is there source on main that the newest
tag doesn't have? If there is, the version must have moved on, and the note for it belongs
under that new heading.

A commit that changes nothing but `#[cfg(test)]` code is not such a commit: the compiler
leaves those modules out of the binary, so there is nothing for a release to describe. That
is the same rule as the `crates/*/tests` exclusion above, applied inside a file rather than
by its path, and it is deliberately one-sided -- anything this can't read for certain counts
as shipped, since passing real code as test code is the failure that matters.

Run it from anywhere in the checkout; `--verbose` prints what it found either way, and
`--selftest` checks the reading itself against made-up cases and every source file here.
"""

import io
import re
import subprocess
import sys

# Shipped code. Tests under `crates/*/tests` build the website's screenshots and never
# reach a user, so changing one is not a reason to cut a release.
SOURCE = ["crates", "apps", ":(exclude)crates/*/tests/*"]


def git(*args):
    """Run git in the repository holding this script, or die saying why it couldn't."""
    try:
        done = subprocess.run(
            ["git", *args], capture_output=True, text=True, check=True, cwd=repo_root()
        )
    except subprocess.CalledProcessError as e:
        sys.exit(f"git {' '.join(args)} failed: {e.stderr.strip()}")
    return done.stdout.strip()


def repo_root():
    out = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True
    )
    if out.returncode != 0:
        sys.exit("not inside a git checkout")
    return out.stdout.strip()


def version_key(tag):
    """`v0.1.9` sorts below `v0.1.10`, which a plain string sort gets backwards."""
    return tuple(int(n) for n in re.findall(r"\d+", tag))


def newest_tag():
    tags = [t for t in git("tag", "--list", "v*").splitlines() if re.fullmatch(r"v\d+(\.\d+)*", t)]
    return max(tags, key=version_key) if tags else None


def cargo_version():
    text = open(f"{repo_root()}/Cargo.toml", encoding="utf-8").read()
    found = re.search(r'(?m)^version\s*=\s*"([^"]+)"', text)
    if not found:
        sys.exit("no version in Cargo.toml")
    return found.group(1)


def structural(text):
    """Every brace in `text` that the compiler sees, as (line number from 1, brace), with the
    ones inside strings, char literals and comments left out. A `{` in a format string or a
    `}` in a doc comment is not a block, and counting it as one would move where a
    `#[cfg(test)]` module is read to end -- in the direction that lets shipped code pass as
    test code, which is the direction that must not happen.
    """
    out, i, line, n = [], 0, 1, len(text)
    while i < n:
        c = text[i]
        if c == "\n":
            line, i = line + 1, i + 1
        elif text.startswith("//", i):
            i = text.find("\n", i)
            i = n if i < 0 else i
        elif text.startswith("/*", i):
            depth, i = 1, i + 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif text.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    line, i = line + (text[i] == "\n"), i + 1
        elif c in "rb" and (end := raw_at(text, i)) is not None:
            line, i = line + text.count("\n", i, end), end
        elif c == '"':
            end = i + 1
            while end < n and text[end] != '"':
                end += 2 if text[end] == "\\" else 1
            end = min(end + 1, n)
            line, i = line + text.count("\n", i, end), end
        elif c == "'" and (end := char_at(text, i)) is not None:
            i = end
        else:
            if c in "{}":
                out.append((line, c))
            i += 1
    return out


def raw_at(text, i):
    """Where a raw or byte string starting at `i` ends, or None if one doesn't start there."""
    j = i
    while j < len(text) and text[j] in "rb":
        j += 1
    hashes = 0
    while j + hashes < len(text) and text[j + hashes] == "#":
        hashes += 1
    j += hashes
    if j >= len(text) or text[j] != '"':
        return None
    close = '"' + "#" * hashes
    end = text.find(close, j + 1)
    return len(text) if end < 0 else end + len(close)


def char_at(text, i):
    """A char literal starting at `i`, or None where the quote is a lifetime."""
    if text.startswith("'\\", i):
        end = text.find("'", i + 2)
        return None if end < 0 else end + 1
    if i + 2 < len(text) and text[i + 2] == "'":
        return i + 3
    return None


def test_regions(text):
    """The line numbers (from 1) of `text` that a `#[cfg(test)]` attribute keeps out of the
    binary, or None where it can't be read -- in which case the caller has to assume the whole
    file ships, since reading this too generously is what would let real code through
    unmentioned.
    """
    lines = text.splitlines()
    braces = structural(text)
    out = set()
    for start, text_line in enumerate(lines):
        if text_line.strip() != "#[cfg(test)]":
            continue
        after = [(ln, ch) for ln, ch in braces if ln > start]
        # `#[cfg(test)] use std::fmt;` and the like: the item is the next line and ends at its
        # semicolon, which has to be looked for first or the next block in the file is taken
        # for the item's own and far too much of the file is read as test code.
        opens = after[0][0] if after else None
        ends = next((n for n in range(start + 1, len(lines)) if lines[n].rstrip().endswith(";")), None)
        if ends is not None and (opens is None or ends + 1 < opens):
            out.update(range(start + 1, ends + 2))
            continue
        depth, close = 0, None
        for ln, ch in after:
            depth += 1 if ch == "{" else -1
            if depth == 0:
                close = ln
                break
            if depth < 0:
                return None
        if close is None:
            # No braces after it: `#[cfg(test)] use std::fmt;` is the attribute's own line
            # and the item on the next one.
            if start + 1 < len(lines) and lines[start + 1].rstrip().endswith(";"):
                out.update({start + 1, start + 2})
                continue
            return None
        out.update(range(start + 1, close + 1))
    return out


def changed_lines(commit, path, side):
    """Which lines of `path` the commit touched, counted on the old or the new side."""
    diff = git("diff", "--unified=0", commit + "^", commit, "--", path)
    out = set()
    for h in re.finditer(r"(?m)^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@", diff):
        start, count = (h.group(1), h.group(2)) if side == "old" else (h.group(3), h.group(4))
        start, count = int(start), 1 if count is None else int(count)
        out.update(range(start, start + count))
    return out


def file_at(ref, path):
    """The file as that commit has it, or None where it hasn't got one."""
    done = subprocess.run(["git", "show", ref + ":" + path], capture_output=True, text=True, cwd=repo_root())
    return done.stdout if done.returncode == 0 else None


def test_only(commit):
    """Whether every line this commit changed sits inside a `#[cfg(test)]` module, and so is
    in nobody's binary. Anything that isn't Rust, a file added or deleted whole, and any file
    this can't read cleanly all count as shipped."""
    names = git("diff", "--name-only", commit + "^", commit, "--", *SOURCE).splitlines()
    if not names:
        return False
    for path in names:
        if not path.endswith(".rs"):
            return False
        for side, ref in (("old", commit + "^"), ("new", commit)):
            touched = changed_lines(commit, path, side)
            if not touched:
                continue
            text = file_at(ref, path)
            if text is None:
                return False
            regions = test_regions(text)
            if regions is None or not touched <= regions:
                return False
    return True


def selftest():
    """The reading itself, on text rather than on history."""
    shipped = "fn a() {\n    1\n}\n"
    assert test_regions(shipped) == set(), test_regions(shipped)
    both = "fn a() {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    fn b() {}\n}\n"
    assert test_regions(both) == {5, 6, 7, 8}, test_regions(both)
    nested = "#[cfg(test)]\nmod tests {\n    fn b() {\n        if x {\n        }\n    }\n}\nfn c() {}\n"
    assert test_regions(nested) == {1, 2, 3, 4, 5, 6, 7}, test_regions(nested)
    one_line = "#[cfg(test)]\nuse std::fmt;\nfn a() {}\n"
    assert test_regions(one_line) == {1, 2}, test_regions(one_line)
    assert test_regions("#[cfg(test)]\nmod tests {\n    fn b() {}\n") is None, "never closed"
    # A file with no test module has nothing to take out, however its braces read.
    assert test_regions("fn a() {}\n}\n") == set()
    # Braces in strings, comments and char literals are not blocks, so none of these move
    # where the module is read to end.
    tricky = '#[cfg(test)]\nmod tests {\n    let s = "{";\n    // }\n    let c = \'}\';\n}\nfn ships() {}\n'
    assert test_regions(tricky) == {1, 2, 3, 4, 5, 6}, test_regions(tricky)
    raw = '#[cfg(test)]\nmod tests {\n    let j = r#"{"a": 1}"#;\n}\nfn ships() {}\n'
    assert test_regions(raw) == {1, 2, 3, 4}, test_regions(raw)
    # A test module that never closes can't be read, so nothing is taken out.
    assert test_regions("#[cfg(test)]\nmod tests {\n    fn b() { \n") is None
    # And over every source file here, because made-up samples only prove what they were
    # written to prove: real code has braces in strings, nested comments and lifetimes.
    import glob

    read, with_tests = 0, 0
    for path in glob.glob(repo_root() + "/crates/**/*.rs", recursive=True) + glob.glob(repo_root() + "/apps/**/*.rs", recursive=True):
        body = io.open(path, encoding="utf-8").read()
        found = test_regions(body)
        assert found is not None, "could not read " + path
        read += 1
        if "#[cfg(test)]" in body:
            with_tests += 1
            assert found, "a file with a test module and no test lines: " + path
            assert max(found) <= len(body.splitlines()), path
    assert read > 100, "only " + str(read) + " files read"
    print("read " + str(read) + " source files, " + str(with_tests) + " with test modules")
    print("selftest ok")
    return 0


def main():
    verbose = "--verbose" in sys.argv
    if "--selftest" in sys.argv:
        return selftest()
    tag = newest_tag()
    if tag is None:
        # A checkout without tags can't answer the question; say so rather than pass quietly.
        print("no v* tags found — skipping (fetch tags with `git fetch --tags`)")
        return 0

    version = cargo_version()
    found = git("log", "--format=%H %s", f"{tag}..HEAD", "--", *SOURCE).splitlines()
    skipped = [c for c in found if test_only(c.split(" ", 1)[0])]
    commits = [c[:7] + " " + c.split(" ", 1)[1] for c in found if c not in skipped]

    if verbose:
        print(f"newest tag: {tag}\nCargo.toml: {version}\nunreleased source commits: {len(commits)}")
        for c in skipped:
            print(f"  not shipped (only `#[cfg(test)]` code changed): {c[:7]} {c.split(chr(32), 1)[1]}")

    if version_key(f"v{version}") < version_key(tag):
        print(
            f"Cargo.toml is {version}, behind the newest tag {tag}.\n"
            "A released version should never be ahead of the tree it was built from.",
            file=sys.stderr,
        )
        return 1

    if commits and f"v{version}" == tag:
        listing = "\n".join(f"  {c}" for c in commits)
        print(
            f"{len(commits)} commit(s) change shipped code since {tag}, but Cargo.toml is still"
            f" {version}, which {tag} already released:\n{listing}\n\n"
            f"Their notes would go under `## {version}` in CHANGELOG.md, a section the release"
            f" workflow has already used, so no release would ever mention them.\n"
            f"Raise the version in Cargo.toml, run `cargo update --workspace`, and start a new"
            f" `## <version>` section for these changes.",
            file=sys.stderr,
        )
        return 1

    if verbose:
        print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
