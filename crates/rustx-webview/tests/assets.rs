//! What the window's files are, as the engine serves them.

use rustx_webview::assets::serve;

fn folder() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rustx-assets-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("app/deep")).expect("a folder");
    std::fs::write(dir.join("app/index.html"), "<p>home</p>").expect("a page");
    std::fs::write(dir.join("app/deep/a b.css"), "p{}").expect("a style");
    std::fs::write(dir.join("secret.txt"), "outside").expect("a secret");
    dir
}

#[test]
fn files_are_served_from_the_folder_with_their_type() {
    let dir = folder();
    let root = dir.join("app");
    let home = serve(&root, "/");
    assert_eq!((home.status, home.mime), (200, "text/html; charset=utf-8"));
    assert_eq!(home.body, b"<p>home</p>");
    assert_eq!(serve(&root, "/index.html?v=2#x").status, 200);
    let style = serve(&root, "/deep/a%20b.css");
    assert_eq!((style.status, style.mime), (200, "text/css; charset=utf-8"));
    assert_eq!(serve(&root, "/missing.js").status, 404);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn nothing_outside_the_folder_is_served() {
    let dir = folder();
    let root = dir.join("app");
    for path in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/deep/../../secret.txt",
        "/..%5Csecret.txt",
        "/C:/Windows/win.ini",
        "//..//secret.txt",
        "/index.html%00.png",
    ] {
        let answer = serve(&root, path);
        assert_ne!(answer.status, 200, "{path} must not be served");
        assert_ne!(answer.body, b"outside", "{path} leaked the secret");
    }
    let _ = std::fs::remove_dir_all(dir);
}
