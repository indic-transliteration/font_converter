//! Multi-font RTF-to-Unicode converter, compatible with `xpdf-rtf` (`pdftortf`).

use std::collections::HashMap;

use crate::common::decode_known_font_text;
use crate::opentype_devanagari::{decode_devanagari_visual, strip_subset_prefix};

/// Default offset added by `pdftortf -glyphids` for 8-bit `Tj`/`TJ` string codes (`0x4000`).
pub const TJ_STRING_CHAR_VAL_OFFSET: u32 = 0x4000;
/// Default offset added by `pdftortf` for `/Differences` Indic `uniXXXX` codepoints (`0x7000` -> `0x0900..=0x0D7F`).
pub const FONT_ENC_DIFF_TRUE_UNI_OFFSET: u32 = 0x7000;

#[derive(Debug, Clone)]
pub struct RtfDecodeOptions {
    /// Unshift `0x4000..0x4100` codes emitted by `pdftortf -glyphids` back to `0x00..0xFF`.
    pub unshift_tj_offset: bool,
    /// Unshift `0x7000..=0x747F` codes emitted by `pdftortf` back to `0x0900..=0x0D7F`.
    pub unshift_font_enc_diff_offset: bool,
    /// String emitted for `\page` breaks (defaults to `"\n\n"`).
    pub page_break: String,
}

impl Default for RtfDecodeOptions {
    fn default() -> Self {
        Self {
            unshift_tj_offset: true,
            unshift_font_enc_diff_offset: true,
            page_break: "\n\n".to_string(),
        }
    }
}

fn decode_cp1252_byte(b: u8) -> char {
    match b {
        0x80 => '€',
        0x82 => '‚',
        0x83 => 'ƒ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => 'ˆ',
        0x89 => '‰',
        0x8A => 'Š',
        0x8B => '‹',
        0x8C => 'Œ',
        0x8E => 'Ž',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9A => 'š',
        0x9B => '›',
        0x9C => 'œ',
        0x9E => 'ž',
        0x9F => 'Ÿ',
        _ => char::from(b),
    }
}

fn parse_fonttbl(rtf: &str) -> HashMap<i32, String> {
    let mut table = HashMap::new();
    let Some(start) = rtf.find("{\\fonttbl") else {
        return table;
    };
    let bytes = rtf.as_bytes();
    let mut depth = 0i32;
    let mut end = rtf.len();
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = i + 1;
                    break;
                }
            }
            b'\\' if i + 1 < bytes.len() => i += 1,
            _ => {}
        }
        i += 1;
    }
    let section = &rtf[start..end];
    // Scan each `{\f<id> ... <FontName>;}` entry (or inline `\f<id> ... <FontName>;`).
    let mut pos = 0usize;
    while let Some(rel) = section[pos..].find("\\f") {
        let mut p = pos + rel + 2;
        let num_start = p;
        while p < section.len() && section.as_bytes()[p].is_ascii_digit() {
            p += 1;
        }
        if p == num_start {
            pos = p;
            continue;
        }
        let Ok(fid) = section[num_start..p].parse::<i32>() else {
            pos = p;
            continue;
        };
        let Some(semi_rel) = section[p..].find(';') else {
            pos = p;
            continue;
        };
        let entry = &section[p..p + semi_rel];
        // Font name is everything after the last RTF control word (`\foo123 `).
        let mut name_start = 0usize;
        let eb = entry.as_bytes();
        let mut k = 0usize;
        while k < eb.len() {
            if eb[k] == b'\\' {
                k += 1;
                while k < eb.len() && eb[k].is_ascii_alphabetic() {
                    k += 1;
                }
                if k < eb.len() && eb[k] == b'-' {
                    k += 1;
                }
                while k < eb.len() && eb[k].is_ascii_digit() {
                    k += 1;
                }
                if k < eb.len() && eb[k] == b' ' {
                    k += 1;
                }
                name_start = k;
            } else if eb[k] == b'{' || eb[k] == b'}' {
                k += 1;
                name_start = k;
            } else {
                k += 1;
            }
        }
        let fname = strip_subset_prefix(entry[name_start..].trim()).to_string();
        if !fname.is_empty() {
            table.insert(fid, fname);
        }
        pos = p + semi_rel + 1;
    }
    table
}

fn unshift_rtf_code(raw: i32, opts: &RtfDecodeOptions) -> u32 {
    let u = if raw < 0 {
        (raw + 65536) as u32
    } else {
        raw as u32
    };
    if opts.unshift_font_enc_diff_offset
        && (FONT_ENC_DIFF_TRUE_UNI_OFFSET..=(FONT_ENC_DIFF_TRUE_UNI_OFFSET + 0x47F)).contains(&u)
    {
        return u - FONT_ENC_DIFF_TRUE_UNI_OFFSET + 0x0900;
    }
    if opts.unshift_tj_offset
        && (TJ_STRING_CHAR_VAL_OFFSET..(TJ_STRING_CHAR_VAL_OFFSET + 0x100)).contains(&u)
    {
        return u - TJ_STRING_CHAR_VAL_OFFSET;
    }
    u
}

fn convert_font_run(font_name: &str, raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if let Some(conv) = decode_known_font_text(font_name, raw, 0) {
        return conv;
    }
    if raw
        .chars()
        .any(|c| ('\u{E000}'..='\u{F8FF}').contains(&c) || ('\u{0900}'..='\u{097F}').contains(&c))
    {
        return decode_devanagari_visual(raw, None);
    }
    raw.to_string()
}

/// Decode a multi-font RTF document (such as `xpdf-rtf` / `pdftortf` output) into Unicode text,
/// dispatching each font run through `font_converter`'s matching legacy or OpenType decoder.
pub fn decode_rtf(rtf: &str, opts: &RtfDecodeOptions) -> String {
    let fonttbl = parse_fonttbl(rtf);
    #[derive(Clone)]
    struct State {
        font_id: i32,
        uc: usize,
        skip: bool,
    }
    let mut stack = vec![State {
        font_id: 0,
        uc: 1,
        skip: false,
    }];

    let mut out = String::new();
    let mut cur_run = String::new();
    let mut cur_run_font = 0i32;

    let flush_run = |out: &mut String, cur_run: &mut String, fid: i32| {
        if cur_run.is_empty() {
            return;
        }
        let fname = fonttbl.get(&fid).map(String::as_str).unwrap_or("");
        out.push_str(&convert_font_run(fname, cur_run));
        cur_run.clear();
    };

    let bytes = rtf.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'{' => {
                let top = stack.last().cloned().unwrap();
                stack.push(top);
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    let prev_fid = stack.last().unwrap().font_id;
                    stack.pop();
                    let next_fid = stack.last().unwrap().font_id;
                    if prev_fid != next_fid {
                        flush_run(&mut out, &mut cur_run, cur_run_font);
                        cur_run_font = next_fid;
                    }
                }
                i += 1;
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                match next {
                    b'\\' | b'{' | b'}' => {
                        if !stack.last().unwrap().skip {
                            if cur_run_font != stack.last().unwrap().font_id {
                                flush_run(&mut out, &mut cur_run, cur_run_font);
                                cur_run_font = stack.last().unwrap().font_id;
                            }
                            cur_run.push(next as char);
                        }
                        i += 1;
                    }
                    b'*' => {
                        stack.last_mut().unwrap().skip = true;
                        i += 1;
                    }
                    b'~' => {
                        if !stack.last().unwrap().skip {
                            cur_run.push('\u{00A0}');
                        }
                        i += 1;
                    }
                    b'\'' => {
                        i += 1;
                        if i + 2 <= bytes.len() {
                            if let Ok(hex_b) = u8::from_str_radix(&rtf[i..i + 2], 16) {
                                if !stack.last().unwrap().skip {
                                    if cur_run_font != stack.last().unwrap().font_id {
                                        flush_run(&mut out, &mut cur_run, cur_run_font);
                                        cur_run_font = stack.last().unwrap().font_id;
                                    }
                                    cur_run.push(decode_cp1252_byte(hex_b));
                                }
                            }
                            i += 2;
                        }
                    }
                    b'\r' | b'\n' => {
                        flush_run(&mut out, &mut cur_run, cur_run_font);
                        out.push('\n');
                        i += 1;
                    }
                    _ if next.is_ascii_alphabetic() => {
                        let w_start = i;
                        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = &rtf[w_start..i];
                        let mut param: Option<i32> = None;
                        if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                            let p_start = i;
                            if bytes[i] == b'-' {
                                i += 1;
                            }
                            while i < bytes.len() && bytes[i].is_ascii_digit() {
                                i += 1;
                            }
                            param = rtf[p_start..i].parse::<i32>().ok();
                        }
                        if i < bytes.len() && bytes[i] == b' ' {
                            i += 1;
                        }

                        if matches!(
                            word,
                            "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object" | "header" | "footer"
                        ) {
                            stack.last_mut().unwrap().skip = true;
                            continue;
                        }
                        if stack.last().unwrap().skip {
                            continue;
                        }
                        match word {
                            "f" => {
                                if let Some(fid) = param {
                                    if fid != cur_run_font {
                                        flush_run(&mut out, &mut cur_run, cur_run_font);
                                        cur_run_font = fid;
                                    }
                                    stack.last_mut().unwrap().font_id = fid;
                                }
                            }
                            "uc" => {
                                if let Some(u) = param {
                                    stack.last_mut().unwrap().uc = u.max(0) as usize;
                                }
                            }
                            "u" => {
                                if let Some(raw_u) = param {
                                    let cp = unshift_rtf_code(raw_u, opts);
                                    if cur_run_font != stack.last().unwrap().font_id {
                                        flush_run(&mut out, &mut cur_run, cur_run_font);
                                        cur_run_font = stack.last().unwrap().font_id;
                                    }
                                    if cp == 0x20 {
                                        cur_run.push(' ');
                                    } else if cp <= 0xFF && (0x80..=0x9F).contains(&cp) {
                                        cur_run.push(decode_cp1252_byte(cp as u8));
                                    } else if let Some(ch) = char::from_u32(cp) {
                                        cur_run.push(ch);
                                    }
                                    let mut skip_left = stack.last().unwrap().uc;
                                    while skip_left > 0 && i < bytes.len() {
                                        let cb = bytes[i];
                                        if cb == b'\\' || cb == b'{' || cb == b'}' {
                                            break;
                                        }
                                        // Advance one UTF-8 char
                                        let ch_len = rtf[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                                        i += ch_len;
                                        skip_left -= 1;
                                    }
                                }
                            }
                            "par" | "line" => {
                                flush_run(&mut out, &mut cur_run, cur_run_font);
                                out.push('\n');
                            }
                            "page" => {
                                flush_run(&mut out, &mut cur_run, cur_run_font);
                                out.push_str(&opts.page_break);
                            }
                            "tab" => {
                                cur_run.push('\t');
                            }
                            _ => {}
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            _ => {
                let ch_len = rtf[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
                if !stack.last().unwrap().skip {
                    if cur_run_font != stack.last().unwrap().font_id {
                        flush_run(&mut out, &mut cur_run, cur_run_font);
                        cur_run_font = stack.last().unwrap().font_id;
                    }
                    cur_run.push_str(&rtf[i..i + ch_len]);
                }
                i += ch_len;
            }
        }
    }
    flush_run(&mut out, &mut cur_run, cur_run_font);
    out
}
