//! Trek: reads an SVG somebody else made without letting it end the app. The library (`usvg`,
//! `resvg`) recurses for every element inside another and for every element that links to one,
//! works through a huge number piece by piece, and panics on others. It runs on threads with half
//! a megabyte of stack, where a panic ends the program and a used-up stack always does.

use std::borrow::Cow;
use std::collections::HashSet;
use usvg::{Error, Transform};

/// Levels read on the caller's own stack: more than pictures have, a tenth of what fits.
const SHALLOW: usize = 48;
/// Levels read at all, on a stack made for them.
const DEEP: usize = 16_000;
/// A level's stack, at most. Measured at 7 KB (`<use>` in a `<symbol>`), built without
/// optimization for the crates around the library.
const LEVEL: usize = 10 << 10;
/// Digits before the point that no picture's length has. An arc is cut into more pieces the larger
/// it is: with 28 it takes seconds, with 38 hours.
const HUGE: usize = 16;
/// Dashes a picture's lines are drawn with in all, at most. Each is a shape of its own, and the
/// library stops only at a million a line: 8 s. This many are more than fit side by side.
const DASHES: f32 = 100_000.;
/// How much larger than a square around the picture a group drawn apart may be. The library clips
/// one to five times the picture's sides: 25 times its area, 50 for a group turned by 45 degrees,
/// and somewhat more here so that none of those is refused.
const LAYER: f32 = 60.;
/// And at most, in pixels: that clip of the largest picture drawn (`MAX_SIZE`).
const LARGEST_LAYER: f32 = 25. * 8192. * 8192.;

/// What `read` makes of the SVG (its text, unpacked), or an error where it can't be read safely.
/// Whatever is made of the picture's tree is made, and dropped, inside `read`.
pub fn read_svg<R: Send>(
    bytes: &[u8],
    read: impl FnOnce(&str) -> Result<R, Error> + Send,
) -> Result<R, Error> {
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        Cow::Owned(usvg::decompress_svgz(bytes)?)
    } else {
        Cow::Borrowed(bytes)
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::NotAnUtf8Str)?;
    let mut levels = levels(text).ok_or(Error::ElementsLimitReached)?;
    // Room for a picture in this one: see `inner_is_safe`.
    if text.contains("<image") {
        levels += 2 * SHALLOW;
    }
    let read = move || trek_caught::caught(|| read(text)).unwrap_or(Err(Error::InvalidSize));
    if levels <= SHALLOW {
        return read();
    }
    if levels > DEEP {
        return Err(Error::ElementsLimitReached);
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("svg".into())
            .stack_size((1 << 20) + levels * LEVEL)
            .spawn_scoped(scope, read)
            .map_err(|_| Error::ElementsLimitReached)?
            .join()
            .unwrap_or(Err(Error::InvalidSize))
    })
}

/// Whether `data`, a picture inside an SVG, can be read on that one's stack: a shallow SVG with no
/// picture in it, or no SVG at all.
pub(super) fn inner_is_safe(data: &[u8]) -> bool {
    let data = match data
        .starts_with(&[0x1f, 0x8b])
        .then(|| usvg::decompress_svgz(data))
    {
        Some(Ok(unpacked)) => Cow::Owned(unpacked),
        Some(Err(_)) => return false,
        None => Cow::Borrowed(data),
    };
    match std::str::from_utf8(&data) {
        Ok(text) => !text.contains("<image") && levels(text).is_some_and(|n| n <= SHALLOW),
        Err(_) => true,
    }
}

/// Refuses a picture whose dashed lines would take seconds to draw. Called inside `read_svg`, as
/// it goes as deep as the picture does.
pub fn check_dashes(tree: &usvg::Tree) -> Result<(), Error> {
    let mut left = DASHES;
    count_dashes(tree.root(), &mut left);
    // Not a number, where a length isn't one, is refused as well.
    (left > 0.).then_some(()).ok_or(Error::ElementsLimitReached)
}

fn count_dashes(group: &usvg::Group, left: &mut f32) {
    for node in group.children() {
        if let usvg::Node::Path(path) = node
            && let Some(dashes) = path.stroke().and_then(|s| s.dasharray())
        {
            let pattern: f32 = dashes.iter().sum();
            *left -= longest(path.data()) * (dashes.len() as f32 / 2.) / pattern;
        }
        if left.is_nan() || *left <= 0. {
            return;
        }
        if let usvg::Node::Group(group) = node {
            count_dashes(group, left);
        }
        // Its patterns, masks and clips, and the picture or the words it is.
        node.subroots(|root| count_dashes(root, left));
    }
}

/// Refuses a picture with a group that would take far more memory than the picture to draw, on a
/// `width` by `height` picture by `transform`. The library draws a group with a filter unturned, on
/// a picture of its own, and turns that: for a group that is nearly flat (`skewX(89.9)`), or some
/// inside each other, what it clips to grows without end. Called inside `read_svg`, as it goes as
/// deep as the picture does.
pub fn check_layers(
    tree: &usvg::Tree,
    transform: Transform,
    width: u32,
    height: u32,
) -> Result<(), Error> {
    let size = (width as f32, height as f32);
    let side = size.0.max(size.1);
    let most = (LAYER * side * side).min(LARGEST_LAYER);
    let fits = layers_fit(tree.root(), transform, size, clip_of(size), most);
    fits.then_some(()).ok_or(Error::InvalidSize)
}

/// What the library clips a group to on a picture of `size`.
fn clip_of(size: (f32, f32)) -> (f32, f32) {
    (size.0 * 5., size.1 * 5.)
}

/// Whether no group in `group`, itself drawn on a picture of `size`, is larger than `most`. As
/// `render_group` in the library works it out, but for where things are: only how large.
fn layers_fit(
    group: &usvg::Group,
    transform: Transform,
    size: (f32, f32),
    clip: (f32, f32),
    most: f32,
) -> bool {
    group.children().iter().all(|node| match node {
        usvg::Node::Group(group) => group_fits(group, transform, size, clip, most),
        usvg::Node::Path(path) => {
            let paints = [
                path.fill().map(|f| f.paint()),
                path.stroke().map(|s| s.paint()),
            ];
            paints.into_iter().flatten().all(|paint| match paint {
                usvg::Paint::Pattern(pattern) => {
                    // Its tile is a picture of its own, clipped to nothing.
                    let transform = scale_of(transform.pre_concat(pattern.transform()));
                    let tile = pattern.rect();
                    let size = (tile.width() * transform.sx, tile.height() * transform.sy);
                    size.0 * size.1 <= most
                        && layers_fit(pattern.root(), transform, size, clip, most)
                }
                _ => true,
            })
        }
        usvg::Node::Image(image) => match image.kind() {
            usvg::ImageKind::SVG(tree) => {
                layers_fit(tree.root(), transform, size, clip_of(size), most)
            }
            _ => true,
        },
        usvg::Node::Text(text) => group_fits(text.flattened(), transform, size, clip, most),
    })
}

fn scale_of(transform: Transform) -> Transform {
    let (sx, sy) = transform.get_scale();
    Transform::from_scale(sx, sy)
}

fn group_fits(
    group: &usvg::Group,
    transform: Transform,
    mut size: (f32, f32),
    mut clip: (f32, f32),
    most: f32,
) -> bool {
    let mut transform = transform.pre_concat(group.transform());
    if !group.filters().is_empty() {
        // By its columns, as the library does; `get_scale` goes by its rows.
        let sx = transform.sx.hypot(transform.ky);
        let sy = transform.kx.hypot(transform.sy);
        // How the group is turned and skewed, which is undone for its picture and for the clip.
        let turned = transform.pre_scale(1. / sx, 1. / sy);
        let flat = (turned.sx * turned.sy - turned.kx * turned.ky).abs();
        clip = (
            (clip.0 * turned.sy.abs() + clip.1 * turned.kx.abs()) / flat,
            (clip.0 * turned.ky.abs() + clip.1 * turned.sx.abs()) / flat,
        );
        transform = Transform::from_scale(sx, sy);
    }
    if group.should_isolate() {
        // One with no size isn't drawn.
        let Some(area) = group.layer_bounding_box().transform(transform) else {
            return true;
        };
        // In whole pixels, and with a margin, as the library has it.
        let side = |length: f32, clip: f32| (length.ceil() + 4.).min(clip.ceil());
        size = (side(area.width(), clip.0), side(area.height(), clip.1));
        if size.0 * size.1 > most {
            return false;
        }
    }
    let mut in_filters = group.filters().iter().flat_map(|f| f.primitives());
    let mut masks = std::iter::successors(group.mask(), |mask| mask.mask());
    layers_fit(group, transform, size, clip, most)
        && masks.all(|mask| layers_fit(mask.root(), transform, size, clip, most))
        && in_filters.all(|part| match part.kind() {
            usvg::filter::Kind::Image(image) => {
                layers_fit(image.root(), scale_of(transform), size, size, most)
            }
            _ => true,
        })
}

/// `path`'s length, or somewhat more: a curve is no longer than the way by its handles.
fn longest(path: &usvg::tiny_skia_path::Path) -> f32 {
    use usvg::tiny_skia_path::{PathSegment, Point};
    let (mut length, mut at, mut start) = (0., Point::zero(), Point::zero());
    let mut go = |at: &mut Point, to: Point| {
        length += at.distance(to);
        *at = to;
    };
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(to) => (at, start) = (to, to),
            PathSegment::LineTo(to) => go(&mut at, to),
            PathSegment::QuadTo(a, to) => [a, to].into_iter().for_each(|p| go(&mut at, p)),
            PathSegment::CubicTo(a, b, to) => [a, b, to].into_iter().for_each(|p| go(&mut at, p)),
            PathSegment::Close => go(&mut at, start),
        }
    }
    length
}

/// How deep the library can come to recurse over `svg`, at most: no element is inside itself, so
/// never more than there are, nor more than the deepest nesting once for each element linked to.
/// `None` for one that can't be bounded or takes forever.
fn levels(svg: &str) -> Option<usize> {
    let bytes = svg.as_bytes();
    let (mut at, mut depth, mut deepest, mut elements) = (0, 0usize, 0, 0usize);
    let past = |at: usize, end: &str| {
        svg[at..]
            .find(end)
            .map_or(bytes.len(), |i| at + i + end.len())
    };
    while let Some(open) = svg[at..].find('<') {
        at += open;
        let rest = &svg[at..];
        if rest.starts_with("<!--") {
            at = past(at, "-->");
        } else if rest.starts_with("<![CDATA[") {
            at = past(at, "]]>");
        } else if rest.starts_with("<?") {
            at = past(at, "?>");
        } else if rest.starts_with("<!ENTITY") {
            // Its words stand wherever its name does: elements there aren't seen here.
            let end = tag_end(bytes, at);
            if svg[at + 1..end].contains(['<', '&']) {
                return None;
            }
            at = end;
        } else if rest.starts_with("<!") {
            // A document type's own declarations follow, inside its brackets.
            at += 2;
        } else if rest.starts_with("</") {
            depth = depth.saturating_sub(1);
            at += 2;
        } else {
            let end = tag_end(bytes, at);
            elements += 1;
            deepest = deepest.max(depth + 1);
            if !svg[at..end].ends_with("/>") {
                depth += 1;
            }
            if !lengths_are_sane(&svg[at..end]) {
                return None;
            }
            at = end;
        }
    }
    // Every `#name`, colours too: which of them are links is the library's to say.
    let names: HashSet<&str> = svg
        .split('#')
        .skip(1)
        .map(|after| {
            let end =
                after.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '<'));
            &after[..end.unwrap_or(after.len())]
        })
        .collect();
    Some(elements.min(deepest.saturating_mul(names.len() + 1)))
}

/// Past the `>` that closes the tag at `at`; one in quotes doesn't.
fn tag_end(bytes: &[u8], at: usize) -> usize {
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate().skip(at) {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if matches!(b, b'"' | b'\'') => quote = Some(b),
            None if b == b'>' => return i + 1,
            None => {}
        }
    }
    bytes.len()
}

/// Whether the numbers of a tag's shapes are ones a picture could have.
fn lengths_are_sane(tag: &str) -> bool {
    let mut parts = tag.split(['"', '\'']);
    while let (Some(name), Some(value)) = (parts.next(), parts.next()) {
        let name = name.trim_end().trim_end_matches('=').trim_end();
        let name = name.rsplit(char::is_whitespace).next().unwrap_or_default();
        if matches!(name, "d" | "r" | "rx" | "ry" | "width" | "height") && !numbers_are_sane(value)
        {
            return false;
        }
    }
    true
}

fn numbers_are_sane(value: &str) -> bool {
    // As an entity's or a character's code a number can't be read here.
    if value.contains('&') {
        return false;
    }
    let bytes = value.as_bytes();
    let digits = |from: usize| {
        let more = bytes[from.min(bytes.len())..].iter();
        from + more.take_while(|b| b.is_ascii_digit()).count()
    };
    let mut at = 0;
    while at < bytes.len() {
        if !(bytes[at].is_ascii_digit() || bytes[at] == b'.') {
            at += 1;
            continue;
        }
        let whole = digits(at);
        let mut size = value[at..whole].trim_start_matches('0').len();
        at = whole;
        if bytes.get(at) == Some(&b'.') {
            at = digits(at + 1);
        }
        if matches!(bytes.get(at), Some(b'e' | b'E')) {
            let sign = matches!(bytes.get(at + 1), Some(b'+' | b'-')) as usize;
            let end = digits(at + 1 + sign);
            if bytes.get(at + 1) != Some(&b'-') && end > at + 1 + sign {
                size = size.saturating_add(value[at + 1 + sign..end].parse().unwrap_or(usize::MAX));
            }
            at = end;
        }
        if size > HUGE {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_never_fewer_than_the_nesting() {
        assert_eq!(levels("<svg><g><path d='M0 0h9'/></g></svg>"), Some(3));
        assert_eq!(levels("<!-- <g><g> --><svg><a b='>'/><a/></svg>"), Some(2));
        assert_eq!(
            levels("<svg><use href='#a'/><g id='a'><b/></g></svg>"),
            Some(4)
        );
        assert_eq!(
            levels("<!DOCTYPE svg [<!ENTITY a \"<g><g/></g>\">]><svg>&a;</svg>"),
            None
        );
        assert_eq!(
            levels("<!DOCTYPE svg [<!ENTITY a \"http://b\">]><svg/>"),
            Some(1)
        );
    }

    #[test]
    fn only_impossible_numbers_are_refused() {
        for fine in [
            "M0 0a2 2 0 1 0 3.5.5z",
            "1e5",
            "1e-38",
            "0.00000000000000000001",
            "M.12345678901234567890-3e",
            "100%",
            "",
        ] {
            assert!(numbers_are_sane(fine), "{fine}");
        }
        for not in [
            "a1e38 2",
            "0 01e38 3",
            "1E+30",
            "12345678e12",
            "100000000000000000000000000000",
            "1e99999999999999999999999",
            "&#49;e38",
        ] {
            assert!(!numbers_are_sane(not), "{not}");
        }
    }

    /// `svg` drawn at its own size.
    fn drawn(svg: &str) -> Result<(), Error> {
        read_svg(svg.as_bytes(), |svg| {
            let tree = usvg::Tree::from_str(svg, &usvg::Options::default())?;
            super::super::rasterize_tree(&tree, super::super::SvgSize::ScaleFactor(1.)).map(|_| ())
        })
    }

    #[test]
    fn a_line_of_countless_dashes_is_refused() {
        let svg = |inside: &str| {
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='100'>{inside}</svg>"
            )
        };
        let line = |dashes: &str| {
            format!("<path d='M0 50h100' stroke='#000' stroke-dasharray='{dashes}'/>")
        };
        assert!(drawn(&svg(&line("4 2"))).is_ok());
        assert!(drawn(&svg(&line("0.1"))).is_ok(), "fine, and still quick");
        let tiny = line("0.0001");
        let began = std::time::Instant::now();
        assert!(drawn(&svg(&tiny)).is_err(), "after {:?}", began.elapsed());
        // Wherever it's drawn from.
        let filled = "<rect width='100' height='100' fill='url(#p)'/>";
        let pattern = format!("<pattern id='p' width='1' height='1'>{tiny}</pattern>");
        assert!(drawn(&svg(&format!("{pattern}{filled}"))).is_err());
        let many = line("0.01").repeat(40);
        assert!(drawn(&svg(&many)).is_err(), "many add up");
    }

    /// The library's clip for a group drawn apart grows with how flat the group is.
    #[test]
    fn a_nearly_flat_group_isnt_drawn_on_a_picture_far_larger_than_its_own() {
        let sized = |height: u32, region: &str, groups: &[&str]| {
            let open: String = groups
                .iter()
                .map(|turn| format!("<g transform='{turn}' filter='url(#f)'>"))
                .collect();
            format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='{height}'>
                <filter id='f' {region}><feFlood/></filter>
                {open}<rect width='20' height='20'/>{}</svg>",
                "</g>".repeat(groups.len())
            )
        };
        let svg = |region: &str, groups: &[&str]| sized(50, region, groups);
        let endless = "filterUnits='userSpaceOnUse' x='-1e6' y='-1e6' width='2e6' height='2e6'";
        for turn in [
            "rotate(45)",
            "rotate(10)",
            "skewX(20)",
            "scale(3)",
            "scale(-1 9)",
        ] {
            assert!(drawn(&svg("", &[turn])).is_ok(), "{turn}");
            assert!(drawn(&svg(endless, &[turn])).is_ok(), "{turn}, clipped");
            assert!(
                drawn(&sized(100, endless, &[turn])).is_ok(),
                "{turn}, square"
            );
            assert!(drawn(&svg("", &[turn; 6])).is_ok(), "{turn}, six deep");
        }
        // Flat, but no larger for it.
        assert!(drawn(&svg("", &["skewX(89)"])).is_ok());
        for turns in [&["skewX(89.9)"][..], &["skewX(60)"; 6], &["rotate(45)"; 12]] {
            assert!(drawn(&svg(endless, turns)).is_err(), "{turns:?}");
        }
        let thin = "filterUnits='userSpaceOnUse' x='-1e9' y='0' width='2e9' height='1e-7'";
        assert!(drawn(&svg(thin, &["skewX(89.9999)"])).is_err(), "thin");
        // Wherever it's drawn from.
        let flat = "<g transform='skewX(89.9)' filter='url(#f)'><rect width='9' height='9'/></g>";
        let filter = format!("<filter id='f' {endless}><feFlood/></filter>");
        for from in [
            format!("<mask id='m'>{flat}</mask><rect width='9' height='9' mask='url(#m)'/>"),
            format!(
                "<pattern id='p' width='1' height='1'>{flat}</pattern>
                <rect width='9' height='9' fill='url(#p)'/>"
            ),
            "<pattern id='p' width='4e4' height='4e4' patternUnits='userSpaceOnUse'>
                <rect width='4e4' height='4e4'/></pattern><rect width='9' height='9' fill='url(#p)'/>"
                .to_string(),
        ] {
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50'>{filter}{from}</svg>"
            );
            assert!(drawn(&svg).is_err(), "{from}");
        }
    }

    #[test]
    fn a_panic_in_the_library_is_one_caught_on_purpose() {
        let shallow = "<svg/>".to_string();
        let deep = format!("{}{}", "<g>".repeat(60), "</g>".repeat(60));
        for svg in [shallow, deep] {
            let on_purpose = read_svg(svg.as_bytes(), |_| Ok(trek_caught::on_purpose()));
            assert!(on_purpose.unwrap());
            assert!(read_svg(svg.as_bytes(), |_| -> Result<(), Error> { panic!() }).is_err());
        }
    }
}
