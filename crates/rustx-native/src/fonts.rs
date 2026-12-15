//! The fonts a window may use.
//!
//! By default, the system's (fontconfig): every installed family, with
//! fallback for any script, at the cost of the system's font list in memory.
//! `RUSTX_FONTS=/a.ttf:/b.ttf` gives a window only those files instead, the
//! first one sans-serif and any family named `...Mono...` monospace: for a
//! device whose fonts are known, the smallest a window gets.

use std::sync::Arc;

use blitz_dom::FontContext;
use parley::fontique::{Blob, Collection, CollectionOptions, GenericFamily};

pub(crate) fn context() -> Option<FontContext> {
    let list = std::env::var("RUSTX_FONTS").ok()?;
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
