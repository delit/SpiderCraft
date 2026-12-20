//! Estimated rendered width of titles and descriptions.
//!
//! Advance widths are the published Helvetica metrics (1/1000 em), which Arial and other
//! metric-compatible fonts share. Search engines change fonts and limits, so treat every
//! result as an estimate.

pub const TITLE_FONT_PX: f64 = 20.0;
pub const DESCRIPTION_FONT_PX: f64 = 14.0;

/// Widths for U+0020 to U+007E.
const ASCII: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278,
    278, // space to /
    556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, // 0 to ?
    1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, // @ to O
    667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, // P to _
    333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, // ` to o
    556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584, // p to ~
];

fn advance(c: char) -> u16 {
    match c {
        ' '..='~' => ASCII[c as usize - 0x20],
        '\u{a0}' | '·' => 278,
        'À'..='Å' | 'È'..='Ë' | 'Ý' | 'Š' => 667,
        'Æ' | '—' | '…' | '™' => 1000,
        'Ç' | 'Ñ' | 'Ù'..='Ü' | 'Ð' => 722,
        'Ì'..='Ï' | 'ì'..='ï' => 278,
        'Ò'..='Ö' | 'Ø' => 778,
        'ß' | 'ø' => 611,
        'à'..='å' | 'è'..='ë' | 'ñ' | 'ò'..='ö' | 'ù'..='ü' | 'ð' | '–' | '€' | '«' | '»' => {
            556
        }
        'æ' => 889,
        'ç' | 'ý' | 'ÿ' | 'š' | 'ž' => 500,
        '‘' | '’' => 222,
        '“' | '”' => 333,
        '•' => 350,
        '©' | '®' => 737,
        // Combining marks and joiners take no space of their own.
        '\u{300}'..='\u{36f}' | '\u{200b}'..='\u{200d}' | '\u{fe0f}' => 0,
        // East Asian scripts and emoji are about one em wide.
        '\u{1100}'..='\u{115f}'
        | '\u{2e80}'..='\u{a4cf}'
        | '\u{ac00}'..='\u{d7a3}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ff60}'
        | '\u{1f000}'..='\u{1faff}' => 1000,
        _ => 600,
    }
}

/// Estimated width in pixels of `text` at `font_px`.
pub fn text_width_px(text: &str, font_px: f64) -> u32 {
    let units: u64 = text.chars().map(|c| u64::from(advance(c))).sum();
    (units as f64 * font_px / 1000.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_follow_the_font_table() {
        // H 722 + e 556 + l 222 + l 222 + o 556 = 2278, so 45.56 px at 20 px.
        assert_eq!(text_width_px("Hello", 20.0), 46);
        assert_eq!(text_width_px("", 20.0), 0);
        assert!(text_width_px("WWWW", 20.0) > 3 * text_width_px("iiii", 20.0));
        // Swedish letters have their base letter's width.
        assert_eq!(text_width_px("åäö", 20.0), text_width_px("aao", 20.0));
        // Spot checks that the table isn't shifted.
        for (c, w) in [('~', 584), ('A', 667), ('a', 556), ('m', 833), ('0', 556)] {
            assert_eq!(advance(c), w, "{c}");
        }
    }
}
