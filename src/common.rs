//! Shared sentinels, font-family matching, and Devanāgarī visual-to-logical helpers.

use std::collections::HashMap;

pub const SENTINEL_I: char = '\u{e010}';
pub const SENTINEL_I_ANUSVARA: char = '\u{e011}';
pub const SENTINEL_I_REPHA: char = '\u{e012}';
pub const SENTINEL_I_REPHA_ANUSVARA: char = '\u{e013}';
pub const SENTINEL_REPHA: char = '\u{e014}';
pub const SENTINEL_REPHA_ANUSVARA: char = '\u{e015}';
pub const SENTINEL_DOLLAR_STEM: char = '\u{e016}';
pub const SENTINEL_OT_REPH: char = '\u{e000}';
pub const SENTINEL_OT_VATTU: char = '\u{e001}';
pub const SENTINEL_TAM_E: char = '\u{e101}';
pub const SENTINEL_TAM_EE: char = '\u{e102}';
pub const SENTINEL_TAM_AI: char = '\u{e103}';

#[inline]
pub fn is_dev_cons(c: char) -> bool {
    matches!(c, '\u{0915}'..='\u{0939}' | '\u{0958}'..='\u{095f}')
}

#[inline]
pub fn is_dev_matra(c: char) -> bool {
    matches!(c, '\u{093e}'..='\u{094c}' | '\u{0962}' | '\u{0963}')
}

#[inline]
pub fn is_wide_reph_tail(c: char) -> bool {
    matches!(
        c,
        'ा' | 'ि' | 'ी' | 'ु' | 'ू' | 'ृ' | 'ॄ' | 'ॅ' | 'े' | 'ै' | 'ो' | 'ौ' | 'ं' | 'ँ' | 'ः'
            | '़' | '्'
    )
}

/// Match `(?:DEV_CONS \u094d)* DEV_CONS` starting at `chars[i]`; returns end index.
pub fn match_dev_cluster(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if j >= chars.len() || !is_dev_cons(chars[j]) {
        return None;
    }
    j += 1;
    while j + 1 < chars.len() && chars[j] == '\u{094d}' && is_dev_cons(chars[j + 1]) {
        j += 2;
    }
    Some(j)
}

pub fn matches_font_family(font_name: &str, families: &[&str], exclude: &[&str]) -> bool {
    if font_name.is_empty() {
        return false;
    }
    let stripped = if font_name.len() > 7
        && font_name.as_bytes()[6] == b'+'
        && font_name.as_bytes()[..6].iter().all(|b| b.is_ascii_uppercase())
    {
        &font_name[7..]
    } else {
        font_name
    };
    let low = stripped.to_lowercase();
    if !exclude.is_empty() && exclude.iter().any(|ex| low.contains(ex)) {
        return false;
    }
    families.iter().any(|tok| low.contains(tok))
}

pub fn apply_ordered_replacements(text: &str, replacements: &[(&str, &str)]) -> String {
    let mut s = text.to_string();
    for &(src, dst) in replacements {
        if !src.is_empty() && s.contains(src) {
            s = s.replace(src, dst);
        }
    }
    s
}

pub fn translate_chars(text: &str, map: &[(char, &str)]) -> String {
    let lut: HashMap<char, &str> = map.iter().copied().collect();
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if let Some(&rep) = lut.get(&c) {
            out.push_str(rep);
        } else {
            out.push(c);
        }
    }
    out
}

pub fn to_devanagari_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32('०' as u32 + (c as u32 - '0' as u32)).unwrap(),
            _ => c,
        })
        .collect()
}

pub fn compose_devanagari_vowels(text: &str) -> String {
    text.replace("अाे", "ओ")
        .replace("अाै", "औ")
        .replace("अा", "आ")
        .replace("अो", "ओ")
        .replace("अौ", "औ")
        .replace("एे", "ऐ")
        .replace("ाे", "ो")
        .replace("ाै", "ौ")
}

fn reorder_single_sentinel(text: &str, sentinel: char, prefix: &str, suffix: &str) -> String {
    if !text.contains(sentinel) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == sentinel {
            if let Some(end) = match_dev_cluster(&chars, i + 1) {
                out.push_str(prefix);
                out.extend(&chars[i + 1..end]);
                out.push_str(suffix);
                i = end;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn reorder_devanagari_short_i(text: &str) -> String {
    let mut s = reorder_single_sentinel(text, SENTINEL_I, "", "ि");
    s = reorder_single_sentinel(&s, SENTINEL_I_ANUSVARA, "", "िं");
    s = reorder_single_sentinel(&s, SENTINEL_I_REPHA, "र्", "ि");
    reorder_single_sentinel(&s, SENTINEL_I_REPHA_ANUSVARA, "र्", "िं")
}

fn reorder_repha_sentinel(text: &str, sentinel: char, suffix: &str, wide_matras: bool) -> String {
    if !text.contains(sentinel) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if let Some(cend) = match_dev_cluster(&chars, i) {
            let mut end = cend;
            if wide_matras {
                while end < chars.len() && is_wide_reph_tail(chars[end]) {
                    end += 1;
                }
            } else if end < chars.len() && chars[end] == '\u{094d}' {
                end += 1;
            } else {
                while end < chars.len() && is_dev_matra(chars[end]) {
                    end += 1;
                }
            }
            if end < chars.len() && chars[end] == sentinel {
                out.push_str("र्");
                out.extend(&chars[i..end]);
                out.push_str(suffix);
                i = end + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn reorder_devanagari_repha(text: &str, wide_matras: bool) -> String {
    let s = reorder_repha_sentinel(text, SENTINEL_REPHA, "", wide_matras);
    reorder_repha_sentinel(&s, SENTINEL_REPHA_ANUSVARA, "ं", wide_matras)
}

pub fn cleanup_devanagari_sentinels(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            SENTINEL_I | SENTINEL_I_REPHA => out.push('ि'),
            SENTINEL_I_ANUSVARA | SENTINEL_I_REPHA_ANUSVARA => out.push_str("िं"),
            SENTINEL_REPHA => out.push_str("र्"),
            SENTINEL_REPHA_ANUSVARA => out.push_str("र्ं"),
            SENTINEL_DOLLAR_STEM => {}
            _ => out.push(c),
        }
    }
    out
}

/// Strip variant suffixes like `.ss01` or `._` (from PDF `/Differences` such as `/G46._` or `/uni0938.alt`).
pub fn strip_glyph_variant_suffix(glyph_name: &str) -> &str {
    glyph_name.split('.').next().unwrap_or(glyph_name)
}

/// Parse `/g<digits>` or `/G<digits>` glyph-ID names (including `/g3` or `/G46._`).
pub fn parse_glyph_id_name(glyph_name: &str) -> Option<u16> {
    let base = strip_glyph_variant_suffix(glyph_name.trim_start_matches('/'));
    let rest = base.strip_prefix('g').or_else(|| base.strip_prefix('G'))?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<u16>().ok()
}

/// Decode Adobe Unicode glyph names (`uniXXXX...` or `uXXXX...`, stripping any `.variant` suffix),
/// mapping Devanāgarī `र्` / `र्ं` forms to OpenType reph sentinels (`\u{e000}`).
pub fn decode_adobe_uni_glyph_name(glyph_name: &str) -> Option<String> {
    let base = strip_glyph_variant_suffix(glyph_name.trim_start_matches('/'));
    let mut chars = String::new();
    if let Some(hex_part) = base.strip_prefix("uni") {
        if hex_part.is_empty() || hex_part.len() % 4 != 0 || !hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        for i in (0..hex_part.len()).step_by(4) {
            let cp = u32::from_str_radix(&hex_part[i..i + 4], 16).ok()?;
            chars.push(char::from_u32(cp)?);
        }
    } else if let Some(hex_part) = base.strip_prefix('u') {
        if !(4..=6).contains(&hex_part.len()) || !hex_part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let cp = u32::from_str_radix(hex_part, 16).ok()?;
        chars.push(char::from_u32(cp)?);
    } else {
        return None;
    }

    if chars == "र्" {
        return Some(SENTINEL_OT_REPH.to_string());
    }
    if chars == "र्ं" {
        return Some(format!("{SENTINEL_OT_REPH}ं"));
    }
    if chars.chars().count() >= 3 && chars.ends_with("र्") {
        let first = chars.chars().next()?;
        if matches!(first, '\u{093e}'..='\u{0940}' | '\u{0947}' | '\u{0948}' | '\u{094b}' | '\u{094c}') {
            let stem = chars.strip_suffix("र्").unwrap_or(&chars);
            return Some(format!("{stem}{SENTINEL_OT_REPH}"));
        }
    }
    Some(chars)
}

/// Dispatch legacy-font text to the matching decoder in this crate.
/// Returns `None` when `font_name` is not a recognized legacy font family.
pub fn decode_known_font_text(font_name: &str, text: &str, flags: i32) -> Option<String> {
    if text.is_empty() {
        return Some(String::new());
    }
    let fam_low = font_name.to_lowercase();

    if matches_font_family(font_name, crate::KRUTIDEV_FONT_FAMILIES, &[]) {
        return Some(crate::kru2uni(text));
    }
    if matches_font_family(font_name, crate::DV_TT_FONT_FAMILIES, &["advtt"]) {
        return Some(crate::decode_dv_tt(text, fam_low.contains("vedic")));
    }
    if matches_font_family(font_name, crate::SD_TT_FONT_FAMILIES, &[]) {
        let st = text.trim();
        let st_len = st.chars().count();
        let all_sd = st.chars().all(|ch| {
            let cs = ch.to_string();
            crate::SD_TT_CHAR_MAP.iter().any(|&(k, _)| k == cs)
        });
        let is_short_supplement = st_len <= 2 && (fam_low.contains("normal") || all_sd);
        return Some(crate::decode_sd_tt(text, !is_short_supplement));
    }
    if matches_font_family(font_name, crate::SHREE_DEV7_FONT_FAMILIES, &[]) {
        return Some(crate::decode_shree_dev7(text, false));
    }
    if matches_font_family(font_name, crate::SANSKRIT98_FONT_FAMILIES, &[]) {
        return Some(crate::decode_sanskrit99(text, true, true));
    }
    if matches_font_family(font_name, crate::SANSKRIT99_FONT_FAMILIES, &[]) {
        return Some(crate::decode_sanskrit99(text, false, true));
    }
    if matches_font_family(font_name, crate::APS_DV_FONT_FAMILIES, &[]) {
        return Some(crate::decode_aps_dv(text, false));
    }
    if matches_font_family(font_name, crate::WALKMAN_CHANAKYA_FONT_FAMILIES, &[]) {
        return Some(crate::decode_walkman_chanakya(text, false));
    }
    if matches_font_family(font_name, crate::ANU_TELUGU_FONT_FAMILIES, &[]) {
        return Some(crate::decode_anu_telugu(text));
    }
    if matches_font_family(
        font_name,
        crate::CHANAKYA_FONT_FAMILIES,
        &["walkman", "bbtuni", "dv-", "dv1-", "neonatraj"],
    ) {
        return Some(crate::decode_chanakya(text, false));
    }
    if matches_font_family(font_name, crate::BALARAM_FONT_FAMILIES, &[]) {
        return Some(crate::decode_balaram_iast(text));
    }
    if matches_font_family(font_name, crate::URWPALLADIOSKT_FONT_FAMILIES, &[]) {
        return Some(crate::decode_urwpalladioskt(text));
    }
    if matches_font_family(font_name, crate::SHUSHA_FONT_FAMILIES, &[]) {
        return Some(crate::decode_shusha(text, false));
    }
    if matches_font_family(font_name, crate::ADHAWIN_FONT_FAMILIES, &[]) {
        return Some(crate::decode_adhawin_tamil(text));
    }
    if matches_font_family(font_name, crate::TM_TT_FONT_FAMILIES, &[]) {
        return Some(crate::decode_tm_tt_tamil(text));
    }
    if matches_font_family(font_name, crate::BAMINI_FONT_FAMILIES, &[]) {
        return Some(crate::decode_bamini_tamil(text, fam_low.contains("divya")));
    }
    if matches_font_family(font_name, crate::VANAVIL_FONT_FAMILIES, &[]) {
        return Some(crate::decode_vanavil_tamil(text));
    }
    if matches_font_family(font_name, crate::SUNTOMMY_FONT_FAMILIES, &[]) {
        return Some(crate::decode_suntommy_tamil(text));
    }
    if matches_font_family(font_name, crate::SHREE_TAM_FONT_FAMILIES, &[]) {
        return Some(crate::decode_shree_tam_tamil(text));
    }
    if matches_font_family(font_name, crate::MYLAI_SRI_FONT_FAMILIES, &[]) {
        return Some(crate::decode_mylai_sri_tamil(text));
    }
    if matches_font_family(font_name, crate::INAI_FONT_FAMILIES, &[]) {
        return Some(crate::decode_inai_tamil(text, (flags & 4) != 0, true));
    }
    if matches_font_family(font_name, crate::TAM_FONT_FAMILIES, &[]) {
        return Some(crate::decode_tam_tamil(text));
    }

    let low_font = crate::strip_subset_prefix(font_name).to_lowercase().replace(' ', "");
    if low_font.contains("arialunicode") {
        let has_deva_gid = text.chars().any(|c| {
            let cs = c.to_string();
            crate::ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP.iter().any(|&(k, _)| k == cs)
        });
        if has_deva_gid {
            return Some(crate::decode_arial_unicode_devanagari(text));
        }
        let has_tamil = text.chars().any(|c| {
            ('\u{0b80}'..='\u{0bff}').contains(&c) || {
                let cs = c.to_string();
                crate::ARIAL_UNICODE_TAMIL_GLYPH_MAP.iter().any(|&(k, _)| k == cs)
            }
        });
        if has_tamil {
            return Some(crate::decode_arial_unicode_tamil(text));
        }
    }
    if low_font.contains("latha") {
        let has_tamil = text.chars().any(|c| {
            ('\u{0b80}'..='\u{0bff}').contains(&c) || {
                let cs = c.to_string();
                crate::LATHA_PDF_LIGATURE_MAP.iter().any(|&(k, _)| k == cs)
            }
        });
        if has_tamil {
            return Some(crate::decode_latha_pdf_tamil(text));
        }
    }
    None
}
