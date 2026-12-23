//! `<img src="rustx-frame://name">`: the pixels a task published under that
//! name (`rustx_webview::pictures`), painted as they are.
//!
//! The `src` never reaches Blitz (it would try to fetch and decode it): the
//! element keeps the name in `data-rustx-frame` and is remembered here. At
//! every frame the latest publication of each name shown replaces the
//! element's picture. A picture of the same size changes no style and no
//! layout: the next paint draws the new pixels, and `crate::damage` finds
//! that only the image's box changed. A new size relayouts the element, as
//! an `<img>` that finished loading does.

use std::sync::Arc;

use blitz_dom::Document as _;
use blitz_dom::node::{ImageData, RasterImageData, SpecialElementData};
use blitz_dom::{LocalName, NodeId, QualName, ns};
use rustx_webview::pictures;

use crate::apply::NativeDoc;

/// An element showing a published name, and what it shows now.
pub(crate) struct Shown {
    name: String,
    generation: u64,
    size: (u32, u32),
}

/// What [`present`] changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Presented {
    /// Elements given a new picture.
    pub pictures: usize,
    /// Of those, the ones whose size changed (laid out again).
    pub resized: usize,
}

fn attr(name: &str) -> QualName {
    QualName::new(None, ns!(), LocalName::from(name))
}

/// The attribute the `src` is kept in instead (CSS can select it).
pub(crate) const ATTR: &str = "data-rustx-frame";

/// `src` is being set to `value` on `node`: when it is a published name,
/// remember it and return the attribute to set instead.
pub(crate) fn src_set(doc: &mut NativeDoc, node: NodeId, value: &str) -> Option<QualName> {
    match pictures::name_of(value) {
        Some(name) => {
            doc.pictures.insert(
                node,
                Shown {
                    name: name.to_string(),
                    generation: 0,
                    size: (0, 0),
                },
            );
            Some(attr(ATTR))
        }
        None => {
            doc.pictures.remove(&node);
            None
        }
    }
}

/// Give each element showing a name the name's latest picture.
pub(crate) fn present(doc: &mut NativeDoc) -> Presented {
    let mut done = Presented::default();
    if doc.pictures.is_empty() {
        return done;
    }
    let mut inner = doc.html.inner_mut();
    for (&node, shown) in doc.pictures.iter_mut() {
        let Some(picture) = pictures::newer(&shown.name, shown.generation) else {
            continue;
        };
        let Some(n) = inner.get_node_mut(node) else {
            continue;
        };
        let Some(element) = n.element_data_mut() else {
            continue;
        };
        let size = (picture.width, picture.height);
        element.special_data = SpecialElementData::Image(Box::new(ImageData::Raster(
            RasterImageData::new(picture.width, picture.height, Arc::clone(&picture.rgba)),
        )));
        if size != shown.size {
            // As Blitz does for an `<img>` that loaded (`apply_loaded_image`:
            // its `ALL_DAMAGE`).
            n.clear_layout_cache();
            n.insert_damage(style::selector_parser::RestyleDamage::from_bits_retain(
                0b_0000_0001_1110_1111,
            ));
            done.resized += 1;
        }
        shown.generation = picture.generation;
        shown.size = size;
        pictures::taken(&shown.name);
        done.pictures += 1;
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_dom::Document as _;
    use serde_json::json;

    const W: u32 = 200;
    const H: u32 = 150;

    fn doc_showing(name: &str) -> NativeDoc {
        let html = blitz_html::HtmlDocument::from_html(
            "<html><head><style>body { margin: 0; background: #fff }</style></head><body><div id=root><p>text</p></div></body></html>",
            blitz_dom::DocumentConfig {
                ua_stylesheets: crate::user_agent_sheets(),
                ..Default::default()
            },
        );
        let mut doc = NativeDoc::new(html);
        doc.inner_mut().set_viewport(blitz_traits::shell::Viewport {
            window_size: (W, H),
            ..Default::default()
        });
        let ops = [
            json!(["by", 1, "root"]),
            json!(["el", 2, "img"]),
            json!(["sa", 2, "style", "display:block;width:40px;height:30px"]),
            json!(["sa", 2, "src", pictures::url(name)]),
            json!(["ap", 1, 2]),
        ];
        assert_eq!(doc.apply(&ops), ops.len());
        doc.inner_mut()
            .resolve_frame(blitz_traits::time::Timestamp::ZERO);
        doc
    }

    fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Arc<Vec<u8>> {
        Arc::new(
            (0..w * h)
                .flat_map(|_| [rgb[0], rgb[1], rgb[2], 255])
                .collect(),
        )
    }

    fn scene(doc: &mut NativeDoc) -> anyrender::Scene {
        doc.inner_mut().resolve_at_frame_time();
        let mut inner = doc.inner_mut();
        crate::damage::record(W, H, |p| {
            blitz_paint::paint_scene(p, &mut inner, 1.0, W, H, 0, 0)
        })
    }

    #[test]
    fn the_src_is_kept_from_blitz_and_the_element_remembered() {
        let mut doc = doc_showing("t-remembered");
        let img = doc.ids[&2];
        let inner = doc.inner();
        let el = inner.get_node(img).unwrap().element_data().unwrap();
        assert!(el.attr(LocalName::from("src")).is_none());
        assert_eq!(
            el.attr(LocalName::from(ATTR)),
            Some(pictures::url("t-remembered").as_str())
        );
        drop(inner);
        assert!(doc.pictures.contains_key(&img));
        // Another src: an ordinary picture again.
        doc.apply(&[json!(["sa", 2, "src", "data:image/png;base64,"])]);
        assert!(!doc.pictures.contains_key(&img));
        doc.apply(&[json!(["sa", 2, "src", pictures::url("t-remembered")])]);
        doc.apply(&[json!(["rm", 2])]);
        assert!(doc.pictures.is_empty(), "a removed element is forgotten");
    }

    #[test]
    fn each_generation_is_taken_once() {
        let name = "t-generation";
        let mut doc = doc_showing(name);
        assert_eq!(present(&mut doc), Presented::default(), "nothing published");
        pictures::publish_rgba(name, 4, 3, solid(4, 3, [255, 0, 0])).unwrap();
        assert_eq!(
            present(&mut doc),
            Presented {
                pictures: 1,
                resized: 1
            }
        );
        assert_eq!(
            present(&mut doc),
            Presented::default(),
            "the same publication"
        );
        pictures::publish_rgba(name, 4, 3, solid(4, 3, [0, 255, 0])).unwrap();
        pictures::publish_rgba(name, 4, 3, solid(4, 3, [0, 0, 255])).unwrap();
        assert_eq!(
            present(&mut doc),
            Presented {
                pictures: 1,
                resized: 0
            },
            "the latest of two, same size"
        );
        assert_eq!(pictures::shown(name), 2);
        let img = doc.ids[&2];
        let inner = doc.inner();
        let el = inner.get_node(img).unwrap().element_data().unwrap();
        assert_eq!(
            &el.raster_image_data().unwrap().data.data()[..4],
            &[0, 0, 255, 255]
        );
        drop(inner);
        pictures::publish_rgba(name, 8, 6, solid(8, 6, [0, 0, 255])).unwrap();
        assert_eq!(
            present(&mut doc),
            Presented {
                pictures: 1,
                resized: 1
            }
        );
        pictures::clear(name);
    }

    #[test]
    fn a_new_picture_of_the_same_size_damages_only_its_box() {
        let name = "t-damage";
        let mut doc = doc_showing(name);
        pictures::publish_rgba(name, 4, 3, solid(4, 3, [255, 0, 0])).unwrap();
        present(&mut doc);
        let mut painter = crate::damage::Painter::new();
        let mut whole = vec![0u8; (W * H * 4) as usize];
        let first = scene(&mut doc);
        painter.paint(first, W, H, 1, &mut whole);
        let img = doc.ids[&2];
        let r = doc.inner().get_client_bounding_rect(img).unwrap();
        let bounds = kurbo::Rect::new(r.x, r.y, r.x + r.width, r.y + r.height);

        pictures::publish_rgba(name, 4, 3, solid(4, 3, [0, 255, 0])).unwrap();
        present(&mut doc);
        let next = scene(&mut doc);
        let painted = painter.paint(next, W, H, 1, &mut whole);
        match &painted {
            crate::damage::Painted::Part(parts) => {
                // Whole pixels, outward, and the edge's antialiasing.
                for &part in parts {
                    assert!(
                        bounds.inflate(2.0, 2.0).contains_rect(part),
                        "{part:?} is outside the image's box {bounds:?}"
                    );
                }
            }
            _ => panic!("a part of the window, not all of it or nothing"),
        }
        for (r, pixels) in painter.parts(&painted) {
            let (x0, y0, rw) = (r.x0 as usize, r.y0 as usize, r.width() as usize);
            for (row, line) in pixels.chunks_exact(rw * 4).enumerate() {
                let at = ((y0 + row) * W as usize + x0) * 4;
                whole[at..at + rw * 4].copy_from_slice(line);
            }
        }
        // The green is on screen, in the middle of the box.
        let (cx, cy) = ((bounds.x0 + 20.0) as usize, (bounds.y0 + 15.0) as usize);
        let at = (cy * W as usize + cx) * 4;
        assert_eq!(&whole[at..at + 3], &[0, 255, 0]);
        pictures::clear(name);
    }
}
