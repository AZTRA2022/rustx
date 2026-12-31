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
// shortcut: the scripts below only; text in another script under an
// untracked `lang` still asks fontconfig per node. Fix in fontique (keep
// untracked keys) when a page in such a script shows it.
fn system() -> FontContext {
    let mut collection = Collection::new(CollectionOptions {
        shared: false,
        system_fonts: true,
    });
    collection.register_fonts(Blob::new(Arc::new(blitz_dom::BULLET_FONT) as _), None);
    for script in [*b"Latn", *b"Zyyy", *b"Zinh", *b"Cyrl", *b"Grek"] {
        let key = FallbackKey::new(Script::from_bytes(script), None);
        collection.fallback_families(key).for_each(drop);
    }
    FontContext {
        collection,
        source_cache: SourceCache::new_shared(),
    }
}
