use mpatch::{
    apply_patch_to_content_strict, apply_patches_to_dir_atomic_strict, parse_patches_strict,
    ApplyOptions, Hunk, HunkApplyStatus, Patch, StrictLiteralApplyError,
};
use std::fs;
use std::path::PathBuf;
use tempfile::tempdir;

fn read(path: &std::path::Path) -> String {
    fs::read_to_string(path).expect("read")
}

#[test]
fn literal_apply_replaces_exact_lines() {
    let patches =
        parse_patches_strict("--- a/f\n+++ b/f\n@@ -2,3 +2,3 @@\n b\n-c\n+C\n d\n").unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\nc\nd\n")).unwrap();
    assert_eq!(out, "a\nb\nC\nd\n");
}

#[test]
fn dashed_content_lines_are_literal_not_front_matter() {
    // Content lines that themselves look like `---` / `...` must be matched
    // literally inside the hunk body, never treated as file front matter.
    let diff = "--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n ---\n-...\n+---\n tail\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("---\n...\ntail\n")).unwrap();
    assert_eq!(out, "---\n---\ntail\n");
    let err = apply_patch_to_content_strict(&patches[0], Some("---\n***\ntail\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::LiteralMismatch {
            hunk: 1,
            line: 2,
            expected: "...".to_string(),
            found: Some("***".to_string()),
        }
    );
}

#[test]
fn stale_deletion_does_not_replace_unrelated_text() {
    // Deletion patch expects `---` and `...` at lines 2-3; the file has
    // different content there. Nothing may be relocated or fuzzy-matched.
    let diff = "--- a/f\n+++ b/f\n@@ -2,2 +0,0 @@\n----\n-...\n";
    let patches = parse_patches_strict(diff).unwrap();
    let err =
        apply_patch_to_content_strict(&patches[0], Some("keep\n***\n...\nend\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::LiteralMismatch {
            hunk: 1,
            line: 2,
            expected: "---".to_string(),
            found: Some("***".to_string()),
        }
    );
}

#[test]
fn valid_full_deletion_removes_lines() {
    let diff = "--- a/f\n+++ b/f\n@@ -2,2 +0,0 @@\n----\n-...\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("keep\n---\n...\nend\n")).unwrap();
    assert_eq!(out, "keep\nend\n");
}

#[test]
fn trailing_whitespace_mismatch_is_rejected() {
    let patches = parse_patches_strict("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-foo\n+bar\n").unwrap();
    // Target line has a trailing space the patch does not declare.
    let err = apply_patch_to_content_strict(&patches[0], Some("foo \n")).unwrap_err();
    assert!(matches!(
        err,
        StrictLiteralApplyError::LiteralMismatch { line: 1, .. }
    ));
    // And the reverse: patch declares trailing whitespace the file lacks.
    let patches_ws = parse_patches_strict("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-foo \n+bar\n").unwrap();
    let err = apply_patch_to_content_strict(&patches_ws[0], Some("foo\n")).unwrap_err();
    assert!(matches!(
        err,
        StrictLiteralApplyError::LiteralMismatch { line: 1, .. }
    ));
    // Exact whitespace matches fine.
    let out = apply_patch_to_content_strict(&patches_ws[0], Some("foo \n")).unwrap();
    assert_eq!(out, "bar\n");
}

#[test]
fn multi_hunk_offsets_apply_in_original_coordinates() {
    let body = "l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\nl9\nl10\n";
    let diff = concat!(
        "--- a/f\n+++ b/f\n",
        "@@ -2,1 +2,2 @@\n-l2\n+L2a\n+L2b\n",
        "@@ -8,1 +9,1 @@\n-l8\n+L8\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some(body)).unwrap();
    assert_eq!(out, "l1\nL2a\nL2b\nl3\nl4\nl5\nl6\nl7\nL8\nl9\nl10\n");
}

#[test]
fn overlapping_hunks_are_rejected() {
    let diff = concat!(
        "--- a/f\n+++ b/f\n",
        "@@ -1,2 +1,2 @@\n-a\n-b\n+A\n+B\n",
        "@@ -1,1 +1,1 @@\n-a\n+A\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let err = apply_patch_to_content_strict(&patches[0], Some("a\nb\nc\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::OverlappingHunk { hunk: 2, start: 1 }
    );
}

#[test]
fn creation_from_dev_null() {
    let dir = tempdir().unwrap();
    let diff = "--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n";
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::exact());
    assert!(batch.all_applied_cleanly());
    assert_eq!(read(&dir.path().join("new.txt")), "a\nb\n");
}

#[test]
fn deletion_removes_file_from_disk() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("gone.txt"), "x\ny\n").unwrap();
    let diff = "--- a/gone.txt\n+++ b/gone.txt\n@@ -1,2 +0,0 @@\n-x\n-y\n";
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::exact());
    assert!(batch.all_applied_cleanly());
    assert!(!dir.path().join("gone.txt").exists());
}

#[test]
fn dry_run_leaves_disk_untouched_and_reports_diff() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("f.txt"), "a\nb\n").unwrap();
    let diff = "--- a/f.txt\n+++ b/f.txt\n@@ -1 +1 @@\n-a\n+A\n";
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::dry_run());
    assert!(batch.all_applied_cleanly());
    assert_eq!(read(&dir.path().join("f.txt")), "a\nb\n");
    let diff_text = batch.results[0].1.as_ref().unwrap().diff.clone().unwrap();
    assert!(diff_text.contains("-a"));
    assert!(diff_text.contains("+A"));
}

#[test]
fn stale_second_file_aborts_whole_batch() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("ok.txt"), "one\n").unwrap();
    fs::write(dir.path().join("stale.txt"), "DIFFERENT\n").unwrap();
    let diff = concat!(
        "--- a/ok.txt\n+++ b/ok.txt\n@@ -1 +1 @@\n-one\n+ONE\n",
        "--- a/stale.txt\n+++ b/stale.txt\n@@ -1 +1 @@\n-two\n+TWO\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::exact());
    assert!(!batch.all_applied_cleanly());
    // Late failure: the first file must not have been written.
    assert_eq!(read(&dir.path().join("ok.txt")), "one\n");
    assert_eq!(read(&dir.path().join("stale.txt")), "DIFFERENT\n");
}

#[test]
fn valid_multi_file_changes_commit_together() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "a1\na2\n").unwrap();
    fs::write(dir.path().join("b.txt"), "b1\nb2\n").unwrap();
    let diff = concat!(
        "--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-a1\n+A1\n",
        "--- a/b.txt\n+++ b/b.txt\n@@ -2 +2 @@\n-b2\n+B2\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::exact());
    assert!(batch.all_applied_cleanly());
    assert_eq!(read(&dir.path().join("a.txt")), "A1\na2\n");
    assert_eq!(read(&dir.path().join("b.txt")), "b1\nB2\n");
}

#[test]
fn no_newline_at_eof_is_honored() {
    let diff = concat!(
        "--- a/f\n+++ b/f\n",
        "@@ -1 +1 @@\n-old\n+new\n",
        "\\ No newline at end of file\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("old\n")).unwrap();
    assert_eq!(out, "new");
}

#[test]
fn untouched_tail_keeps_missing_trailing_newline() {
    let patches = parse_patches_strict("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\n+A\n").unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nlast")).unwrap();
    assert_eq!(out, "A\nlast");
}

#[test]
fn crlf_endings_are_preserved() {
    let patches = parse_patches_strict("--- a/f\n+++ b/f\n@@ -2 +2 @@\n-b\n+B\n").unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\r\nb\r\n")).unwrap();
    assert_eq!(out, "a\r\nB\r\n");
}

#[test]
fn zero_length_old_side_inserts_after_declared_line() {
    // `@@ -2,0 +3,2 @@` inserts AFTER old line 2, not before it.
    let diff = "--- a/f\n+++ b/f\n@@ -2,0 +3,2 @@\n+X\n+Y\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\nc\n")).unwrap();
    assert_eq!(out, "a\nb\nX\nY\nc\n");
}

#[test]
fn zero_length_old_side_at_top_inserts_before_first_line() {
    let diff = "--- a/f\n+++ b/f\n@@ -0,0 +1,1 @@\n+X\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\n")).unwrap();
    assert_eq!(out, "X\na\nb\n");
}

#[test]
fn zero_length_old_side_at_eof_appends() {
    let diff = "--- a/f\n+++ b/f\n@@ -3,0 +4,1 @@\n+Z\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\nc\n")).unwrap();
    assert_eq!(out, "a\nb\nc\nZ\n");
}

#[test]
fn zero_length_old_side_past_eof_is_rejected() {
    let diff = "--- a/f\n+++ b/f\n@@ -5,0 +1,1 @@\n+Z\n";
    let patches = parse_patches_strict(diff).unwrap();
    let err = apply_patch_to_content_strict(&patches[0], Some("a\nb\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::LiteralMismatch {
            hunk: 1,
            line: 6,
            expected: "".to_string(),
            found: None,
        }
    );
}

#[test]
fn zero_length_insert_at_eof_honors_no_newline_marker() {
    let diff = concat!(
        "--- a/f\n+++ b/f\n",
        "@@ -3,0 +4,1 @@\n+Z\n",
        "\\ No newline at end of file\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\nc\n")).unwrap();
    assert_eq!(out, "a\nb\nc\nZ");
}

#[test]
fn mixed_endings_untouched_lines_keep_exact_bytes() {
    // One CRLF, one LF: the untouched CRLF line must keep its `\r\n`.
    let diff = "--- a/f\n+++ b/f\n@@ -2 +2 @@\n-b\n+B\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\r\nb\nc\n")).unwrap();
    assert_eq!(out, "a\r\nB\nc\n");
}

#[test]
fn mixed_endings_context_lines_keep_their_own_ending() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\r\nb\nc\n")).unwrap();
    assert_eq!(out, "a\r\nB\nc\n");
}

#[test]
fn earlier_no_newline_marker_does_not_strip_untouched_final_newline() {
    // The marker sits on a hunk that does not reach EOF; the file's final
    // newline belongs to the untouched tail and must survive.
    let diff = concat!(
        "--- a/f\n+++ b/f\n",
        "@@ -1 +1 @@\n-a\n+A\n",
        "\\ No newline at end of file\n",
    );
    let patches = parse_patches_strict(diff).unwrap();
    assert!(!patches[0].ends_with_newline);
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb\n")).unwrap();
    assert_eq!(out, "A\nb\n");
}

#[test]
fn replaced_lines_cover_whole_matched_span() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("f.txt"), "a\nb\nc\n").unwrap();
    let diff = "--- a/f.txt\n+++ b/f.txt\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n";
    let patches = parse_patches_strict(diff).unwrap();
    let batch = apply_patches_to_dir_atomic_strict(&patches, dir.path(), ApplyOptions::exact());
    let result = batch.results[0].1.as_ref().unwrap();
    let status = &result.report.hunk_results[0];
    match status {
        HunkApplyStatus::Applied {
            location,
            replaced_lines,
            ..
        } => {
            assert_eq!(location.start_index, 0);
            assert_eq!(location.length, 3);
            // Context lines count as replaced, matching the lenient engine.
            assert_eq!(
                replaced_lines,
                &vec!["a".to_string(), "b".to_string(), "c".to_string()]
            );
        }
        other => panic!("expected applied hunk, got {other:?}"),
    }
}

#[test]
fn unrecognized_hunk_line_is_rejected() {
    let patch = Patch {
        file_path: PathBuf::from("f"),
        hunks: vec![Hunk {
            lines: vec!["?bad".to_string()],
            old_start_line: Some(1),
            new_start_line: Some(1),
        }],
        ends_with_newline: true,
    };
    let err = apply_patch_to_content_strict(&patch, Some("a\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::UnrecognizedHunkLine {
            hunk: 1,
            line: "?bad".to_string(),
        }
    );
}

#[test]
fn unrecognized_line_after_valid_lines_is_rejected() {
    let patch = Patch {
        file_path: PathBuf::from("f"),
        hunks: vec![Hunk {
            lines: vec!["-a".to_string(), "+A".to_string(), "junk".to_string()],
            old_start_line: Some(1),
            new_start_line: Some(1),
        }],
        ends_with_newline: true,
    };
    let err = apply_patch_to_content_strict(&patch, Some("a\nb\n")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::UnrecognizedHunkLine {
            hunk: 1,
            line: "junk".to_string(),
        }
    );
}

#[test]
fn zero_length_append_to_unterminated_final_line_is_rejected() {
    // "first" has no final newline; a pure insert at EOF would silently
    // concatenate the added line onto it.
    let diff = "--- a/f\n+++ b/f\n@@ -1,0 +2,1 @@\n+next\n";
    let patches = parse_patches_strict(diff).unwrap();
    let err = apply_patch_to_content_strict(&patches[0], Some("first")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::AppendToUnterminatedLine { hunk: 1, line: 1 }
    );
}

#[test]
fn replacing_unterminated_final_line_is_allowed() {
    let diff = "--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n a\n-b\n+B\n";
    let patches = parse_patches_strict(diff).unwrap();
    let out = apply_patch_to_content_strict(&patches[0], Some("a\nb")).unwrap();
    assert_eq!(out, "a\nB\n");
}

#[test]
fn lone_terminal_cr_is_content_not_line_ending() {
    let diff = "--- a/f\n+++ b/f\n@@ -2 +2 @@\n-b\n+B\n";
    let patches = parse_patches_strict(diff).unwrap();
    let err = apply_patch_to_content_strict(&patches[0], Some("a\nb\r")).unwrap_err();
    assert_eq!(
        err,
        StrictLiteralApplyError::LiteralMismatch {
            hunk: 1,
            line: 2,
            expected: "b".to_string(),
            found: Some("b\r".to_string()),
        }
    );
}
