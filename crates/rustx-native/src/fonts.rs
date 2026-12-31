//! The fonts a window may use.
//!
//! By default, the system's (fontconfig): every installed family, with
//! fallback for any script, at the cost of the system's font list in memory.
//! `RUSTX_FONTS=/a.ttf:/b.ttf` gives a window only those files instead, the
//! first one sans-serif and any family named `...Mono...` monospace: for a
//! device whose fonts are known, the smallest a window gets.

use std::sync::Arc;

use blitz_dom::FontContext;
use parley::fontique::{
    Blob, Collection, CollectionOptions, FallbackKey, GenericFamily, Script, SourceCache,
};

pub(crate) fn context() -> Option<FontContext> {
    let Ok(list) = std::env::var("RUSTX_FONTS") else {
        return Some(system());
    };
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: false,
    });
    let (mut sans, mut mono) = (Vec::new(), Vec::new());
    for path in list.split(':').filter(|p| !p.is_empty()) {
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("rustx-native: cannot read font {path}");
            continue;
        };
        for (family, _) in collection.register_fonts(Blob::new(Arc::new(bytes)), None) {
            let name = collection.family_name(family).unwrap_or("").to_string();
            if name.contains("Mono") {
                mono.push(family)
            } else {
                sans.push(family)
            }
        }
    }
    if mono.is_empty() {
        mono = sans.clone();
    }
    for generic in [
        GenericFamily::SansSerif,
        GenericFamily::SystemUi,
        GenericFamily::UiSansSerif,
        GenericFamily::Serif,
    ] {
        collection.set_generic_families(generic, sans.iter().copied());
    }
    for generic in [GenericFamily::Monospace, GenericFamily::UiMonospace] {
        collection.set_generic_families(generic, mono.iter().copied());
    }
    Some(FontContext {
        collection,
        source_cache: Default::default(),
    })
}

/// The system's fonts, as Blitz makes them, with the fallback fonts of the
/// common scripts looked up once.
///
/// fontique keeps a script's fallback only for the few locales it tracks
/// (Arabic, Chinese, Hindi...). Text under any other `lang` (`<html
/// lang="en">`, every template's) asked fontconfig again for each text node:
/// about 0.5 ms a node, 13 s before the first frame of 10 000 rows. Such a
/// locale reads the script's default entry instead, when there is one:
/// filled here, it is found.
///
/// The common scripts are looked up before the first frame; the others on a
/// thread of their own just after, so that a page in Japanese or Arabic
/// under `lang="en"` does not pay fontconfig per node either (2 000 rows of
/// Japanese: 4.6 s before the first frame, see `docs/performance-roadmap.md`
/// F1). The collection is shared for that: what the thread finds is written
/// to the shared data, and the window's handle reads it on its next lookup.
// shortcut: the scripts of the two lists only; a script in neither still
// asks fontconfig per node under an untracked `lang`.
fn system() -> FontContext {
    let mut collection = Collection::new(CollectionOptions {
        shared: true,
        system_fonts: true,
    });
    collection.register_fonts(Blob::new(Arc::new(blitz_dom::BULLET_FONT) as _), None);
    fill(
        &mut collection,
        &[*b"Latn", *b"Zyyy", *b"Zinh", *b"Cyrl", *b"Grek"],
    );
    let mut beside = collection.clone();
    let _ = std::thread::Builder::new()
        .name("rustx fonts".into())
        .spawn(move || fill(&mut beside, LATER));
    FontContext {
        collection,
        source_cache: SourceCache::new_shared(),
    }
}

/// The scripts looked up beside the window, after the first frame's.
const LATER: &[[u8; 4]] = &[
    *b"Hani", *b"Hira", *b"Kana", *b"Hang", *b"Arab", *b"Hebr", *b"Deva", *b"Beng", *b"Thai",
    *b"Taml", *b"Telu", *b"Knda", *b"Mlym", *b"Gujr", *b"Guru", *b"Orya", *b"Sinh", *b"Khmr",
    *b"Laoo", *b"Mymr", *b"Tibt", *b"Ethi", *b"Geor", *b"Armn", *b"Thaa", *b"Syrc", *b"Mong",
    *b"Cher", *b"Tfng", *b"Brai", *b"Zsye", *b"Zsym",
];

/// Look up the default fallback of each script, and keep it where every
/// handle of the collection finds it. All are asked before any is written,
/// so the window's handle copies the shared data once rather than per script.
fn fill(collection: &mut Collection, scripts: &[[u8; 4]]) {
    let found: Vec<(FallbackKey, Vec<parley::fontique::FamilyId>)> = scripts
        .iter()
        .map(|script| {
            let key = FallbackKey::new(Script::from_bytes(*script), None);
            (key, collection.fallback_families(key).collect())
        })
        .collect();
    for (key, families) in found {
        collection.set_fallbacks(key, families.into_iter());
    }
}
