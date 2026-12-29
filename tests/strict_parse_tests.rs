//! Integration tests for `parse_patches_strict`, the strict raw unified diff parser.
//!
//! These tests attack the public contract: well-formed diffs parse exactly, and
//! incomplete, truncated, or junked input is rejected instead of repaired.

use mpatch::{parse_patches, parse_patches_strict, StrictParseError};
use std::path::PathBuf;

#[test]
fn strict_parses_simple_patch_exactly() {
    let diff = "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -10,2 +10,2 @@\n context\n-old\n+new\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches.len(), 1);
    let patch = &patches[0];
    assert_eq!(patch.file_path, PathBuf::from("src/main.rs"));
    assert_eq!(patch.hunks.len(), 1);
    assert_eq!(
        patch.hunks[0].lines,
        vec![
            " context".to_string(),
            "-old".to_string(),
            "+new".to_string()
        ]
    );
    assert_eq!(patch.hunks[0].old_start_line, Some(10));
    assert_eq!(patch.hunks[0].new_start_line, Some(10));
    assert!(patch.ends_with_newline);
}

#[test]
fn strict_parses_multiple_files_and_hunks() {
    let diff = "--- a/f1\n+++ b/f1\n@@ -1 +1 @@\n-a\n+b\n@@ -5 +5 @@\n-c\n+d\n--- a/dir/f2\n+++ b/dir/f2\n@@ -1 +1 @@\n-x\n+y\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches.len(), 2);
    assert_eq!(patches[0].file_path, PathBuf::from("f1"));
    assert_eq!(patches[0].hunks.len(), 2);
    assert_eq!(patches[1].file_path, PathBuf::from("dir/f2"));
    assert_eq!(patches[1].hunks.len(), 1);
}

#[test]
fn strict_parses_creation_and_deletion() {
    let creation = "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n";
    let patches = parse_patches_strict(creation).unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].file_path, PathBuf::from("new.txt"));
    assert!(patches[0].is_creation());

    let deletion = "--- a/old.txt\n+++ /dev/null\n@@ -1 +0,0 @@\n-old\n";
    let patches = parse_patches_strict(deletion).unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].file_path, PathBuf::from("old.txt"));
    assert!(patches[0].is_deletion());
}

#[test]
fn strict_accepts_paths_without_prefixes() {
    let diff = "--- f\n+++ f\n@@ -1 +1 @@\n-a\n+b\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].file_path, PathBuf::from("f"));
}

#[test]
fn strict_no_final_newline_marker_after_addition() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n+new\n\\ No newline at end of file\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert!(!patches[0].ends_with_newline);
    assert_eq!(patches[0].hunks[0].lines.len(), 2);
}

#[test]
fn strict_no_final_newline_marker_after_context() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n ctx\n\\ No newline at end of file\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert!(!patches[0].ends_with_newline);
}

#[test]
fn strict_marker_after_deletion_keeps_newline_flag() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,2 +1,1 @@\n ctx\n-old\n\\ No newline at end of file\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert!(patches[0].ends_with_newline);
}

#[test]
fn strict_marker_mid_hunk_for_old_side() {
    // Old file lacked a final newline; the marker follows the '-' line and the
    // hunk continues with the replacement.
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n\\ No newline at end of file\n+new\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert!(patches[0].ends_with_newline);
    assert_eq!(patches[0].hunks[0].lines, vec!["-old", "+new"]);
}

#[test]
fn strict_preserves_blank_context_lines() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n-a\n+b\n \n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(
        patches[0].hunks[0].lines,
        vec!["-a".to_string(), "+b".to_string(), " ".to_string()]
    );

    // The permissive parser drops the trailing blank context line.
    let lenient = parse_patches(diff).unwrap();
    assert_eq!(lenient[0].hunks[0].lines.len(), 2);
}

#[test]
fn strict_treats_empty_line_as_blank_context() {
    let diff = "--- a/f\n+++ b/f\n@@ -2,2 +2,2 @@\n\n-a\n+b\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].hunks[0].lines[0], " ");
}

#[test]
fn strict_accepts_literal_header_like_payloads() {
    let diff = concat!(
        "--- a/f\n+++ b/f\n@@ -0,0 +1,3 @@\n",
        "+--- a/fake\n",
        "++++ b/fake\n",
        "+@@ -1 +1 @@\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(
        patches[0].hunks[0].lines,
        vec!["+--- a/fake", "++++ b/fake", "+@@ -1 +1 @@"]
    );
}

#[test]
fn strict_accepts_hunk_header_section_context() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@ fn main()\n-a\n+b\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].hunks.len(), 1);
}

#[test]
fn strict_rejects_truncated_hunk_that_lenient_accepts() {
    let truncated = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n";
    assert_eq!(
        parse_patches_strict(truncated),
        Err(StrictParseError::TruncatedHunk {
            line: 5,
            expected: 1
        })
    );
    // The permissive parser accepts this and would delete the file.
    assert!(parse_patches(truncated).is_ok());
}

#[test]
fn strict_rejects_truncation_before_next_hunk() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n@@ -3 +3 @@\n-x\n+y\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::TruncatedHunk {
            line: 5,
            expected: 1
        })
    );
}

#[test]
fn strict_rejects_extra_body_line() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n+extra\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 6 })
    );
}

#[test]
fn strict_rejects_orphan_plus_after_completed_hunk() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n+++ b/f\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 6 })
    );
}

#[test]
fn strict_rejects_trailing_junk_after_valid_patch() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\nSome prose\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 6 })
    );
}

#[test]
fn strict_rejects_missing_new_file_header() {
    let diff = "--- a/f\n@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MissingNewFileHeader { line: 2 })
    );
}

#[test]
fn strict_rejects_malformed_hunk_headers() {
    for header in [
        "@@ -x +y @@",
        "@@ +1 -1 @@",
        "@@ -1,2 +1,2@@",
        "@@ -1 +1 garbage",
    ] {
        let diff = format!("--- a/f\n+++ b/f\n{header}\n-a\n+b\n");
        assert_eq!(
            parse_patches_strict(&diff),
            Err(StrictParseError::MalformedHunkHeader { line: 3 }),
            "header: {header}"
        );
    }
}

#[test]
fn strict_rejects_hunk_without_file_header() {
    let diff = "@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MissingFileHeader { line: 1 })
    );
}

#[test]
fn strict_rejects_section_without_hunks() {
    let diff = "--- a/f\n+++ b/f\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::NoHunks { line: 3 })
    );
}

#[test]
fn strict_rejects_mismatched_paths() {
    let diff = "--- a/f1\n+++ b/f2\n@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MismatchedFileHeaders { line: 2 })
    );
}

#[test]
fn strict_rejects_both_sides_dev_null() {
    let diff = "--- /dev/null\n+++ /dev/null\n@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MismatchedFileHeaders { line: 2 })
    );
}

#[test]
fn strict_rejects_misplaced_marker() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n\\ No newline at end of file\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 4 })
    );
}

#[test]
fn strict_rejects_context_beyond_old_count() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +2 @@\n a\n b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 5 })
    );
}

#[test]
fn strict_rejects_git_extended_headers() {
    let diff = "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::UnexpectedLine { line: 1 })
    );
}

#[test]
fn strict_rejects_empty_input() {
    assert_eq!(parse_patches_strict(""), Err(StrictParseError::EmptyInput));
}

#[test]
fn strict_rejects_duplicate_file_sections() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b\n--- a/f\n+++ b/f\n@@ -5 +5 @@\n-c\n+d\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::DuplicateFileSection {
            line: 6,
            path: "f".to_string(),
        })
    );
}

#[test]
fn strict_accepts_patch_without_trailing_newline() {
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+b";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].hunks[0].lines, vec!["-a", "+b"]);
}
#[test]
fn strict_rejects_zero_start_with_nonzero_count() {
    let diff = "--- a/f\n+++ b/f\n@@ -0 +1 @@\n-old\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MalformedHunkHeader { line: 3 })
    );
}

#[test]
fn strict_rejects_signed_ranges() {
    let diff = "--- a/f\n+++ b/f\n@@ -+1 +1 @@\n-old\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MalformedHunkHeader { line: 3 })
    );
    let diff = "--- a/f\n+++ b/f\n@@ -1 +1,+2 @@\n a\n+b\n+c\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MalformedHunkHeader { line: 3 })
    );
}

#[test]
fn strict_rejects_both_counts_zero() {
    let diff = "--- a/f\n+++ b/f\n@@ -0,0 +0,0 @@\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MalformedHunkHeader { line: 3 })
    );
}

#[test]
fn strict_accepts_zero_count_side() {
    // `@@ -0,0 +1,1 @@` is the standard creation-of-empty-file form.
    let diff = "--- /dev/null\n+++ b/f\n@@ -0,0 +1,1 @@\n+new\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].file_path, PathBuf::from("f"));
    assert_eq!(patches[0].hunks[0].old_start_line, Some(0));
}

#[test]
fn strict_huge_counts_saturate_instead_of_overflowing() {
    let diff = format!("--- a/f\n+++ b/f\n@@ -1,{} +1,1 @@\n-old\n", usize::MAX);
    assert_eq!(
        parse_patches_strict(&diff),
        Err(StrictParseError::TruncatedHunk {
            line: 5,
            expected: usize::MAX
        })
    );
}

#[test]
fn strict_treats_a_dev_null_as_ordinary_path() {
    // Only the literal `/dev/null` marks a creation/deletion; `a/dev/null`
    // against a different path is a header mismatch, not a creation.
    let diff = "--- a/dev/null\n+++ b/f\n@@ -1 +1 @@\n-old\n+new\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MismatchedFileHeaders { line: 2 })
    );
    // But `a/dev/null` paired with `b/dev/null` is a real file named dev/null.
    let diff = "--- a/dev/null\n+++ b/dev/null\n@@ -1 +1 @@\n-old\n+new\n";
    let patches = parse_patches_strict(diff).unwrap();
    assert_eq!(patches[0].file_path, PathBuf::from("dev/null"));
}

#[test]
fn strict_rejects_empty_path_after_prefix_stripping() {
    // `--- a/` / `+++ b/` strip to an empty target path.
    let diff = "--- a/\n+++ b/\n@@ -1 +1 @@\n-a\n+b\n";
    assert_eq!(
        parse_patches_strict(diff),
        Err(StrictParseError::MismatchedFileHeaders { line: 2 })
    );
}
