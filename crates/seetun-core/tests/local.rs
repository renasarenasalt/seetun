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

#[test]
fn folders_can_be_renamed_but_not_the_fixed_ones() {
    let root = scratch("rename-folder");
    std::fs::create_dir(root.join("Art")).unwrap();
    std::fs::create_dir(root.join("Maps")).unwrap();
    assert_eq!(local::rename_folder(&root, "Art", "Fan art").unwrap(), "Fan art");
    assert!(&root.join("Fan art").is_dir());
    assert!(local::rename_folder(&root, "Fan art", "maps").is_err());
    assert!(local::rename_folder(&root, "Fan art", "Downloads").is_err());
    assert!(local::rename_folder(&root, "Downloads", "Other").is_err());
    assert!(local::rename_folder(&root, "Fan art", "  ").is_err());
}

#[test]
fn deleting_an_image_removes_its_credit_file_too() {
    let root = scratch("delete");
    local::prepare(&root).unwrap();
    let image = root.join(DOWNLOADS).join("gone.jpg");
    std::fs::write(&image, "x").unwrap();
    std::fs::write(root.join(DOWNLOADS).join("gone.credit.txt"), "Source: a\n").unwrap();
    local::delete(&image).unwrap();
    assert!(!image.exists());
    assert!(!root.join(DOWNLOADS).join("gone.credit.txt").exists());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn live_folder_of_an_older_version_joins_the_library() {
    let root = scratch("adopt");
    std::fs::create_dir_all(root.join("Live").join("Downloads")).unwrap();
    std::fs::create_dir_all(root.join("Live").join("Rain")).unwrap();
    std::fs::create_dir_all(root.join(DOWNLOADS)).unwrap();
    std::fs::write(root.join("Live").join("Downloads").join("a.mp4"), b"a").unwrap();
    std::fs::write(root.join("Live").join("Rain").join("b.mp4"), b"b").unwrap();
    std::fs::write(root.join(DOWNLOADS).join("a.mp4"), b"kept").unwrap();
    assert_eq!(local::adopt_live_folder(&root), 1);
    assert_eq!(std::fs::read(root.join(DOWNLOADS).join("a.mp4")).unwrap(), b"kept");
    assert!(root.join("Rain").join("b.mp4").exists());
    assert_eq!(local::adopt_live_folder(&root), 0);
}
