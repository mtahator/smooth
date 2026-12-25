//! A paragraph with more than one style in it, broken into lines by DirectWrite, which also knows
//! which way Persian and Arabic run and where each character ended up.
use crate::painter::Shared;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use windows::core::*;
use windows::Win32::Graphics::DirectWrite::*;

/// The style of the characters `from..to`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Span {
    pub from: usize,
    pub to: usize,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub mono: bool,
    pub color: Option<Color>,
    /// What lies behind them.
    pub back: Option<Color>,
}

pub struct Para {
    pub(crate) layout: IDWriteTextLayout,
    /// Where each character starts in UTF-16, and one more for the end.
    at: Vec<u32>,
    pub spans: Vec<Span>,
    pub h: f32,
    pub rtl: bool,
}

impl Shared {
    pub fn para(&self, text: &str, size: f32, weight: u16, width: f32, rtl: bool, spans: Vec<Span>) -> Option<Para> {
        let mut at = vec![0];
        for c in text.chars() {
            at.push(at[at.len() - 1] + c.len_utf16() as u32);
        }
        let layout = self.layout(text, size, weight, Some(width.max(1.0))).ok()?;
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if rtl {
                layout.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT).ok()?;
            }
            for s in &spans {
                let Some((&from, &to)) = at.get(s.from).zip(at.get(s.to)) else { continue };
                let range = DWRITE_TEXT_RANGE { startPosition: from, length: to.saturating_sub(from) };
                if s.bold {
                    let _ = layout.SetFontWeight(DWRITE_FONT_WEIGHT(700), range);
                }
                if s.italic {
                    let _ = layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range);
                }
                if s.strike {
                    let _ = layout.SetStrikethrough(true, range);
                }
                if s.mono {
                    let _ = layout.SetFontFamilyName(w!("Cascadia Mono"), range);
                }
            }
            layout.GetMetrics(&mut m).ok()?;
        }
        Some(Para { layout, at, spans, h: m.height, rtl })
    }
}

impl Para {
    fn utf16(&self, at: usize) -> u32 {
        self.at[at.min(self.at.len() - 1)]
    }
    pub(crate) fn range(&self, from: usize, to: usize) -> DWRITE_TEXT_RANGE {
        DWRITE_TEXT_RANGE { startPosition: self.utf16(from), length: self.utf16(to) - self.utf16(from) }
    }
    /// Where the caret stands before the character `at`.
    pub fn caret(&self, at: usize) -> Rect {
        let (mut x, mut y) = (0.0, 0.0);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        unsafe {
            let _ = self.layout.HitTestTextPosition(self.utf16(at), false, &mut x, &mut y, &mut m);
        }
        rect(x, y, 1.6, m.height)
    }
    /// Which character a point is before.
    pub fn hit(&self, x: f32, y: f32) -> usize {
        let (mut trail, mut inside) = (Default::default(), Default::default());
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        if unsafe { self.layout.HitTestPoint(x, y, &mut trail, &mut inside, &mut m) }.is_err() {
            return 0;
        }
        let u = m.textPosition + if trail.as_bool() { m.length } else { 0 };
        self.at.iter().position(|&a| a >= u).unwrap_or(self.at.len() - 1)
    }
    /// The boxes around the characters `from..to`: one for every line, and more where the direction turns.
    pub fn boxes(&self, from: usize, to: usize) -> Vec<Rect> {
        let r = self.range(from, to);
        if r.length == 0 {
            return vec![];
        }
        let mut all = vec![DWRITE_HIT_TEST_METRICS::default(); 32];
        let mut n = 0;
        if unsafe { self.layout.HitTestTextRange(r.startPosition, r.length, 0.0, 0.0, Some(&mut all), &mut n) }.is_err() {
            return vec![];
        }
        all.iter().take(n as usize).map(|m| rect(m.left, m.top, m.width, m.height)).collect()
    }
}
