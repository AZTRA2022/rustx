//! Le logo d'un fichier selon son extension : le nom d'un logo de
//! material-icon-theme (MIT), dessiné par `file_logo` dans `app/page.rsx`.
//! Table générée depuis `dist/material-icons.json` du paquet 5.41.0.

/// Extension (en minuscules) → logo.
const LOGOS: &[(&str, &str)] = &[
    ("7z", "zip"),
    ("ai", "adobe-illustrator"),
    ("apk", "android"),
    ("avi", "video"),
    ("bash", "console"),
    ("bat", "console"),
    ("blend", "blender"),
    ("bmp", "image"),
    ("bz2", "zip"),
    ("c", "c"),
    ("cc", "cpp"),
    ("conf", "settings"),
    ("cpp", "cpp"),
    ("cs", "csharp"),
    ("css", "css"),
    ("csv", "table"),
    ("dart", "dart"),
    ("db", "database"),
    ("deb", "zip"),
    ("dmg", "disc"),
    ("doc", "word"),
    ("docx", "word"),
    ("env", "tune"),
    ("epub", "epub"),
    ("exe", "exe"),
    ("fig", "figma"),
    ("flac", "audio"),
    ("gif", "image"),
    ("go", "go"),
    ("gz", "zip"),
    ("h", "h"),
    ("heic", "image"),
    ("hpp", "hpp"),
    ("htm", "html"),
    ("html", "html"),
    ("ico", "image"),
    ("ini", "settings"),
    ("ipynb", "jupyter"),
    ("iso", "disc"),
    ("jar", "jar"),
    ("java", "java"),
    ("jpeg", "image"),
    ("jpg", "image"),
    ("js", "javascript"),
    ("json", "json"),
    ("jsx", "react"),
    ("key", "key"),
    ("kt", "kotlin"),
    ("lock", "lock"),
    ("log", "log"),
    ("lua", "lua"),
    ("m4a", "audio"),
    ("md", "markdown"),
    ("mjs", "javascript"),
    ("mkv", "video"),
    ("mov", "video"),
    ("mp3", "audio"),
    ("mp4", "video"),
    ("msi", "exe"),
    ("odp", "powerpoint"),
    ("ods", "table"),
    ("odt", "word"),
    ("ogg", "video"),
    ("otf", "font"),
    ("pdf", "pdf"),
    ("pem", "key"),
    ("php", "php"),
    ("png", "image"),
    ("ppt", "powerpoint"),
    ("pptx", "powerpoint"),
    ("ps1", "powershell"),
    ("psd", "adobe-photoshop"),
    ("py", "python"),
    ("r", "r"),
    ("rar", "zip"),
    ("rb", "ruby"),
    ("rpm", "zip"),
    ("rs", "rust"),
    ("rtf", "word"),
    ("scss", "sass"),
    ("sh", "console"),
    ("sql", "database"),
    ("sqlite", "database"),
    ("svelte", "svelte"),
    ("svg", "svg"),
    ("swift", "swift"),
    ("tar", "zip"),
    ("tgz", "zip"),
    ("toml", "toml"),
    ("ts", "typescript"),
    ("tsv", "table"),
    ("tsx", "react_ts"),
    ("ttf", "font"),
    ("txt", "document"),
    ("vue", "vue"),
    ("wav", "audio"),
    ("webm", "video"),
    ("webp", "image"),
    ("woff", "font"),
    ("woff2", "font"),
    ("xls", "table"),
    ("xlsx", "table"),
    ("xml", "xml"),
    ("xz", "zip"),
    ("yaml", "yaml"),
    ("yml", "yaml"),
    ("zip", "zip"),
    ("zsh", "console"),
];

/// Le logo d'un dossier.
pub const FOLDER: &str = "folder";

/// Le logo du fichier `name`, d'après sa dernière extension, sans tenir
/// compte de la casse ; `file` (le logo générique) sinon.
pub fn file_icon(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    LOGOS
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map_or("file", |(_, k)| k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_follows_the_extension_whatever_its_case() {
        assert_eq!(file_icon("Rapport.PDF"), "pdf");
        assert_eq!(file_icon("main.rs"), "rust");
        assert_eq!(file_icon("photo.JPeG"), "image");
        assert_eq!(file_icon("sauvegarde.tar.gz"), "zip");
        assert_eq!(file_icon("notes"), "file");
        assert_eq!(file_icon("inconnu.zzz"), "file");
        assert_eq!(file_icon("fin."), "file");
        assert_eq!(file_icon(".env"), "tune");
        assert!(LOGOS.len() >= 50);
    }
}
