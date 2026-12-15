//! The local library. Each test works in its own temporary folder.

use std::path::PathBuf;

use seetun_core::local::{self, DOWNLOADS, FAVORITES};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("seetun-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn old_downloads_move_but_other_files_stay() {
    let root = scratch("prepare");
    std::fs::write(root.join("ours.jpg"), "x").unwrap();
    std::fs::write(root.join("ours.credit.txt"), "Source: Wallhaven\nAuthor: a\n").unwrap();
    std::fs::write(root.join("theirs.jpg"), "x").unwrap();
    local::prepare(&root).unwrap();
    assert!(root.join(DOWNLOADS).join("ours.jpg").exists());
    assert_eq!(
        local::credit(&root.join(DOWNLOADS).join("ours.jpg")).unwrap().source,
        "Wallhaven"
    );
    assert!(root.join("theirs.jpg").exists());
    assert_eq!(local::folders(&root), vec![DOWNLOADS]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn transfer_and_rename_never_replace_a_file() {
    let root = scratch("transfer");
    local::prepare(&root).unwrap();
    let a = root.join(DOWNLOADS).join("a.jpg");
    std::fs::write(&a, "one").unwrap();
    let first = local::transfer(&a, &root.join(FAVORITES), false).unwrap();
    let second = local::transfer(&a, &root.join(FAVORITES), false).unwrap();
    assert_ne!(first, second);
    std::fs::write(root.join(DOWNLOADS).join("b.jpg"), "two").unwrap();
    assert!(local::rename(&a, "b").is_err());
    let renamed = local::rename(&a, "../c?").unwrap();
    assert_eq!(renamed, root.join(DOWNLOADS).join("c.jpg"));
    std::fs::remove_dir_all(root).unwrap();
}
