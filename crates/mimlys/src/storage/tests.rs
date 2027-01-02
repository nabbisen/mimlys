use super::*;

/// REQ-WS-013: where the copy shares blocks, the reflink word follows the filesystem's type: the
/// types that always can, the ones that never can, and the ones that depend.
#[test]
fn req_ws_013_reflink_follows_the_filesystem_type() {
    for yes in ["btrfs", "bcachefs", "apfs", "refs"] {
        assert_eq!(reflink_on(true, yes), Reflink::Yes, "{yes}");
    }
    for no in [
        "ext4", "tmpfs", "ntfs", "vfat", "exfat", "nfs4", "msdos", "hfs",
    ] {
        assert_eq!(reflink_on(true, no), Reflink::No, "{no}");
    }
    for depends in ["xfs", "zfs", "overlay", "fuseblk", "", "something-new"] {
        assert_eq!(reflink_on(true, depends), Reflink::Unknown, "{depends}");
    }
    assert_eq!(Reflink::Yes.word(), "yes");
    assert_eq!(Reflink::No.word(), "no");
    assert_eq!(Reflink::Unknown.word(), "unknown");
}

/// REQ-WS-013, P10 (RFC 022 decision 12): where the copy of a workspace never shares blocks
/// (macOS, Windows: the standard library hands the copy to the kernel on Linux and Android only),
/// `status --storage` says `no` whatever the filesystem, APFS and ReFS included.
#[test]
fn req_ws_013_where_the_copy_never_shares_blocks_no_filesystem_says_yes() {
    for name in [
        "btrfs",
        "bcachefs",
        "apfs",
        "refs",
        "xfs",
        "zfs",
        "ext4",
        "ntfs",
        "overlay",
        "",
        "something-new",
    ] {
        assert_eq!(reflink_on(false, name), Reflink::No, "{name}");
    }
}

/// REQ-WS-013, P10: what this platform reports is what its copy does, by `cfg`: the filesystem's
/// type on Linux and Android; `no` on macOS and on Windows, for the filesystems that can share
/// blocks and for a name that is not known.
#[test]
fn req_ws_013_the_reported_word_is_the_platforms() {
    assert_eq!(
        COPY_SHARES_BLOCKS,
        cfg!(any(target_os = "linux", target_os = "android"))
    );
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        assert_eq!(reflink_of("btrfs"), Reflink::Yes);
        assert_eq!(reflink_of("ext4"), Reflink::No);
        assert_eq!(reflink_of(""), Reflink::Unknown);
    }
    #[cfg(target_os = "macos")]
    for name in ["apfs", "hfsplus", "", "something-new"] {
        assert_eq!(reflink_of(name), Reflink::No, "{name}");
    }
    #[cfg(windows)]
    for name in ["refs", "ntfs", "", "something-new"] {
        assert_eq!(reflink_of(name), Reflink::No, "{name}");
    }
}

/// REQ-WS-013: the sizes the view measures are the regular files' bytes, links
/// not followed, a missing directory nothing.
#[test]
fn req_ws_013_dir_bytes_counts_regular_files_only() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
    std::fs::write(dir.path().join("a/one"), [0u8; 10]).unwrap();
    std::fs::write(dir.path().join("a/b/two"), [0u8; 20]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path().join("a"), dir.path().join("link")).unwrap();
    assert_eq!(dir_bytes(dir.path()), 30);
    assert_eq!(dir_bytes(&dir.path().join("missing")), 0);
}

/// The words for people.
#[test]
fn bytes_and_ages_are_written_for_people() {
    use crate::messages::{age_text, bytes_text};
    assert_eq!(bytes_text(0), "0 B");
    assert_eq!(bytes_text(1023), "1023 B");
    assert_eq!(bytes_text(1024), "1.0 KiB");
    assert_eq!(bytes_text(1536 * 1024), "1.5 MiB");
    assert_eq!(age_text(-5), "0s");
    assert_eq!(age_text(59), "59s");
    assert_eq!(age_text(60), "1m");
    assert_eq!(age_text(7200), "2h");
    assert_eq!(age_text(3 * 86_400 + 5), "3d");
}
