use blitz_dom::util::ToColorColor as _;
use style::color::AbsoluteColor;
pub(crate) use style::computed_values::filter::single_value::T as StyloFilter;

use anyrender::filters::{Filter, FilterEffect};
use kurbo::Rect;

pub(crate) fn convert_filters(filters: &[StyloFilter], bounds: Rect) -> Option<Filter> {
    if filters.is_empty() {
        return None;
    }

    Some(Filter::linear_list(
        filters.iter().filter_map(convert_single_filter),
        bounds,
    ))
}

pub(crate) fn convert_single_filter(filter: &StyloFilter) -> Option<FilterEffect> {
    Some(match filter {
        StyloFilter::Blur(radius) => FilterEffect::blur(radius.px()),
        StyloFilter::Brightness(amount) => FilterEffect::brightness(amount.0),
        StyloFilter::Contrast(amount) => FilterEffect::contrast(amount.0),
        StyloFilter::Grayscale(amount) => FilterEffect::grayscale(amount.0),
        StyloFilter::HueRotate(angle) => FilterEffect::hue_rotate(angle.radians()),
        StyloFilter::Invert(amount) => FilterEffect::invert(amount.0),
        StyloFilter::Opacity(amount) => FilterEffect::opacity(amount.0),
        StyloFilter::Saturate(amount) => FilterEffect::saturate(amount.0),
        StyloFilter::Sepia(amount) => FilterEffect::sepia(amount.0),
        StyloFilter::DropShadow(shadow) => FilterEffect::drop_shadow(
            shadow.horizontal.px(),
            shadow.vertical.px(),
            shadow.blur.px(),
            // TODO: pass in correct currentColor
            shadow
                .color
                .resolve_to_absolute(&AbsoluteColor::BLACK)
                .as_color_color(),
        ),
        // rustx: `url(#liquid-glass)` is thick glass, which rustx-native draws
        // for `backdrop-filter` (what is behind bent at the edges). Said as a
        // displacement of that many pixels; any other reference is dropped.
        StyloFilter::Url(url) if liquid_glass(url) => {
            FilterEffect::DisplacementMap(anyrender::filters::displacement::DisplacementMapFilter {
                scale: 24.0,
                x_channel: anyrender::filters::displacement::ColorChannel::Red,
                y_channel: anyrender::filters::displacement::ColorChannel::Green,
            })
        }
        StyloFilter::Url(_) => return None,
    })
}

/// `url(#liquid-glass)`, resolved against the page's address or not.
fn liquid_glass(url: &style::values::computed::url::ComputedUrl) -> bool {
    use style::values::computed::url::ComputedUrl;
    match url {
        ComputedUrl::Valid(url) => url.fragment() == Some("liquid-glass"),
        ComputedUrl::Invalid(text) => text.ends_with("#liquid-glass"),
    }
}
