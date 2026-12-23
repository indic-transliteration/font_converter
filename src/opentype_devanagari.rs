//! OpenType Devanāgarī visual-order reordering & font lookup helpers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::common::{is_dev_cons, is_dev_matra, match_dev_cluster, SENTINEL_OT_REPH, SENTINEL_OT_VATTU};
use crate::tables;

pub const ARIAL_UNICODE_DEVANAGARI_GLYPH_MAP: &[(&str, &str)] = tables::ARIAL_DEV_GLYPH_MAP;

pub fn strip_subset_prefix(font_name: &str) -> &str {
    if let Some((prefix, rest)) = font_name.split_once('+') {
        if prefix.chars().count() == 6 && prefix.chars().all(|c| c.is_alphabetic()) {
            return rest;
        }
    }
    font_name
}

pub fn normalize_font_family(font_name: &str) -> String {
    let mut base = strip_subset_prefix(font_name);
    for sep in [',', '-', '_'] {
        if let Some((head, tail)) = base.split_once(sep) {
            let low = tail.to_lowercase();
            if ["bold", "italic", "regular", "oblique", "mt", "ps"]
                .iter()
                .any(|s| low.contains(s))
            {
                base = head;
            }
        }
    }
    base.trim().to_string()
}

pub fn find_system_font(font_name: &str, extra_dirs: &[&str]) -> Option<String> {
    let norm: String = normalize_font_family(font_name)
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if norm.is_empty() {
        return None;
    }
    let mut dirs: Vec<PathBuf> = extra_dirs
        .iter()
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .collect();
    for d in ["/usr/share/fonts", "/usr/local/share/fonts"] {
        let p = PathBuf::from(d);
        if p.is_dir() {
            dirs.push(p);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        for sub in [".local/share/fonts", ".fonts"] {
            let p = Path::new(&home).join(sub);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    let mut partial: Option<String> = None;
    fn walk(
        dir: &Path,
        target: &str,
        exact: &mut Option<String>,
        partial: &mut Option<String>,
    ) {
        if exact.is_some() {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, target, exact, partial);
                if exact.is_some() {
                    return;
                }
            } else if let Some(fname) = path.file_name().and_then(|s| s.to_str()) {
                let low = fname.to_lowercase();
                if !(low.ends_with(".ttf") || low.ends_with(".otf")) {
                    continue;
                }
                let stem: String = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect();
                if stem == target {
                    *exact = Some(path.to_string_lossy().into_owned());
                    return;
                }
                if stem.contains(target) && partial.is_none() {
                    *partial = Some(path.to_string_lossy().into_owned());
                }
            }
        }
    }
    let mut exact = None;
    for d in dirs {
        walk(&d, &norm, &mut exact, &mut partial);
        if exact.is_some() {
            break;
        }
    }
    exact.or(partial)
}

/// Match `(?:DEVA_CONS \u094d)* DEVA_CONS` where `DEVA_CONS = [\u0915-\u0939\u0958-\u095f]\u093c?`.
fn match_ot_cluster(chars: &[char], i: usize) -> Option<usize> {
    let step_cons = |pos: usize| -> Option<usize> {
        if pos >= chars.len() || !is_dev_cons(chars[pos]) {
            return None;
        }
        Some(if chars.get(pos + 1) == Some(&'\u{093c}') {
            pos + 2
        } else {
            pos + 1
        })
    };
    let mut j = step_cons(i)?;
    while j < chars.len() && chars[j] == '\u{094d}' {
        if let Some(next_end) = step_cons(j + 1) {
            j = next_end;
        } else {
            break;
        }
    }
    Some(j)
}

pub fn decode_devanagari_visual(text: &str, pua_map: Option<&HashMap<char, String>>) -> String {
    let mut s: String = if let Some(map) = pua_map {
        text.chars()
            .map(|c| map.get(&c).map(String::as_str).map(str::to_string).unwrap_or_else(|| c.to_string()))
            .collect()
    } else {
        text.to_string()
    };
    if s.contains(SENTINEL_OT_VATTU) {
        s = s.replace(SENTINEL_OT_VATTU, "\u{094d}र");
    }

    // Reorder pre-base `\u093f (?P<reph>OT_REPH)? (?P<mark>[\u0901\u0902])? (?P<cluster>...)`
    if s.contains('\u{093f}') {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if cs[i] == '\u{093f}' {
                let mut k = i + 1;
                let has_reph = if k < cs.len() && cs[k] == SENTINEL_OT_REPH {
                    k += 1;
                    true
                } else {
                    false
                };
                let mark = if k < cs.len() && matches!(cs[k], '\u{0901}' | '\u{0902}') {
                    let m = Some(cs[k]);
                    k += 1;
                    m
                } else {
                    None
                };
                if let Some(cend) = match_ot_cluster(&cs, k) {
                    if has_reph {
                        out.push_str("र\u{094d}");
                    }
                    out.extend(&cs[k..cend]);
                    out.push('\u{093f}');
                    if let Some(m) = mark {
                        out.push(m);
                    }
                    i = cend;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    // Reorder `(DEVA_CLUSTER (?:\u094d|DEVA_MATRAS*)) OT_REPH`
    if s.contains(SENTINEL_OT_REPH) {
        let cs: Vec<char> = s.chars().collect();
        let mut out = String::with_capacity(s.len());
        let mut i = 0;
        while i < cs.len() {
            if let Some(cend) = match_ot_cluster(&cs, i) {
                let mut end = cend;
                if end < cs.len() && cs[end] == '\u{094d}' {
                    end += 1;
                } else {
                    while end < cs.len() && is_dev_matra(cs[end]) {
                        end += 1;
                    }
                }
                if end < cs.len() && cs[end] == SENTINEL_OT_REPH {
                    out.push_str("र\u{094d}");
                    out.extend(&cs[i..end]);
                    i = end + 1;
                    continue;
                }
            }
            out.push(cs[i]);
            i += 1;
        }
        s = out;
    }

    let _ = match_dev_cluster;
    s
}

pub fn decode_arial_unicode_devanagari(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let map: HashMap<char, String> = tables::ARIAL_DEV_GLYPH_MAP_CHARS
        .iter()
        .map(|&(k, v)| (k, v.to_string()))
        .collect();
    decode_devanagari_visual(text, Some(&map))
}

struct OutlineSigBuilder {
    parts: Vec<String>,
}

impl ttf_parser::OutlineBuilder for OutlineSigBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.parts.push(format!("M{}:{}", x.round() as i32, y.round() as i32));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.parts.push(format!("L{}:{}", x.round() as i32, y.round() as i32));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.parts.push(format!(
            "Q{}:{}:{}:{}",
            x1.round() as i32,
            y1.round() as i32,
            x.round() as i32,
            y.round() as i32
        ));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.parts.push(format!(
            "C{}:{}:{}:{}:{}:{}",
            x1.round() as i32,
            y1.round() as i32,
            x2.round() as i32,
            y2.round() as i32,
            x.round() as i32,
            y.round() as i32
        ));
    }
    fn close(&mut self) {
        self.parts.push("Z".to_string());
    }
}

/// Deterministic flattened vector-outline signature for a TrueType/OpenType glyph.
pub fn glyph_outline_signature(
    face: &ttf_parser::Face<'_>,
    gid: ttf_parser::GlyphId,
) -> Option<String> {
    let mut b = OutlineSigBuilder { parts: Vec::new() };
    face.outline_glyph(gid, &mut b)?;
    if b.parts.is_empty() {
        None
    } else {
        Some(b.parts.join(";"))
    }
}

fn coverage_glyphs(cov: ttf_parser::opentype_layout::Coverage<'_>) -> Vec<ttf_parser::GlyphId> {
    use ttf_parser::opentype_layout::Coverage;
    match cov {
        Coverage::Format1 { glyphs } => glyphs.into_iter().collect(),
        Coverage::Format2 { records } => {
            let mut out = Vec::new();
            for rec in records {
                for id in rec.start.0..=rec.end.0 {
                    out.push(ttf_parser::GlyphId(id));
                }
            }
            out
        }
    }
}

fn class_def_to_glyphs(
    cd: ttf_parser::opentype_layout::ClassDefinition<'_>,
    num_glyphs: u16,
) -> HashMap<u16, Vec<ttf_parser::GlyphId>> {
    let mut map: HashMap<u16, Vec<ttf_parser::GlyphId>> = HashMap::new();
    for id in 0..num_glyphs {
        let gid = ttf_parser::GlyphId(id);
        let cls = cd.get(gid);
        if cls != 0 {
            map.entry(cls).or_default().push(gid);
        }
    }
    map
}

fn record_absorbed_pair(
    lookups: ttf_parser::LazyArray16<'_, ttf_parser::opentype_layout::SequenceLookupRecord>,
    seq_glyphs: &[Vec<ttf_parser::GlyphId>],
    delete_lookups: &HashMap<u16, std::collections::HashSet<u16>>,
    absorbed: &mut HashMap<u16, u16>,
) {
    if lookups.len() < 2 {
        return;
    }
    let mut del_marks: Vec<(u16, u16)> = Vec::new();
    let mut sub_lookups: Vec<(u16, u16)> = Vec::new();
    for rec in lookups {
        let li = rec.lookup_list_index;
        let pos = rec.sequence_index;
        if let Some(del_set) = delete_lookups.get(&li) {
            if let Some(candidates) = seq_glyphs.get(pos as usize) {
                let matched: Vec<u16> = candidates
                    .iter()
                    .map(|g| g.0)
                    .filter(|g| del_set.contains(g))
                    .collect();
                if matched.len() == 1 {
                    del_marks.push((pos, matched[0]));
                }
            }
        } else {
            sub_lookups.push((pos, li));
        }
    }
    if sub_lookups.len() == 1 && del_marks.len() == 1 {
        let (sub_pos, sub_li) = sub_lookups[0];
        let (del_pos, mark_gid) = del_marks[0];
        if del_pos > sub_pos {
            absorbed.entry(sub_li).or_insert(mark_gid);
        }
    }
}

fn collect_absorbed_mark_lookups(
    gsub: &ttf_parser::opentype_layout::LayoutTable<'_>,
    num_glyphs: u16,
) -> HashMap<u16, u16> {
    use ttf_parser::gsub::SubstitutionSubtable;
    use ttf_parser::opentype_layout::{ChainedContextLookup, ContextLookup};

    let mut delete_lookups: HashMap<u16, std::collections::HashSet<u16>> = HashMap::new();
    for li in 0..gsub.lookups.len() {
        let Some(lkp) = gsub.lookups.get(li) else { continue };
        let mut deleted = std::collections::HashSet::new();
        for sub in lkp.subtables.into_iter::<SubstitutionSubtable<'_>>() {
            if let SubstitutionSubtable::Multiple(ms) = sub {
                for (cov_idx, gid) in coverage_glyphs(ms.coverage).into_iter().enumerate() {
                    if let Some(seq) = ms.sequences.get(cov_idx as u16) {
                        if seq.substitutes.is_empty() {
                            deleted.insert(gid.0);
                        }
                    }
                }
            }
        }
        if !deleted.is_empty() {
            delete_lookups.insert(li, deleted);
        }
    }
    if delete_lookups.is_empty() {
        return HashMap::new();
    }

    let mut absorbed = HashMap::new();
    for li in 0..gsub.lookups.len() {
        let Some(lkp) = gsub.lookups.get(li) else { continue };
        for sub in lkp.subtables.into_iter::<SubstitutionSubtable<'_>>() {
            match sub {
                SubstitutionSubtable::Context(ctx) => match ctx {
                    ContextLookup::Format1 { coverage, sets } => {
                        for (ci, first_g) in coverage_glyphs(coverage).into_iter().enumerate() {
                            let Some(rset) = sets.get(ci as u16) else { continue };
                            for rule in rset {
                                let mut seq_glyphs = vec![vec![first_g]];
                                for g in rule.input {
                                    seq_glyphs.push(vec![ttf_parser::GlyphId(g)]);
                                }
                                record_absorbed_pair(rule.lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                            }
                        }
                    }
                    ContextLookup::Format2 { coverage: _, classes, sets } => {
                        let c2g = class_def_to_glyphs(classes, num_glyphs);
                        for ci in 0..sets.len() {
                            let Some(rset) = sets.get(ci) else { continue };
                            for rule in rset {
                                let mut seq_glyphs = vec![c2g.get(&ci).cloned().unwrap_or_default()];
                                for cls in rule.input {
                                    seq_glyphs.push(c2g.get(&cls).cloned().unwrap_or_default());
                                }
                                record_absorbed_pair(rule.lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                            }
                        }
                    }
                    ContextLookup::Format3 { coverage, coverages, lookups } => {
                        let mut seq_glyphs = vec![coverage_glyphs(coverage)];
                        for cov in coverages {
                            seq_glyphs.push(coverage_glyphs(cov));
                        }
                        record_absorbed_pair(lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                    }
                },
                SubstitutionSubtable::ChainContext(ctx) => match ctx {
                    ChainedContextLookup::Format1 { coverage, sets } => {
                        for (ci, first_g) in coverage_glyphs(coverage).into_iter().enumerate() {
                            let Some(rset) = sets.get(ci as u16) else { continue };
                            for rule in rset {
                                let mut seq_glyphs = vec![vec![first_g]];
                                for g in rule.input {
                                    seq_glyphs.push(vec![ttf_parser::GlyphId(g)]);
                                }
                                record_absorbed_pair(rule.lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                            }
                        }
                    }
                    ChainedContextLookup::Format2 { coverage: _, input_classes, sets, .. } => {
                        let c2g = class_def_to_glyphs(input_classes, num_glyphs);
                        for ci in 0..sets.len() {
                            let Some(rset) = sets.get(ci) else { continue };
                            for rule in rset {
                                let mut seq_glyphs = vec![c2g.get(&ci).cloned().unwrap_or_default()];
                                for cls in rule.input {
                                    seq_glyphs.push(c2g.get(&cls).cloned().unwrap_or_default());
                                }
                                record_absorbed_pair(rule.lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                            }
                        }
                    }
                    ChainedContextLookup::Format3 { coverage, input_coverages, lookups, .. } => {
                        let mut seq_glyphs = vec![coverage_glyphs(coverage)];
                        for cov in input_coverages {
                            seq_glyphs.push(coverage_glyphs(cov));
                        }
                        record_absorbed_pair(lookups, &seq_glyphs, &delete_lookups, &mut absorbed);
                    }
                },
                _ => {}
            }
        }
    }
    absorbed
}

fn build_gsub_gid_to_unicode_from_face(
    face: &ttf_parser::Face<'_>,
    extra_gid_map: Option<&HashMap<u16, String>>,
) -> HashMap<u16, String> {
    use ttf_parser::gsub::{SingleSubstitution, SubstitutionSubtable};

    let mut g2u: HashMap<u16, String> = HashMap::new();
    let mut is_deva_primary: std::collections::HashSet<u16> = std::collections::HashSet::new();
    if let Some(cmap) = face.tables().cmap {
        for sub in cmap.subtables {
            if !sub.is_unicode() {
                continue;
            }
            sub.codepoints(|cp| {
                if (0xE000..=0xF8FF).contains(&cp) {
                    return;
                }
                if let (Some(ch), Some(gid)) = (char::from_u32(cp), sub.glyph_index(cp)) {
                    let is_deva = (0x0900..=0x097F).contains(&cp);
                    if !g2u.contains_key(&gid.0) || (is_deva && !is_deva_primary.contains(&gid.0)) {
                        g2u.insert(gid.0, ch.to_string());
                        if is_deva {
                            is_deva_primary.insert(gid.0);
                        }
                    }
                }
            });
        }
    }

    if let Some(extra) = extra_gid_map {
        let ng = face.number_of_glyphs();
        for (&gid, u) in extra {
            if gid < ng && !g2u.contains_key(&gid) {
                g2u.insert(gid, u.clone());
            }
        }
    }

    let ng = face.number_of_glyphs();
    let mut gid_to_cp: HashMap<u16, u32> = HashMap::new();
    for gid in 0..ng {
        if let Some(val) = g2u.get(&gid) {
            let mut chars = val.chars();
            if let (Some(ch), None) = (chars.next(), chars.next()) {
                let cp = ch as u32;
                if (0x0904..=0x093A).contains(&cp) {
                    gid_to_cp.insert(gid, cp);
                }
            }
        }
    }
    if ng >= 3 {
        for gid in 1..(ng - 1) {
            if g2u.contains_key(&gid) {
                continue;
            }
            if let (Some(&prev_cp), Some(&next_cp)) = (gid_to_cp.get(&(gid - 1)), gid_to_cp.get(&(gid + 1))) {
                if next_cp == prev_cp + 2 {
                    if let Some(ch) = char::from_u32(prev_cp + 1) {
                        g2u.insert(gid, ch.to_string());
                    }
                }
            }
        }
    }

    if let Some(gsub) = face.tables().gsub {
        let mut lkp_feats: HashMap<u16, std::collections::HashSet<ttf_parser::Tag>> = HashMap::new();
        for script_rec in gsub.scripts {
            let tag_bytes = script_rec.tag.to_bytes();
            if &tag_bytes == b"dev2" || &tag_bytes == b"deva" {
                let mut langs = Vec::new();
                if let Some(def_ls) = script_rec.default_language {
                    langs.push(def_ls);
                }
                for ls_rec in script_rec.languages {
                    langs.push(ls_rec);
                }
                for ls in langs {
                    for fi in ls.feature_indices {
                        if let Some(feat) = gsub.features.get(fi) {
                            for li in feat.lookup_indices {
                                lkp_feats.entry(li).or_default().insert(feat.tag);
                            }
                        }
                    }
                }
            }
        }
        if lkp_feats.is_empty() {
            for fi in 0..gsub.features.len() {
                if let Some(feat) = gsub.features.get(fi) {
                    for li in feat.lookup_indices {
                        lkp_feats.entry(li).or_default().insert(feat.tag);
                    }
                }
            }
        }

        let absorbed_marks = collect_absorbed_mark_lookups(&gsub, ng);
        let rphf_tag = ttf_parser::Tag::from_bytes(b"rphf");
        let blwf_tag = ttf_parser::Tag::from_bytes(b"blwf");
        let ot_reph_s = SENTINEL_OT_REPH.to_string();
        let ot_vattu_s = SENTINEL_OT_VATTU.to_string();

        for _ in 0..12 {
            let mut changed = 0usize;
            for li in 0..gsub.lookups.len() {
                let Some(lkp) = gsub.lookups.get(li) else { continue };
                let feats = lkp_feats.get(&li);
                let is_rphf = feats.is_some_and(|s| s.contains(&rphf_tag));
                let is_blwf = feats.is_some_and(|s| s.contains(&blwf_tag));
                let absorbed_mark = absorbed_marks.get(&li).copied();

                for sub in lkp.subtables.into_iter::<SubstitutionSubtable<'_>>() {
                    match sub {
                        SubstitutionSubtable::Ligature(lig_sub) => {
                            for (ci, first) in coverage_glyphs(lig_sub.coverage).into_iter().enumerate() {
                                let Some(lig_set) = lig_sub.ligature_sets.get(ci as u16) else { continue };
                                for lig in lig_set {
                                    let dst = lig.glyph.0;
                                    if g2u.contains_key(&dst) {
                                        continue;
                                    }
                                    let first_u = g2u.get(&first.0).map(String::as_str);
                                    if is_rphf && matches!(first_u, Some("र" | "\u{094d}")) {
                                        g2u.insert(dst, ot_reph_s.clone());
                                        changed += 1;
                                        continue;
                                    }
                                    if is_blwf && matches!(first_u, Some("र" | "\u{094d}")) {
                                        g2u.insert(dst, ot_vattu_s.clone());
                                        changed += 1;
                                        continue;
                                    }
                                    let mut seq = Vec::with_capacity(1 + lig.components.len() as usize);
                                    seq.push(first.0);
                                    for c in lig.components {
                                        seq.push(c.0);
                                    }
                                    if seq.iter().all(|g| g2u.contains_key(g)) {
                                        let mut res = String::new();
                                        let has_vattu = seq.iter().any(|g| g2u.get(g).map(String::as_str) == Some(ot_vattu_s.as_str()));
                                        for g in &seq {
                                            let part = g2u[g].as_str();
                                            if has_vattu && part == ot_vattu_s {
                                                if res.ends_with('\u{094d}') {
                                                    res.push_str("र\u{094d}");
                                                } else {
                                                    res.push_str("\u{094d}र");
                                                }
                                            } else {
                                                res.push_str(part);
                                            }
                                        }
                                        g2u.insert(dst, res);
                                        changed += 1;
                                    }
                                }
                            }
                        }
                        SubstitutionSubtable::Single(single) => {
                            let pairs: Vec<(u16, u16)> = match single {
                                SingleSubstitution::Format1 { coverage, delta } => coverage_glyphs(coverage)
                                    .into_iter()
                                    .map(|g| (g.0, ((g.0 as i32) + (delta as i32)) as u16))
                                    .collect(),
                                SingleSubstitution::Format2 { coverage, substitutes } => coverage_glyphs(coverage)
                                    .into_iter()
                                    .zip(substitutes)
                                    .map(|(s, d)| (s.0, d.0))
                                    .collect(),
                            };
                            if let Some(mark_gid) = absorbed_mark {
                                let Some(mark_u) = g2u.get(&mark_gid).cloned() else {
                                    continue;
                                };
                                for (src, dst) in pairs {
                                    if !g2u.contains_key(&dst) {
                                        if let Some(src_u) = g2u.get(&src) {
                                            let mut combined = format!("{src_u}{mark_u}");
                                            if combined.contains('\u{093f}') && combined.contains(SENTINEL_OT_REPH) {
                                                combined = combined
                                                    .replace(&format!("\u{0901}{SENTINEL_OT_REPH}"), &format!("{SENTINEL_OT_REPH}\u{0901}"))
                                                    .replace(&format!("\u{0902}{SENTINEL_OT_REPH}"), &format!("{SENTINEL_OT_REPH}\u{0902}"));
                                            }
                                            g2u.insert(dst, combined);
                                            changed += 1;
                                        }
                                    }
                                }
                            } else {
                                for (src, dst) in pairs {
                                    if !g2u.contains_key(&dst) {
                                        if let Some(src_u) = g2u.get(&src).cloned() {
                                            g2u.insert(dst, src_u);
                                            changed += 1;
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if changed == 0 {
                break;
            }
        }
    }
    g2u
}

/// Invert an OpenType Devanāgarī font's `cmap` + `GSUB` tables into a `gid -> Unicode` map.
pub fn build_opentype_devanagari_gid_map(
    font_bytes: &[u8],
    extra_gid_map: Option<&HashMap<u16, String>>,
) -> HashMap<u16, String> {
    let Ok(face) = ttf_parser::Face::parse(font_bytes, 0) else {
        return HashMap::new();
    };
    build_gsub_gid_to_unicode_from_face(&face, extra_gid_map)
}

/// Build a PUA char -> Unicode/sentinel map by inverting an OpenType Devanāgarī font's `cmap` + `GSUB`.
pub fn build_opentype_devanagari_pua_map(font_bytes: &[u8]) -> HashMap<char, String> {
    let mut out = HashMap::new();
    let Ok(face) = ttf_parser::Face::parse(font_bytes, 0) else {
        return out;
    };
    let g2u = build_gsub_gid_to_unicode_from_face(&face, None);
    let Some(cmap) = face.tables().cmap else {
        return out;
    };
    for sub in cmap.subtables {
        if !sub.is_unicode() {
            continue;
        }
        sub.codepoints(|cp| {
            if (0xE000..=0xF8FF).contains(&cp) {
                if let (Some(ch), Some(gid)) = (char::from_u32(cp), sub.glyph_index(cp)) {
                    if let Some(u) = g2u.get(&gid.0) {
                        out.entry(ch).or_insert_with(|| u.clone());
                    }
                }
            }
        });
    }
    out
}

/// Build a flattened glyph-outline-signature -> Unicode/sentinel map across an OpenType Devanāgarī font,
/// including all GSUB-inverted conjuncts and ligatures.
pub fn build_opentype_devanagari_sig_map(font_bytes: &[u8]) -> HashMap<String, String> {
    let mut sig2u = HashMap::new();
    let Ok(face) = ttf_parser::Face::parse(font_bytes, 0) else {
        return sig2u;
    };
    let g2u = build_gsub_gid_to_unicode_from_face(&face, None);
    for (gid, u) in g2u {
        if let Some(sig) = glyph_outline_signature(&face, ttf_parser::GlyphId(gid)) {
            sig2u.entry(sig).or_insert(u);
        }
    }
    sig2u
}
