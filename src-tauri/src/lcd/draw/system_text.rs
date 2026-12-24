//! `system-ui` at 600 on macOS, as WebKit draws it: Core Text sets the line (with its own fallback for the
//! characters SF does not have, such as kanji) and gives the outlines of the letters.

use std::cell::RefCell;

use core_foundation::attributed_string::CFMutableAttributedString;
use core_foundation::base::{CFRange, CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_graphics::geometry::CGAffineTransform;
use core_graphics::path::CGPathElementType;
use core_text::font::{self, CTFont, kCTFontSystemFontType};
use core_text::font_descriptor::{
    kCTFontOrientationDefault, kCTFontTraitsAttribute, kCTFontWeightTrait,
};
use core_text::line::CTLine;
use core_text::string_attributes::kCTFontAttributeName;

use super::{Glyph, Line, Path};

/// NSFontWeightSemibold, the weight WebKit takes for 600.
const SEMIBOLD: f64 = 0.3;

fn system_font(size: f32) -> CTFont {
    let ui = font::new_ui_font_for_language(kCTFontSystemFontType, f64::from(size), None);
    let weight = CFDictionary::from_CFType_pairs(&[(
        unsafe { CFString::wrap_under_get_rule(kCTFontWeightTrait) },
        CFNumber::from(SEMIBOLD).as_CFType(),
    )]);
    let traits: CFDictionary<CFString, CFType> = CFDictionary::from_CFType_pairs(&[(
        unsafe { CFString::wrap_under_get_rule(kCTFontTraitsAttribute) },
        weight.as_CFType(),
    )]);
    match ui
        .copy_descriptor()
        .create_copy_with_attributes(traits.to_untyped())
    {
        Ok(descriptor) => font::new_from_descriptor(&descriptor, f64::from(size)),
        Err(()) => ui,
    }
}

/// Where `textBaseline = 'middle'` puts the baseline below `y`: as for the other fonts, from the ascent and
/// the descent in whole pixels.
pub(super) fn middle(size: f32) -> f32 {
    let f = system_font(size);
    ((f.ascent().round() - f.descent().round()) / 2.0).floor() as f32
}

/// `s` set in `system-ui` at `size`, with `gap` after each letter.
pub(super) fn lay(s: &str, size: f32, gap: f32) -> Line {
    let mut text = CFMutableAttributedString::new();
    text.replace_str(&CFString::new(s), CFRange::init(0, 0));
    let all = CFRange::init(0, text.char_len());
    unsafe { text.set_attribute(all, kCTFontAttributeName, &system_font(size)) };
    let line = CTLine::new_with_attributed_string(text.as_concrete_TypeRef());
    let mut glyphs = Vec::new();
    let mut count = 0.0;
    let key = unsafe { CFString::wrap_under_get_rule(kCTFontAttributeName) };
    for run in line.glyph_runs().iter() {
        let Some(run_font) = run
            .attributes()
            .and_then(|a| a.find(&key).map(|v| v.clone()))
            .and_then(|v| v.downcast::<CTFont>())
        else {
            continue;
        };
        for (glyph, at) in run.glyphs().iter().zip(run.positions().iter()) {
            let mut bounds = core_graphics::geometry::CGRect::default();
            let ink = run_font.get_bounding_rects_for_glyphs(
                kCTFontOrientationDefault,
                std::slice::from_ref(glyph),
            );
            bounds.origin = ink.origin;
            bounds.size = ink.size;
            let path = run_font.create_path_for_glyph(
                *glyph,
                &CGAffineTransform::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0),
            );
            let segments = RefCell::new(Vec::new());
            if let Ok(path) = path {
                let (start, at_point) = (RefCell::new((0.0, 0.0)), RefCell::new((0.0, 0.0)));
                // Up is down on the screen: the outline is kept with y going down from the baseline.
                let p = |q: &core_graphics::geometry::CGPoint| (q.x as f32, -q.y as f32);
                path.apply(&|e| {
                    let points = e.points();
                    let mut segs = segments.borrow_mut();
                    let from = *at_point.borrow();
                    match e.element_type {
                        CGPathElementType::MoveToPoint => {
                            *start.borrow_mut() = p(&points[0]);
                            *at_point.borrow_mut() = p(&points[0]);
                        }
                        CGPathElementType::AddLineToPoint => {
                            let to = p(&points[0]);
                            segs.push((1, [from, to, to, to]));
                            *at_point.borrow_mut() = to;
                        }
                        CGPathElementType::AddQuadCurveToPoint => {
                            let to = p(&points[1]);
                            segs.push((2, [from, p(&points[0]), to, to]));
                            *at_point.borrow_mut() = to;
                        }
                        CGPathElementType::AddCurveToPoint => {
                            let to = p(&points[2]);
                            segs.push((3, [from, p(&points[0]), p(&points[1]), to]));
                            *at_point.borrow_mut() = to;
                        }
                        CGPathElementType::CloseSubpath => {
                            let to = *start.borrow();
                            if from != to {
                                segs.push((1, [from, to, to, to]));
                            }
                            *at_point.borrow_mut() = to;
                        }
                    }
                });
            }
            let ink = (bounds.size.width > 0.0 && bounds.size.height > 0.0).then_some((
                bounds.origin.x as f32,
                bounds.origin.y as f32,
                (bounds.origin.x + bounds.size.width) as f32,
                (bounds.origin.y + bounds.size.height) as f32,
            ));
            glyphs.push(Glyph {
                shape: Path::Ready(segments.into_inner(), ink),
                x: at.x as f32 + count * gap,
                y: at.y as f32,
            });
            count += 1.0;
        }
    }
    let width = line.get_typographic_bounds().width as f32 + count * gap;
    Line {
        glyphs,
        width,
        size,
        heavy: true,
    }
}
