"""Focused tests for the strict (literal) Python API surface."""

from pathlib import Path

import pytest

import mpatch

GOOD_DIFF = "--- a/one.txt\n+++ b/one.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n+BETA\n gamma\n"
BAD_TARGET_DIFF = "--- a/two.txt\n+++ b/two.txt\n@@ -1 +1 @@\n-never-present\n+X\n"


def test_parse_patches_strict_returns_patches():
    patches = mpatch.parse_patches_strict(GOOD_DIFF)
    assert len(patches) == 1
    assert patches[0].file_path == Path("one.txt")
    assert len(patches[0].hunks) == 1


def test_parse_patches_strict_rejects_truncated_hunk():
    truncated = "--- a/one.txt\n+++ b/one.txt\n@@ -1,3 +1,3 @@\n alpha\n-beta\n"
    with pytest.raises(mpatch.ParseError):
        mpatch.parse_patches_strict(truncated)


def test_parse_patches_strict_rejects_duplicate_file_sections():
    dup = GOOD_DIFF + GOOD_DIFF
    with pytest.raises(mpatch.ParseError):
        mpatch.parse_patches_strict(dup)


def test_apply_patch_to_content_strict_success():
    patch = mpatch.parse_patches_strict(GOOD_DIFF)[0]
    result = mpatch.apply_patch_to_content_strict(patch, "alpha\nbeta\ngamma\n")
    assert result == "alpha\nBETA\ngamma\n"


def test_apply_patch_to_content_strict_rejects_stale_context():
    patch = mpatch.parse_patches_strict(GOOD_DIFF)[0]
    with pytest.raises(mpatch.ApplyError):
        mpatch.apply_patch_to_content_strict(patch, "alpha\nbeta\nDELTA\n")


def test_apply_patch_to_content_strict_rejects_stale_dashed_context():
    # A context line that went stale and is written as a removal must not be
    # fuzz-matched into place; the strict engine refuses the whole hunk.
    diff = "--- a/one.txt\n+++ b/one.txt\n@@ -1,2 +1,2 @@\n-obsolete\n keep\n+KEEP\n"
    patch = mpatch.parse_patches_strict(diff)[0]
    with pytest.raises(mpatch.ApplyError):
        mpatch.apply_patch_to_content_strict(patch, "alpha\nkeep\n")


def test_apply_patch_to_content_strict_requires_literal_whitespace():
    diff = "--- a/one.txt\n+++ b/one.txt\n@@ -1 +1 @@\n-old\n+new\n"
    patch = mpatch.parse_patches_strict(diff)[0]
    with pytest.raises(mpatch.ApplyError):
        mpatch.apply_patch_to_content_strict(patch, "old \n")


def test_atomic_strict_rejection_writes_nothing(tmp_path):
    (tmp_path / "one.txt").write_text("alpha\nbeta\ngamma\n")
    (tmp_path / "two.txt").write_text("never\npresent\n")
    patches = [
        mpatch.parse_patches_strict(GOOD_DIFF)[0],
        mpatch.parse_patches_strict(BAD_TARGET_DIFF)[0],
    ]
    batch = mpatch.apply_patches_to_dir_atomic_strict(patches, tmp_path)
    assert batch.all_applied_cleanly is False
    assert batch.has_failures is True
    assert (tmp_path / "one.txt").read_text() == "alpha\nbeta\ngamma\n"
    assert (tmp_path / "two.txt").read_text() == "never\npresent\n"


def test_atomic_strict_dry_run_writes_nothing(tmp_path):
    (tmp_path / "one.txt").write_text("alpha\nbeta\ngamma\n")
    patch = mpatch.parse_patches_strict(GOOD_DIFF)[0]
    batch = mpatch.apply_patches_to_dir_atomic_strict([patch], tmp_path, dry_run=True)
    assert batch.all_applied_cleanly is True
    assert (tmp_path / "one.txt").read_text() == "alpha\nbeta\ngamma\n"


def test_atomic_strict_success_writes_files(tmp_path):
    (tmp_path / "one.txt").write_text("alpha\nbeta\ngamma\n")
    patch = mpatch.parse_patches_strict(GOOD_DIFF)[0]
    batch = mpatch.apply_patches_to_dir_atomic_strict([patch], tmp_path)
    assert batch.all_applied_cleanly is True
    assert (tmp_path / "one.txt").read_text() == "alpha\nBETA\ngamma\n"
