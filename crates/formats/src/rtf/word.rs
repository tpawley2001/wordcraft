use super::reader::apply_section_word;
use super::state::{CellDef, Dest, FmtRevSt, FontSlot, HeaderFooter, HfPages, MAX_OLD_WORDS, MAX_TABS, Pattern, Pn, PnKind, RevSt, SecFmt, St};
use super::styles::{StyleDef, StyleEntry, is_char_format_word, is_format_word};
use super::{Align, Fmt, Reader, VAlign, model};
use wordcraft_doc::props::{
    CharProps, CombineBrackets, EastAsianLayout, EmphasisMark, FitText, Highlight, TabAlign, TabLeader, TabStop, Underline, VertAlign,
};

impl Reader {
    pub(super) fn word(&mut self, w: &str, p: Option<i32>, starred: bool, first_in_group: bool) {
        // Every control word ends a multibyte run: the code page it is read in may change here
        // (`\f`, `\fcharset`, `\cpg`, `\ansicpg`, `\pard`), and `\par` must see the text before it.
        self.finish_multibyte();
        let on = p != Some(0);
        let pv = p.unwrap_or(0);
        if self.embedded_word(w, p) || self.skip_destination_word(w, pv, first_in_group) {
            return;
        }
        if self.shape_word(w, p, starred) {
            return;
        }
        if w == "shppict" || self.start_header_footer_word(w) {
            return;
        }
        if self.start_note_word(w) {
            return;
        }
        if let Some(d) = self.destination_for_word(w) {
            self.enter_destination(d);
            return;
        }
        // A nested row's properties (`{\*\nesttableprops \trowd … \nestrow}`) are read: they
        // describe the innermost table's row.
        if w == "nesttableprops" {
            return;
        }
        if self.skip_ignorable_destination(w, starred, first_in_group) {
            return;
        }
        if self.destination_word(w, p, on, pv) || self.page_border_word(w, pv) {
            return;
        }
        if self.underline_word(w, on, pv) || self.char_effect_word(w, on, pv) || self.ptab_word(w) {
            return;
        }
        match w {
            "par" => self.end_para_mark(),
            "sect" => self.end_section(),
            "cell" => self.end_cell(),
            "nestcell" => self.end_nest_cell(),
            "row" => self.end_outer_row(),
            "nestrow" => self.end_nest_row(),
            "line" | "softline" => self.ch('\n'),
            "tab" => self.ch('\t'),
            "page" | "softpage" => self.ch('\u{000C}'),
            "column" => self.ch('\u{000E}'),
            // Associated characters: values Word fills in, opened as the fields Word makes of them.
            "chdate" => self.associated_field("DATE"),
            "chtime" => self.associated_field("TIME"),
            "chdpl" => self.associated_field(r#"DATE \@ "dddd, MMMM d, yyyy""#),
            "chdpa" => self.associated_field(r#"DATE \@ "ddd, MMM d, yyyy""#),
            "chpgn" => self.associated_field("PAGE"),
            "emdash" => self.ch('—'),
            "endash" => self.ch('–'),
            "bullet" => self.ch('•'),
            "lquote" => self.ch('‘'),
            "rquote" => self.ch('’'),
            "ldblquote" => self.ch('“'),
            "rdblquote" => self.ch('”'),
            "emspace" => self.ch('\u{2003}'),
            "enspace" => self.ch('\u{2002}'),
            "qmspace" => self.ch('\u{2005}'),
            "zwj" => self.ch('\u{200D}'),
            "ltrmark" => self.ch('\u{200E}'),
            "rtlmark" => self.ch('\u{200F}'),
            "zwnj" => self.ch('\u{200C}'),
            "zwbo" => self.ch('\u{200B}'),
            "zwnbo" => self.ch('\u{2060}'),
            "u" => {
                let u = (pv as i64).rem_euclid(65_536) as u16;
                if (0xD800..0xDC00).contains(&u) {
                    // An earlier high surrogate not followed by a low one stands alone.
                    self.flush_high_surrogate();
                    self.pending_high = Some((u, self.st.fmt.clone()));
                } else {
                    match self.pending_high.take() {
                        // A pair takes the formatting of its high half.
                        Some((h, fmt)) if (0xDC00..0xE000).contains(&u) => {
                            let c = char::decode_utf16([h, u]).next().and_then(Result::ok).unwrap_or('\u{FFFD}');
                            self.finish_multibyte();
                            self.with_fmt(fmt, |r| r.ch(c));
                        }
                        held => {
                            self.pending_high = held;
                            self.ch(char::from_u32(u32::from(u)).unwrap_or('\u{FFFD}'));
                        }
                    }
                }
                self.skip_chars = self.st.uc;
            }
            "uc" => self.st.uc = pv.max(0) as usize,
            "plain" => {
                self.st.fmt = Fmt { link: self.st.fmt.link.clone(), link_tip: self.st.fmt.link_tip.clone(), ..Default::default() };
                self.st.mono = None;
                // The default font is current again, and its code page with it.
                self.st.cp = None;
                self.st.font_set = false;
                self.st.rev = RevSt::default();
                self.st.chg_c = FmtRevSt::default();
                self.st.dir = None;
                self.st.slot = None;
                self.st.ch_pattern = Pattern::default();
                self.st.off = Default::default();
                if self.st.border_side == Some('c') {
                    self.st.border_side = None;
                }
            }
            "pard" => {
                let field = self.st.field;
                // Revision marks are character formatting, which `\pard` leaves alone.
                let (dest, fmt, rev, uc) = (self.st.dest, self.st.fmt.clone(), self.st.rev, self.st.uc);
                let chg_c = std::mem::take(&mut self.st.chg_c);
                let mono = self.st.mono.take();
                // The run direction and font slot are character formatting too.
                let (dir, slot, off) = (self.st.dir, self.st.slot, self.st.off);
                // So is the font, so its code page stays too.
                let (cp, font_set) = (self.st.cp, self.st.font_set);
                self.st = St { dest, fmt, mono, rev, chg_c, uc, field, dir, slot, off, cp, font_set, ..Default::default() };
                self.page_side = None;
            }
            "revised" => self.st.rev.ins = on,
            "deleted" => self.st.rev.del = on,
            "revauth" => self.st.rev.auth = pv,
            "revauthdel" => self.st.rev.authdel = pv,
            // DTTMs are 32-bit patterns, written signed or unsigned.
            "revdttm" => self.st.rev.dttm = pv as u32,
            "revdttmdel" => self.st.rev.dttmdel = pv as u32,
            "crauth" => self.st.chg_c.auth = pv,
            "crdate" => self.st.chg_c.date = pv as u32,
            "prauth" => self.st.chg_p.auth = pv,
            "prdate" => self.st.chg_p.date = pv as u32,
            "b" | "ab" => self.script_bold(false, on),
            "i" | "ai" => self.script_bold(true, on),
            "rtlch" => {
                self.st.dir = Some(true);
                self.set_extra(|x| x.rtl = Some(true));
            }
            "ltrch" => {
                self.st.dir = Some(false);
                self.set_extra(|x| x.rtl = None);
            }
            // Which formatting the words after a direction word set is decided by their position,
            // not by `\fcsN` (as Word reads it).
            "fcs" => {}
            "loch" => self.st.slot = Some(FontSlot::Low),
            "hich" => self.st.slot = Some(FontSlot::High),
            "dbch" => self.st.slot = Some(FontSlot::DoubleByte),
            "af" => self.font_word(pv),
            // A property turned off with its own word is kept as stated off (`StatedOff`, laid over
            // the text's style by `lay_own_words`): over a style that turns it on, it stays off.
            "strike" => {
                self.st.fmt.strike = on;
                self.st.off.strike = !on;
            }
            "super" => {
                self.st.fmt.sup = on;
                self.st.fmt.sub = false;
                self.st.off.script = !on;
            }
            // Raised or lowered by N half-points, at full size (RTF 1.9.1; `w:position`): a
            // position, not superscript or subscript (no N: 6). `\up0`/`\dn0` clear it.
            "up" | "dn" => {
                let n = p.unwrap_or(6);
                let half = if w == "up" { n } else { n.saturating_neg() };
                let pt = (half as f32 / 2.0).clamp(-1584.0, 1584.0);
                self.set_extra(|x| x.position = (pt != 0.0).then_some(pt));
            }
            "sub" => {
                self.st.fmt.sub = on;
                self.st.fmt.sup = false;
                self.st.off.script = !on;
            }
            "nosupersub" => {
                self.st.fmt.sup = false;
                self.st.fmt.sub = false;
                self.st.off.script = true;
            }
            "fs" | "afs" => {
                let size = if pv > 0 { Some((pv as f32 / 2.0).clamp(1.0, 1638.0)) } else { None };
                match self.st.dir {
                    Some(true) => self.set_extra(|x| x.size_cs = size),
                    // With no direction word yet, Word reads the run as left-to-right: `\afs`
                    // sets the run's own size, as after `\ltrch`.
                    Some(false) | None => self.st.fmt.size = size,
                }
            }
            "ansicpg" => {
                if let Some(cp) = u16::try_from(pv).ok().filter(|cp| wordcraft_doc::encoding::is_text_code_page(*cp)) {
                    self.ansicpg = cp;
                }
            }
            // The Macintosh and IBM PC character sets: 8-bit text is Mac OS Roman, or DOS code
            // page 437 (`\pc`) or 850 (`\pca`) (#1653).
            "mac" if self.ansicpg == 0 => self.ansicpg = wordcraft_doc::encoding::MAC_ROMAN_CODE_PAGE,
            "pc" if self.ansicpg == 0 => self.ansicpg = 437,
            "pca" if self.ansicpg == 0 => self.ansicpg = 850,
            "deff" => self.deff = pv,
            // The document's default languages: Latin, East Asian and complex-script text.
            "deflang" => self.def_langs[0] = super::lid::lcid_tag(pv).or(self.def_langs[0]),
            "deflangfe" => self.def_langs[1] = super::lid::lcid_tag(pv).or(self.def_langs[1]),
            "adeflang" => self.def_langs[2] = super::lid::lcid_tag(pv).or(self.def_langs[2]),
            "f" => {
                self.st.cp = self.font_cps.get(&pv).copied();
                self.st.font_set = true;
                self.font_word(pv);
            }
            "cf" => {
                let c = self.colors.get(pv.max(0) as usize).copied().flatten();
                self.st.fmt.color = c;
                self.st.off.color = c.is_none();
            }
            // A character border: the border words that follow describe it, until another side
            // starts, the group ends or `\plain`.
            "chbrdr" => {
                self.page_side = None;
                self.cell_side = None;
                self.st.border_side = Some('c');
            }
            "chcbpat" | "cb" | "chcfpat" | "chshdng" | "clcbpat" | "clcfpat" | "clshdng" => self.pattern_word(w, pv),
            "highlight" => self.highlight(pv),
            // Hidden text: kept, as hidden text.
            "v" => {
                self.st.fmt.hidden = on;
                self.st.off.hidden = !on;
            }
            "ql" => self.st.align = Some(Align::Left),
            "qc" => self.st.align = Some(Align::Center),
            "qr" => self.st.align = Some(Align::Right),
            "qj" => self.st.align = Some(Align::Justify),
            // Kashida justification: the parameter is the share of the line kashida take (RTF 1.9.1).
            "qk" => {
                self.st.align = Some(Align::Justify);
                self.st.kashida = Some(kashida_level(pv));
            }
            "qd" => self.st.align = Some(Align::Distribute),
            "rtlpar" => self.st.rtl_par = Some(true),
            "ltrpar" => self.st.rtl_par = Some(false),
            "s" => self.st.style = pv,
            // A character style: the document style its stylesheet entry became, if one did.
            "cs" => self.char_style(pv),
            "outlinelevel" => self.st.outline = Some(pv.clamp(0, 9) as u8),
            "pagebb" => self.st.pagebb = on,
            "keepn" => self.st.keepn = on,
            "keep" => self.st.keep = on,
            "noline" => self.st.noline = on,
            "widctlpar" => self.st.widow = Some(true),
            "nowidctlpar" => self.st.widow = Some(false),
            "aspalpha" => self.st.asp_alpha = on,
            "aspnum" => self.st.asp_num = on,
            "contextualspace" => self.st.contextual = Some(true),
            "indmirror" | "mirrorindents" => self.st.mirror = Some(true),
            "sbauto" => self.st.sb_auto = Some(on),
            "saauto" => self.st.sa_auto = Some(on),
            "hyphpar" => self.st.no_hyph = Some(!on),
            "nosnaplinegrid" => self.st.snap_grid = Some(false),
            "nocwrap" => self.st.no_cwrap = true,
            "nowwrap" => self.st.no_wwrap = true,
            "nooverflow" => self.st.no_overflow = true,
            "faauto" | "fahang" | "facenter" | "faroman" | "favar" | "fafixed" => self.st.font_align = font_alignment(w),
            "adjustright" => self.st.adjust_right = true,
            "intbl" => self.st.intbl = true,
            "itap" => {
                let n = pv.clamp(0, model::MAX_DEPTH as i32) as u8;
                self.st.itap = Some(n);
                self.st.intbl = n > 0;
            }
            "ls" => self.st.ls = Some(pv),
            "ilvl" => self.st.ilvl = pv.clamp(0, 8) as u8,
            _ if self.cell_side.is_none() && self.para_border_word(w, pv) => {}
            "trowd" => {
                self.defs.clear();
                self.def_cur = CellDef::default();
                self.row_header = false;
                self.row_height = None;
                self.row_keep = false;
                self.row_style = Default::default();
                self.revs_reset_row();
                self.cell_side = None;
            }
            _ if self.row_style.table_word(w, pv) => {}
            // The row's table style: the document style its stylesheet entry became, if one did.
            "ts" => self.row_style.style = self.table_style_id(pv),
            "tbllkhdrrows" | "tbllklastrow" | "tbllkhdrcols" | "tbllklastcol" | "tbllknorowband" | "tbllknocolband" => self.look_word(w, on),
            "trhdr" => self.row_header = true,
            // The table's own borders, by side (kept upper case: see [`Self::each_border_slot`]).
            "trbrdrt" | "trbrdrl" | "trbrdrb" | "trbrdrr" | "trbrdrh" | "trbrdrv" => {
                self.page_side = None;
                self.cell_side = w.chars().last().map(|c| c.to_ascii_uppercase());
            }
            // Who changed the row's definition and when (a DTTM, written signed or unsigned).
            "trauth" => self.row_style.auth = Some(pv),
            "trdate" => self.row_style.date = Some(pv as u32),
            // The row's position, twips; beyond 22 inches clamped.
            "trleft" => self.row_style.left = pv.clamp(-31_680, 31_680),
            "trgaph" => self.row_style.gap_word(pv),
            // The row's default cell padding, by side, and its units.
            "trpaddt" | "trpaddl" | "trpaddb" | "trpaddr" | "trpaddft" | "trpaddfl" | "trpaddfb" | "trpaddfr" => self.row_style.pad_word(w, pv),
            "tblind" => self.row_style.ind = Some(pv.clamp(-31_680, 31_680)),
            "tblindtype" => self.row_style.ind_type = pv,
            "trqc" => self.row_style.align = Some(Align::Center),
            "trqr" => self.row_style.align = Some(Align::Right),
            "trql" => (self.row_style.align, self.row_style.left_aligned) = (None, true),
            // Twips: positive at least, negative exactly, 0 auto; beyond 22 inches ignored.
            "trrh" => {
                self.row_height = (pv != 0 && pv.unsigned_abs() <= 31680).then(|| (pv.unsigned_abs() as f32 / 20.0, pv < 0));
            }
            "trkeep" => self.row_keep = on,
            "trcbpat" | "trcfpat" | "trshdng" => self.row_pattern_word(w, pv),
            // AutoFit (`\trautofit1`); without it, or with 0, the columns keep their widths.
            "trautofit" => self.row_style.autofit = on,
            "clvmgf" => self.def_cur.vmerge = 1,
            "clvmrg" => self.def_cur.vmerge = 2,
            "clmgf" => self.def_cur.hmerge = 1,
            "clmrg" => self.def_cur.hmerge = 2,
            "clvertalt" => self.def_cur.valign = Some(VAlign::Top),
            "clvertalc" => self.def_cur.valign = Some(VAlign::Center),
            "clvertalb" => self.def_cur.valign = Some(VAlign::Bottom),
            "cltxlrtb" | "cltxlrtbv" => self.def_cur.direction = wordcraft_doc::props::TextDirection::Horizontal,
            "cltxtbrl" | "cltxtbrlv" => self.def_cur.direction = wordcraft_doc::props::TextDirection::Down,
            "cltxbtlr" => self.def_cur.direction = wordcraft_doc::props::TextDirection::Up,
            // A cell's own padding: Word reads `\clpadl` as the top and `\clpadt` as the left.
            "clpadl" => self.def_cur.pad[0] = Some(pv),
            "clpadt" => self.def_cur.pad[1] = Some(pv),
            "clpadb" => self.def_cur.pad[2] = Some(pv),
            "clpadr" => self.def_cur.pad[3] = Some(pv),
            "clpadfl" => self.def_cur.pad_unit[0] = Some(pv),
            "clpadft" => self.def_cur.pad_unit[1] = Some(pv),
            "clpadfb" => self.def_cur.pad_unit[2] = Some(pv),
            "clpadfr" => self.def_cur.pad_unit[3] = Some(pv),
            "clNoWrap" => self.def_cur.no_wrap = true,
            "clFitText" => self.def_cur.fit_text = true,
            "clftsWidth" => self.def_cur.pref_unit = Some(pv),
            "clwWidth" => self.def_cur.pref_value = Some(pv),
            "clhidemark" => self.def_cur.hide_mark = true,
            "sb" => self.st.sb = Some(pv),
            "sa" => self.st.sa = Some(pv),
            "sl" => self.st.sl = Some(pv),
            "slmult" => self.st.slmult = Some(on),
            "li" | "lin" => self.st.li = Some(pv),
            "ri" | "rin" => self.st.ri = Some(pv),
            "fi" => self.st.fi = Some(pv),
            // Indents in hundredths of a character, beside the twips ones.
            "culi" => self.st.culi = Some(pv.clamp(-158400, 158400)),
            "curi" => self.st.curi = Some(pv.clamp(-158400, 158400)),
            "cufi" => self.st.cufi = Some(pv.clamp(-158400, 158400)),
            "lisb" => self.st.lisb = Some(pv.clamp(0, 13200)),
            "lisa" => self.st.lisa = Some(pv.clamp(0, 13200)),
            "tqr" => self.st.tab_align = TabAlign::Right,
            "tqc" => self.st.tab_align = TabAlign::Center,
            "tqdec" => self.st.tab_align = TabAlign::Decimal,
            "tldot" => self.st.tab_leader = TabLeader::Dot,
            "tlmdot" => self.st.tab_leader = TabLeader::MiddleDot,
            "tlhyph" => self.st.tab_leader = TabLeader::Hyphen,
            "tlul" | "tlth" => self.st.tab_leader = TabLeader::Underscore,
            // An equals-sign leader has no model value.
            "tleq" => self.st.tab_leader = TabLeader::None,
            "tx" | "tb" => self.tab_stop(pv, w == "tb"),
            // Character spacing: `\expnd` in quarter points, `\expndtw` in twips; the later wins.
            "expnd" => self.char_spacing(pv as f32 / 4.0),
            "expndtw" => self.char_spacing(pv as f32 / 20.0),
            "clbrdrt" | "clbrdrl" | "clbrdrb" | "clbrdrr" => {
                self.page_side = None;
                self.cell_side = w.chars().last();
            }
            // The cell's diagonals: upper-left to lower-right, and lower-left to upper-right.
            "cldglu" | "cldgll" => {
                self.page_side = None;
                self.cell_side = Some(if w == "cldglu" { '\\' } else { '/' });
            }
            "brdrs" | "brdrth" | "brdrsh" | "brdrdb" | "brdrdot" | "brdrdash" | "brdrdashsm" | "brdrdashd" | "brdrdashdd" | "brdrhair"
            | "brdrtriple" | "brdrthtnsg" | "brdrtnthsg" | "brdrtnthtnsg" | "brdrthtnmg" | "brdrtnthmg" | "brdrtnthtnmg" | "brdrthtnlg"
            | "brdrtnthlg" | "brdrtnthtnlg" | "brdrwavy" | "brdrwavydb" | "brdrnone" | "brdrnil" | "brdrtbl"
                if self.border_open() =>
            {
                use wordcraft_doc::props::{Border, BorderStyle};
                let style = border_style(w).unwrap_or(BorderStyle::Single);
                let b = (style != BorderStyle::None).then_some(Border { style, ..Border::single(0.5) });
                self.each_border_slot(|slot| *slot = b);
            }
            "brdrw" if self.border_open() => {
                let width = (pv as f32 / 20.0).clamp(0.25, 6.0);
                self.each_border_slot(|slot| {
                    if let Some(b) = slot {
                        b.width = width;
                    }
                });
            }
            "brdrcf" if self.border_open() => {
                let color = self.colors.get(pv.max(0) as usize).copied().flatten();
                self.each_border_slot(|slot| {
                    if let Some(b) = slot {
                        b.color = color;
                    }
                });
            }
            "paperw" => self.page.w = Some(pv),
            "paperh" => self.page.h = Some(pv),
            "margl" => self.page.left = Some(pv),
            "margr" => self.page.right = Some(pv),
            "margt" => self.page.top = Some(pv),
            "margb" => self.page.bottom = Some(pv),
            "gutter" => self.page.gutter = Some(pv),
            "rtlgutter" => self.page.rtl_gutter = on,
            "landscape" => self.page.landscape = on,
            _ if self.doc_note_word(w, p) || self.doc_opts_word(w, p) || self.doc_setting_word(w, p) || self.frame_word(w, pv) => {}
            _ if self.section_word(w, p) => {}
            "cellx" => {
                self.cell_side = None;
                let mut d = std::mem::take(&mut self.def_cur);
                d.right = pv;
                if self.defs.len() < 63 {
                    self.defs.push(d);
                }
            }
            "field" => self.start_field(),
            "fldlock" => self.lock_field(),
            "fldrslt" => self.field_result(),
            _ => {}
        }
    }

    /// At a field's result (`\fldrslt`): a phonetic guide, a hyperlink's formatting or a field
    /// inline.
    fn field_result(&mut self) {
        if self.ruby_result() {
            return;
        }
        let instr = self.st.field.and_then(|i| self.fields.get(i));
        let link = instr.and_then(|s| hyperlink(s));
        if link.is_some() {
            self.st.fmt.link = link.as_deref().and_then(model::kept_link);
            // The ScreenTip (`\o "text"`) goes with a kept link only; the result group's
            // end restores the formatting before it, so it never outlives its field.
            self.st.fmt.link_tip = self.st.fmt.link.as_ref().and(instr).and_then(|s| wordcraft_doc::link::hyperlink_tip(s)).map(std::sync::Arc::from);
        } else if self.field_inline()
            && let Some(instr) = self.st.field.and_then(|i| self.fields.get(i)).filter(|s| !s.trim().is_empty())
        {
            // Each result starts its own field, even when it is empty or follows the
            // same instruction without intervening text.
            if let Some(i) = self.st.field {
                self.field_at.entry(i).or_insert(self.para.inlines.len());
            }
            self.para.inlines.push(super::Inline::Field {
                instr: instr.clone(),
                result: String::new(),
                fmt: self.st.fmt.clone(),
                locked: self.st.field.is_some_and(|i| self.locked_fields.contains(&i)),
                form: self.st.field.and_then(|i| self.forms.get(&i)).map(|ff| ff.to_xml()).unwrap_or_default(),
            });
            self.para_has = true;
        }
    }

    /// At a field's result: when the field is Word's phonetic guide (an EQ field, see
    /// [`super::ruby`]), the guide goes in, its base text in the instruction run's formatting, and
    /// the result's own text is dropped.
    fn ruby_result(&mut self) -> bool {
        let Some(i) = self.st.field else { return false };
        let Some(r) = self.fields.get(i).and_then(|s| super::ruby::parse(s)) else { return false };
        let fmt = self.field_fmt.get(&i).cloned().unwrap_or_else(|| self.st.fmt.clone());
        // Its size: the run's, else its paragraph style's, else RTF's default 12 pt.
        let style = self.style_kind(&self.st).and_then(|k| self.style_base(k, self.st.style).size);
        let base_size = fmt.size.or(style).filter(|s| s.is_finite() && *s > 0.0).unwrap_or(12.0);
        if self.ruby_fields.insert(i) {
            let l = r.look;
            self.para.inlines.push(super::Inline::Ruby {
                base: r.base,
                ruby: r.ruby,
                fmt,
                align: l.align,
                size: Some(l.size),
                raise: Some(l.raise),
                base_size: Some(base_size),
                font: l.font,
            });
            self.para_has = true;
        }
        true
    }

    /// Enters destination `d`, setting up what it collects.
    /// A document formatting word read into `doc_opts`. `\jexpand`, `\jcompress` and `\facingp`
    /// only count among the document's own formatting words: in a style, a header or a note they
    /// are swallowed, so they can't change how the whole document justifies or which pages take
    /// the even-page headers.
    fn doc_opts_word(&mut self, w: &str, p: Option<i32>) -> bool {
        if matches!(w, "jexpand" | "jcompress" | "facingp") && (self.st.dest != Dest::Body || self.sub.is_some() || self.hf.is_some()) {
            return true;
        }
        self.doc_opts.word(w, p)
    }

    fn enter_destination(&mut self, d: Dest) {
        match d {
            Dest::Bookmark(end) => {
                self.bkmk = Some((self.depth(), String::new()));
                self.bkmk_end = end;
            }
            Dest::Pict => {
                self.pict_depth = Some(self.depth());
                self.pict_hex.clear();
                self.pict_half = None;
                self.pict_kind = 0;
                self.pict_w = None;
                self.pict_h = None;
                self.pict_sx = 0.0;
                self.pict_sy = 0.0;
                self.pict_crop = [0; 4];
                self.pict_nat = (0, 0);
                self.pict_mm = 0;
            }
            Dest::FldInst if self.st.field.is_none() => self.start_field(),
            // Old character formatting holds the properties that changed (Word) or, after a
            // `\plain`, all of them; old paragraph formatting is complete from `\pard`.
            Dest::OldProps(false) => {
                self.st.old_words.clear();
                self.st.old_rev = (None, None);
            }
            Dest::OldProps(true) => self.word("pard", None, false, false),
            // Old section formatting is complete, from Word's defaults (as after `\sectd`).
            Dest::OldSect => self.old_sec = SecFmt::default(),
            Dest::OldRow => self.start_old_row(),
            _ => {}
        }
        self.st.dest = d;
    }

    /// The destination of an `\oldsprops` or `\oldtprops` group (`w`): read in the body only
    /// ([`Self::body_old_group`]), skipped elsewhere.
    fn old_group_destination(&self, w: &str) -> Dest {
        match w {
            _ if !self.body_old_group() => Dest::Skip,
            "oldsprops" => Dest::OldSect,
            _ => Dest::OldRow,
        }
    }

    fn destination_for_word(&mut self, w: &str) -> Option<Dest> {
        match w {
            "fonttbl" => Some(Dest::FontTbl),
            "panose" => Some(self.panose_destination()),
            "falt" => Some(self.font_alt_destination()),
            "colortbl" => Some(Dest::ColorTbl),
            "stylesheet" => Some(Dest::StyleSheet),
            "generator" => {
                self.generator.get_or_insert_with(String::new);
                Some(Dest::Generator)
            }
            "info" => Some(Dest::Skip),
            "title" if self.st.dest == Dest::Skip && self.in_info() => Some(Dest::Info(1)),
            "author" if self.in_info() => Some(Dest::Info(2)),
            "subject" if self.in_info() => Some(Dest::Info(3)),
            "keywords" if self.in_info() => Some(Dest::Info(4)),
            "doccomm" if self.in_info() => Some(Dest::Info(5)),
            "operator" if self.in_info() => Some(Dest::Info(6)),
            "category" if self.in_info() => Some(Dest::Info(7)),
            "manager" if self.in_info() => Some(Dest::Info(11)),
            "company" if self.in_info() => Some(Dest::Info(12)),
            "hlinkbase" if self.in_info() => Some(Dest::Info(13)),
            "creatim" | "revtim" | "printim" if self.in_info() => {
                let which = match w {
                    "creatim" => 0,
                    "revtim" => 1,
                    _ => 2,
                };
                self.in_date = Some((which, self.depth()));
                Some(Dest::Skip)
            }
            "template" if self.st.dest == Dest::Body && self.sub.is_none() && self.hf.is_none() => Some(Dest::Template),
            "userprops" if self.st.dest == Dest::Body && self.sub.is_none() && self.hf.is_none() => Some(Dest::UserProps),
            "propname" if self.st.dest == Dest::UserProps => Some(Dest::Info(8)),
            "staticval" if self.st.dest == Dest::UserProps => Some(Dest::Info(9)),
            "linkval" if self.st.dest == Dest::UserProps => Some(Dest::Info(10)),
            "docvar" => Some(self.docvar_dest()),
            "latentstyles" if self.st.dest == Dest::Body && self.sub.is_none() && self.hf.is_none() => {
                self.latent.begin();
                Some(Dest::LatentStyles)
            }
            "lsdlockedexcept" if self.st.dest == Dest::LatentStyles => Some(Dest::LsdExcept),
            "listtable" => Some(Dest::ListTable),
            // A list-table level's text: read for the level's label.
            "leveltext" => (self.st.dest == Dest::ListTable).then_some(Dest::LevelText),
            "revtbl" => Some(Dest::RevTbl),
            "oldcprops" => Some(Dest::OldProps(false)),
            "oldpprops" => Some(Dest::OldProps(true)),
            // A section's and a row's formatting before a tracked change: read in the body only
            // (not in a header, footer, note or another old-formatting group); skipped elsewhere.
            "oldsprops" | "oldtprops" => Some(self.old_group_destination(w)),
            // Note separator and continuation stories (RTF 1.9.1 "Footnotes"), also written
            // without `\*` by older writers: read as the document's own separators only where
            // a header or footer could start ([`Self::start_note_word`]); anywhere else skipped.
            "ftnsep" | "ftnsepc" | "ftncn" | "aftnsep" | "aftnsepc" | "aftncn" => Some(Dest::Skip),
            "listoverridetable" => Some(Dest::ListOverride),
            "fldinst" => Some(Dest::FldInst),
            "formfield" if self.st.dest == Dest::FldInst => {
                let i = self.st.field?;
                self.forms.entry(i).or_default();
                Some(Dest::FormField)
            }
            _ if self.st.dest == Dest::FormField => {
                let slot = super::form_field::FfSlot::for_word(w)?;
                let open = self.st.field.and_then(|i| self.forms.get_mut(&i)).is_some_and(|f| f.open(slot));
                Some(if open { Dest::FfText(slot) } else { Dest::Skip })
            }
            // Transparent wrapper: read the nested pict without changing the destination.
            "pict" => Some(Dest::Pict),
            // An object's `{\result …}` is what Word shows for it; the rest of the object is
            // control data, skipped below.
            "result" if self.st.dest == Dest::Object => Some(Dest::Body),
            "bkmkstart" => Some(Dest::Bookmark(false)),
            "bkmkend" => Some(Dest::Bookmark(true)),
            "atrfstart" | "atrfend" | "atnid" | "atnauthor" | "atndate" | "atntime" | "atnref"
                if self.marks_on
                    && self.hf.is_none()
                    && !self.in_shape_text()
                    && self.st.dest == Dest::Body
                    && self.sub.as_ref().is_none_or(|s| s.comment && !w.starts_with("atrf")) =>
            {
                self.atn_text.clear();
                Some(Dest::Atn(match w {
                    "atrfstart" => 1,
                    "atrfend" => 2,
                    "atnid" => 3,
                    "atnauthor" => 4,
                    "atndate" | "atntime" => 5,
                    _ => 6,
                }))
            }
            "header" | "footer" | "headerl" | "headerr" | "headerf" | "footerl" | "footerr" | "footerf" | "footnote" | "annotation" | "pntext"
            | "listtext" | "nonshppict" | "xe" | "tc" | "txe" | "private" | "atnid" | "atnauthor" | "comment" | "shpinst" | "do"
            | "operator" | "company" | "manager" | "category" | "hlinkbase" | "revtime" | "printim" | "buptim" | "version" | "nofpages"
            | "nofwords" | "nofchars" | "edmins" | "vern" | "themedata" | "colorschememapping" | "latentstyles" | "datastore" | "xmlnstbl"
            | "rsidtbl" | "mmathPr" | "pgdsctbl" | "filetbl" | "listpicture" | "userprops" | "fontemb" | "fontfile"
            | "mhtmltag" | "htmltag" | "pnseclvl" | "background" | "sp" | "pgptbl"
            // The flat copy of nested tables, for readers without them.
            | "nonesttables" => Some(Dest::Skip),
            // Word 6.0/95 paragraph numbering: read, so the paragraph imports as a list.
            "pn" => {
                self.pn_cur = Pn::default();
                self.pn_depth = Some(self.depth());
                Some(Dest::Pn)
            }
            "pntxtb" | "pntxta" if self.pn_depth.is_some() => {
                self.pn_txt.clear();
                Some(if w == "pntxtb" { Dest::PnTxtB } else { Dest::PnTxtA })
            }
            _ => self.embedded_destination(w),
        }
    }

    /// The words that open a note or comment story of their own (`\footnote`, `\annotation`) and
    /// the two inside a note: `\ftnalt` (an endnote) and `\chftn` (the note's own number).
    fn start_note_word(&mut self, word: &str) -> bool {
        if self.st.dest == Dest::Body {
            if word == "chftn" {
                self.note_mark.saw_chftn();
            }
            match word {
                "ftnalt" => {
                    if let Some(sub) = self.sub.as_mut() {
                        sub.endnote = true;
                    }
                    return true;
                }
                // A page break has no place in a note separator story.
                "page" | "softpage" if self.in_sep() => return true,
                // The separator lines, only in a separator story (elsewhere nothing).
                "chftnsep" | "chftnsepc" if self.in_sep() => {
                    let f = self.st.fmt.clone();
                    self.push_mark('L', i64::from(word == "chftnsepc"), f);
                    return true;
                }
                "chftn" if self.sub.as_ref().is_some_and(|s| !s.comment && s.sep.is_none()) => {
                    let f = self.st.fmt.clone();
                    self.push_mark('S', 0, f);
                    return true;
                }
                _ => {}
            }
        }
        // A separator story is read where a header or footer group would be: at body level, not
        // in a table cell, note, comment, header, footer, shape or another separator story
        // (Word was not measured elsewhere).
        if let Some(k) = super::state::SEP_WORDS.iter().position(|w| *w == word) {
            if !self.marks_on || self.hf.is_some() || self.sub.is_some() || !self.shapes.is_empty() || self.st.dest != Dest::Body || self.st.intbl {
                return false;
            }
            self.start_sep(k);
            return true;
        }
        // A comment in a shape's text is dropped (its text stays), as in a header or note.
        let comment_in_shape = word == "annotation" && self.in_shape_text();
        if !matches!(word, "footnote" | "annotation")
            || !self.marks_on
            || self.hf.is_some()
            || self.sub.is_some()
            || comment_in_shape
            || self.st.dest != Dest::Body
        {
            return false;
        }
        self.start_sub(word == "annotation");
        true
    }

    /// The words that open a header or footer story. Inside a note or comment one is skipped, as
    /// a note inside a header is: it belongs to a section, and starting it there would take the
    /// body read so far with it when the note's group closes (#6304).
    fn start_header_footer_word(&mut self, word: &str) -> bool {
        if !matches!(word, "header" | "footer" | "headerl" | "headerr" | "headerf" | "footerl" | "footerr" | "footerf")
            || self.hf.is_some()
            || self.sub.is_some()
            || self.st.dest != Dest::Body
            || self.st.intbl
        {
            return false;
        }
        let footer = word.starts_with("footer");
        let pages = match word.strip_prefix(if footer { "footer" } else { "header" }) {
            Some("f") => HfPages::First,
            Some("l") => HfPages::Even,
            _ => HfPages::Default,
        };
        self.start_header_footer(HeaderFooter { footer, pages });
        true
    }

    fn skip_ignorable_destination(&mut self, word: &str, starred: bool, first_in_group: bool) -> bool {
        // A character style's stylesheet entry is `{\*\csN …}`, a table style's `{\*\tsN …}`.
        let char_style = matches!(word, "cs" | "ts") && self.st.dest == Dest::StyleSheet;
        if !starred || !first_in_group || char_style || matches!(word, "fldinst" | "bkmkstart" | "bkmkend") {
            return false;
        }
        self.st.dest = Dest::Skip;
        true
    }

    fn destination_word(&mut self, word: &str, param: Option<i32>, on: bool, value: i32) -> bool {
        match self.st.dest {
            Dest::ShapeInst | Dest::ShapeName | Dest::ShapeValue => true,
            Dest::Skip | Dest::Object => {
                self.record_date_part(word, value);
                true
            }
            Dest::DocVar | Dest::ObjClass | Dest::ObjData => true,
            Dest::Math => false,
            Dest::LatentStyles | Dest::LsdExcept => self.latent_word(word, param),
            Dest::UserProps => {
                if word == "proptype" {
                    self.info_more.set_prop_type(value);
                }
                true
            }
            Dest::FontTbl if !matches!(word, "u" | "uc") => {
                self.font_table_word(word, value);
                true
            }
            Dest::FontTbl => false,
            Dest::ColorTbl => {
                let color = value.clamp(0, 255) as u8;
                match word {
                    "red" => (self.color_cur.0, self.color_cur.3) = (color, true),
                    "green" => (self.color_cur.1, self.color_cur.3) = (color, true),
                    "blue" => (self.color_cur.2, self.color_cur.3) = (color, true),
                    _ => {}
                }
                true
            }
            // Style names take Unicode escapes (with fallback skipping) like the body.
            Dest::StyleSheet if !matches!(word, "u" | "uc") => {
                if self.style_def_cur.entry == StyleEntry::Table && self.table_style_word(word, value) {
                    return true;
                }
                let def = &mut self.style_def_cur;
                match word {
                    "s" | "cs" | "ds" | "ts" => {
                        self.style_cur = if word == "s" { value } else { -1 - value.saturating_abs() };
                        self.style_name.clear();
                        let entry = match word {
                            "s" => StyleEntry::Para,
                            "cs" => StyleEntry::Char,
                            "ts" => StyleEntry::Table,
                            _ => StyleEntry::Other,
                        };
                        *def = StyleDef { entry, ..Default::default() };
                    }
                    "sbasedon" => def.based_on = Some(value),
                    "snext" => def.next = Some(value),
                    "slink" => def.link = Some(value),
                    "sqformat" => def.quick = on,
                    "spriority" => def.priority = u32::try_from(value).ok(),
                    "ssemihidden" => def.semi_hidden = on,
                    "sunhideused" => def.unhide_when_used = on,
                    "shidden" => def.hidden_everywhere = on,
                    "sautoupd" => def.auto_redefine = on,
                    "slocked" => def.locked = on,
                    "b" => def.bold = Some(on),
                    "i" => def.italic = Some(on),
                    "fs" => def.size = (value > 0).then(|| (value as f32 / 2.0).clamp(1.0, 1638.0)),
                    "f" => def.font = Some(value),
                    "cf" => def.color = Some(value),
                    "sb" => def.sb = Some(value),
                    "sa" => def.sa = Some(value),
                    "sl" => def.sl = Some(value),
                    "slmult" => def.slmult = Some(on),
                    "li" | "lin" => def.li = Some(value),
                    "ri" | "rin" => def.ri = Some(value),
                    "fi" => def.fi = Some(value),
                    "keepn" => def.keep_next = Some(on),
                    "keep" => def.keep_lines = Some(on),
                    "ql" => def.align = Some(Align::Left),
                    "qc" => def.align = Some(Align::Center),
                    "qr" => def.align = Some(Align::Right),
                    "qj" => def.align = Some(Align::Justify),
                    "qk" => {
                        def.align = Some(Align::Justify);
                        def.kashida = Some(kashida_level(value));
                    }
                    "qd" => def.align = Some(Align::Distribute),
                    "rtlpar" => def.rtl_par = Some(true),
                    "ltrpar" => def.rtl_par = Some(false),
                    "faauto" | "fahang" | "facenter" | "faroman" | "favar" | "fafixed" => def.font_align = font_alignment(word),
                    "adjustright" => def.adjust_right = true,
                    // Tab stops, character-unit indents and character spacing, as in the body.
                    "tqr" => def.tab_align = TabAlign::Right,
                    "tqc" => def.tab_align = TabAlign::Center,
                    "tqdec" => def.tab_align = TabAlign::Decimal,
                    "tldot" => def.tab_leader = TabLeader::Dot,
                    "tlmdot" => def.tab_leader = TabLeader::MiddleDot,
                    "tlhyph" => def.tab_leader = TabLeader::Hyphen,
                    "tlul" | "tlth" => def.tab_leader = TabLeader::Underscore,
                    "tleq" => def.tab_leader = TabLeader::None,
                    "tx" | "tb" => push_tab_stop(&mut def.tabs, (&mut def.tab_align, &mut def.tab_leader), value, word == "tb"),
                    "cufi" => def.cufi = Some(value.clamp(-158400, 158400)),
                    "culi" => def.culi = Some(value.clamp(-158400, 158400)),
                    "curi" => def.curi = Some(value.clamp(-158400, 158400)),
                    "lisb" => def.lisb = Some(value.clamp(0, 13200)),
                    "lisa" => def.lisa = Some(value.clamp(0, 13200)),
                    "expnd" => def.spacing = (value != 0).then_some(value as f32 / 4.0),
                    "expndtw" => def.spacing = (value != 0).then_some(value as f32 / 20.0),
                    _ => style_line_word(def, word, on, value),
                }
                true
            }
            Dest::StyleSheet => false,
            Dest::ListTable => {
                self.list_table_word(word, on, value);
                true
            }
            Dest::LevelText => true,
            Dest::Pn => {
                self.pn_word(word, on, value);
                true
            }
            Dest::PnTxtB | Dest::PnTxtA => !matches!(word, "u" | "uc" | "bullet" | "emdash" | "endash"),
            Dest::ListOverride => {
                match word {
                    "listid" => self.ov_list = value,
                    "ls" => {
                        self.ov_ls = value;
                        if self.overrides.len() < 4096 {
                            self.overrides.insert(value, self.ov_list);
                        }
                    }
                    _ => {}
                }
                true
            }
            Dest::RevTbl if !matches!(word, "u" | "uc") => true,
            Dest::RevTbl => false,
            Dest::Pict => {
                self.picture_word(word, value);
                true
            }
            Dest::Atn(kind) => {
                if kind == 5 {
                    self.record_atn_part(word, value);
                }
                !matches!(word, "u" | "uc")
            }
            Dest::FormField => {
                if let Some(f) = self.st.field.and_then(|i| self.forms.get_mut(&i)) {
                    f.word(word, param);
                }
                true
            }
            // The instruction's own run formatting is kept for it (a phonetic guide's base
            // text is in it); the instruction's group ends it.
            Dest::FldInst if instruction_run_word(word) => false,
            Dest::Info(_) | Dest::FldInst | Dest::Bookmark(_) | Dest::Generator | Dest::FfText(_) | Dest::Template | Dest::Panose | Dest::FontAlt
                if !matches!(word, "u" | "uc") =>
            {
                true
            }
            Dest::Info(_) | Dest::FldInst | Dest::Bookmark(_) | Dest::Generator | Dest::FfText(_) | Dest::Template | Dest::Panose | Dest::FontAlt => {
                false
            }
            Dest::OldProps(false) if matches!(word, "crauth" | "crdate") => {
                if word == "crauth" {
                    self.st.old_rev.0 = Some(value);
                } else {
                    self.st.old_rev.1 = Some(value as u32);
                }
                true
            }
            Dest::OldSect => {
                apply_section_word(&mut self.old_sec, word, param);
                true
            }
            // Only the words of a row definition count; they change the copy being read.
            Dest::OldRow => !(is_row_def_word(word) || (word.starts_with("brdr") && self.cell_side.is_some())),
            Dest::OldProps(_) if !is_format_word(word) => true,
            Dest::OldProps(false) if word == "pard" => true,
            Dest::OldProps(_) if self.cell_side.is_some() && word.starts_with("brdr") => true,
            Dest::OldProps(false) => {
                if is_char_format_word(word) && self.st.old_words.len() < MAX_OLD_WORDS {
                    self.st.old_words.push((word.to_string(), param));
                }
                false
            }
            Dest::OldProps(true) | Dest::Body => false,
        }
    }

    fn record_atn_part(&mut self, word: &str, value: i32) {
        let v = value.clamp(0, 9999) as u32;
        let c = self.atn_parts.get_or_insert((0, 1, 1, 0, 0));
        match word {
            "yr" => c.0 = v,
            "mo" => c.1 = v,
            "dy" => c.2 = v,
            "hr" => c.3 = v,
            "min" => c.4 = v,
            _ => {}
        }
    }

    /// `{\*\panose …}`: a font entry's classification, which with `\fcharset` tells a symbol
    /// font; skipped anywhere else.
    fn panose_destination(&mut self) -> Dest {
        if self.st.dest != Dest::FontTbl {
            return Dest::Skip;
        }
        self.font_panose.clear();
        Dest::Panose
    }

    /// `{\*\falt …}`: a font entry's alternate name; skipped anywhere else.
    fn font_alt_destination(&mut self) -> Dest {
        if self.st.dest != Dest::FontTbl {
            return Dest::Skip;
        }
        self.font_alt.clear();
        Dest::FontAlt
    }

    fn font_table_word(&mut self, word: &str, value: i32) {
        match word {
            "f" => {
                self.font_cur = value;
                self.font_name.clear();
                self.font_cp_cur = None;
                self.font_cpg_named = false;
                self.font_charset_cur = 0;
                self.font_panose.clear();
                self.font_alt.clear();
                self.font_family_cur = None;
            }
            "froman" => self.font_family_cur = Some(super::reader::FontFamily::Roman),
            "fmodern" => self.font_family_cur = Some(super::reader::FontFamily::Modern),
            "fnil" | "fswiss" | "fscript" | "fdecor" | "ftech" | "fbidi" => self.font_family_cur = Some(super::reader::FontFamily::Other),
            "fcharset" => {
                // ANSI_CHARSET (0) names Windows-1252 itself, whatever the document's `\ansicpg`.
                // A code page the entry named with `\cpg` wins over the charset.
                let cp = if value == 0 { Some(1252) } else { wordcraft_doc::encoding::charset_code_page(value) };
                if !self.font_cpg_named {
                    self.font_cp_cur = cp;
                }
                self.font_charset_cur = u8::try_from(value).unwrap_or(0);
            }
            "cpg" => {
                if let Some(cp) = u16::try_from(value).ok().filter(|cp| wordcraft_doc::encoding::is_text_code_page(*cp)) {
                    self.font_cp_cur = Some(cp);
                    self.font_cpg_named = true;
                }
            }
            _ => {}
        }
    }

    /// A word of a `{\*\pn …}` group (Word 6.0/95 paragraph numbering): the level's kind, its
    /// number format, its start value and the font of its label. The label's own text comes from
    /// the group's `{\pntxtb …}` and `{\pntxta …}`.
    fn pn_word(&mut self, word: &str, on: bool, value: i32) {
        use wordcraft_doc::section::NumFormat;
        // `\pncfN` is resolved like `\cfN`: the colour table comes before the text.
        let color = (word == "pncf").then(|| usize::try_from(value).ok().and_then(|i| self.colors.get(i).copied().flatten())).flatten();
        let pn = &mut self.pn_cur;
        match word {
            "pnlvlblt" => pn.kind = PnKind::Bullet,
            "pnlvlbody" => pn.kind = PnKind::Body,
            "pnlvlcont" => pn.kind = PnKind::Cont,
            "pnlvl" => pn.kind = PnKind::Outline(value.clamp(1, 9) as u8),
            "pndec" => pn.format = Some(NumFormat::Decimal),
            "pnucrm" => pn.format = Some(NumFormat::UpperRoman),
            "pnlcrm" => pn.format = Some(NumFormat::LowerRoman),
            "pnucltr" => pn.format = Some(NumFormat::UpperLetter),
            "pnlcltr" => pn.format = Some(NumFormat::LowerLetter),
            "pnstart" => pn.start = Some(value.clamp(0, 32_767) as u32),
            "pnord" => pn.format = Some(NumFormat::Ordinal),
            "pncard" => pn.format = Some(NumFormat::CardinalText),
            "pnordt" => pn.format = Some(NumFormat::OrdinalText),
            "pnf" => pn.font = Some(value),
            "pnfs" if value > 0 => pn.chr.half_points = Some(value.clamp(2, 3276) as u16),
            "pncf" => pn.chr.color = color,
            "pnul" => pn.chr.underline = Some(if on { Underline::Single } else { Underline::None }),
            "pnuld" => pn.chr.underline = Some(Underline::Dotted),
            "pnuldb" => pn.chr.underline = Some(Underline::Double),
            "pnulw" => pn.chr.underline = Some(Underline::Words),
            "pnulnone" => pn.chr.underline = Some(Underline::None),
            "pncaps" => pn.chr.caps = Some(on),
            "pnscaps" => pn.chr.small_caps = Some(on),
            "pnstrike" => pn.chr.strike = Some(on),
            "pnql" => pn.align = Some(Align::Left),
            "pnqc" => pn.align = Some(Align::Center),
            "pnqr" => pn.align = Some(Align::Right),
            _ => {}
        }
    }

    fn list_table_word(&mut self, word: &str, on: bool, value: i32) {
        let color = (word == "cf").then(|| usize::try_from(value).ok().and_then(|i| self.colors.get(i).copied().flatten())).flatten();
        match word {
            "list" => {
                self.list_cur.clear();
                self.list_cur_id = 0;
            }
            "listlevel" if self.list_cur.len() < 9 => self.list_cur.push(Default::default()),
            "levelnfc" | "levelnfcn" => {
                if let Some(level) = self.list_cur.last_mut() {
                    level.ordered = !matches!(value, 23 | 255);
                    level.nfc = Some(value);
                }
            }
            "levelstartat" => {
                if let Some(level) = self.list_cur.last_mut() {
                    level.start = Some(value.clamp(0, 32_767) as u32);
                }
            }
            "leveljc" | "leveljcn" => {
                if let Some(level) = self.list_cur.last_mut() {
                    level.align = match value {
                        1 => Some(Align::Center),
                        2 => Some(Align::Right),
                        _ => Some(Align::Left),
                    };
                }
            }
            "f" => {
                if let Some(level) = self.list_cur.last_mut() {
                    level.font = Some(value);
                }
            }
            "fs" | "cf" | "ul" | "uld" | "uldb" | "ulw" | "ulnone" | "caps" | "scaps" | "strike" | "b" | "i" => {
                if let Some(level) = self.list_cur.last_mut() {
                    let chr = &mut level.chr;
                    match word {
                        "fs" => chr.half_points = (value > 0).then(|| value.clamp(2, 3276) as u16),
                        "cf" => chr.color = color,
                        "ul" => chr.underline = Some(if on { Underline::Single } else { Underline::None }),
                        "uld" => chr.underline = Some(Underline::Dotted),
                        "uldb" => chr.underline = Some(Underline::Double),
                        "ulw" => chr.underline = Some(Underline::Words),
                        "ulnone" => chr.underline = Some(Underline::None),
                        "caps" => chr.caps = Some(on),
                        "scaps" => chr.small_caps = Some(on),
                        "b" => chr.bold = Some(on),
                        "i" => chr.italic = Some(on),
                        _ => chr.strike = Some(on),
                    }
                }
            }
            "listid" => {
                self.list_cur_id = value;
                if self.lists.len() < 4096 {
                    self.lists.insert(value, self.list_cur.clone());
                }
            }
            _ => {}
        }
    }

    fn picture_word(&mut self, word: &str, value: i32) {
        match word {
            "pngblip" => self.pict_kind = 1,
            "jpegblip" => self.pict_kind = 2,
            // Windows and Enhanced Metafiles (#4259): drawn by the metafile renderer.
            "wmetafile" => {
                self.pict_kind = 3;
                self.pict_mm = value;
            }
            "emfblip" => self.pict_kind = 4,
            // A QuickDraw picture: laid out at its goal size, drawn by the metafile renderer.
            "macpict" => self.pict_kind = 5,
            "picw" => self.pict_nat.0 = value,
            "pich" => self.pict_nat.1 = value,
            "picwgoal" => self.pict_w = Some(value.clamp(1, 31_680) as f32 / 20.0),
            "pichgoal" => self.pict_h = Some(value.clamp(1, 31_680) as f32 / 20.0),
            "picscalex" => self.pict_sx = value.clamp(1, 1000) as f32,
            "picscaley" => self.pict_sy = value.clamp(1, 1000) as f32,
            "piccropl" => self.pict_crop[0] = value.clamp(-31_680, 31_680),
            "piccropt" => self.pict_crop[1] = value.clamp(-31_680, 31_680),
            "piccropr" => self.pict_crop[2] = value.clamp(-31_680, 31_680),
            "piccropb" => self.pict_crop[3] = value.clamp(-31_680, 31_680),
            _ => {}
        }
    }

    fn skip_destination_word(&mut self, word: &str, value: i32, first_in_group: bool) -> bool {
        // `{\version N}` is a value, not a destination with text.
        if word == "version" && self.st.dest == Dest::Skip && self.in_info() {
            self.info_more.revision = value.max(0).unsigned_abs();
            return true;
        }
        // `\edminsN` (`{\edmins17}` or bare in the information group): the total editing time in
        // minutes, kept as DOCX `TotalTime`. A negative time is not a valid one and is dropped.
        if word == "edmins" && self.info_depth.is_some_and(|d| self.depth() >= d) {
            self.info_more.edit_minutes = u32::try_from(value).ok();
            return true;
        }
        // A `\uc` in a `\upr` pair's Unicode group (`{\*\ud\uc0{\author …}}`) counts for the fields in it.
        if word == "uc" && self.st.dest == Dest::Skip && self.ud_depth.is_some_and(|d| self.depth() >= d) {
            self.st.uc = value.max(0) as usize;
            return true;
        }
        let kept_info = self.in_info()
            && matches!(
                word,
                "title"
                    | "author"
                    | "subject"
                    | "keywords"
                    | "doccomm"
                    | "operator"
                    | "category"
                    | "creatim"
                    | "revtim"
                    | "printim"
                    | "manager"
                    | "company"
                    | "hlinkbase"
            );
        if !matches!(self.st.dest, Dest::Skip | Dest::Object) || kept_info {
            return false;
        }
        // An object's `{\result …}` is the one thing in it that's read: it's what Word shows.
        if self.st.dest == Dest::Object && first_in_group {
            if matches!(word, "result" | "objclass" | "objdata") {
                return false;
            }
            // Other object groups contain metadata or payload, never displayed content.
            // Give them their own skipped destination so a nested result stays hidden.
            self.st.dest = Dest::Skip;
        }
        self.record_date_part(word, value);
        true
    }

    /// A `\yr \mo \dy \hr \min` word inside `\creatim`, `\revtim` or `\printim`.
    fn record_date_part(&mut self, word: &str, value: i32) {
        let Some((which, _)) = self.in_date else { return };
        let Some(date) = self.dates.get_mut(which) else { return };
        let value = value.clamp(0, 9999) as u32;
        let created = date.get_or_insert((0, 1, 1, 0, 0));
        match word {
            "yr" => created.0 = value,
            "mo" => created.1 = value,
            "dy" => created.2 = value,
            "hr" => created.3 = value,
            "min" => created.4 = value,
            _ => {}
        }
    }

    /// `\fldlock`: the field of this `\field` group keeps its stored result (RTF 1.9.1
    /// "Fields"); fields nested in it are not locked by it.
    fn lock_field(&mut self) {
        if self.st.dest == Dest::Body
            && let Some(i) = self.st.field
        {
            self.locked_fields.insert(i);
        }
    }

    fn start_field(&mut self) {
        if self.fields.len() < 100_000 {
            self.fields.push(String::new());
            self.st.field = Some(self.fields.len() - 1);
        }
    }

    /// A tab stop at `twips` from the indent (`\tx`, or a bar tab `\tb`), with the alignment and
    /// leader words read before it. A stop at a position already set replaces it.
    fn tab_stop(&mut self, twips: i32, bar: bool) {
        push_tab_stop(&mut self.st.tabs, (&mut self.st.tab_align, &mut self.st.tab_leader), twips, bar);
    }

    /// A character effect word (Font › Effects, Scale, Kerning) into the run's own properties.
    fn char_effect_word(&mut self, w: &str, on: bool, pv: i32) -> bool {
        match w {
            // `\striked1` is double strikethrough; single strikethrough is `\strike`.
            // Turned off, each is kept as stated off (see `lay_own_words`).
            "striked" => {
                self.st.off.double_strike = !on;
                self.set_extra(|x| x.double_strike = on.then_some(true));
            }
            "caps" => {
                self.st.off.caps = !on;
                self.set_extra(|x| x.caps = on.then_some(true));
            }
            "scaps" => {
                self.st.off.small_caps = !on;
                self.set_extra(|x| x.small_caps = on.then_some(true));
            }
            "outl" => self.set_extra(|x| x.outline = on.then_some(true)),
            "shad" => self.set_extra(|x| x.shadow = on.then_some(true)),
            "embo" => self.set_extra(|x| x.emboss = on.then_some(true)),
            "impr" => self.set_extra(|x| x.engrave = on.then_some(true)),
            "noproof" => self.set_extra(|x| x.no_proof = on.then_some(true)),
            // Hidden in Web view (RTF 1.9.1): kept, as web-hidden text.
            "webhidden" => self.set_extra(|x| x.web_hidden = on.then_some(true)),
            // Special vanish: the hidden mark of a style separator.
            "spv" => self.set_extra(|x| x.spec_vanish = on.then_some(true)),
            // Two lines in one (the parameter names the brackets) and horizontal in vertical
            // (1 compresses the text to the line).
            "twoinone" => {
                let brackets = match pv {
                    1 => CombineBrackets::Round,
                    2 => CombineBrackets::Square,
                    3 => CombineBrackets::Angle,
                    4 => CombineBrackets::Curly,
                    _ => CombineBrackets::None,
                };
                self.east_asian_layout(|l| (l.combine, l.combine_brackets) = (Some(true), Some(brackets)));
            }
            "horzvert" => self.east_asian_layout(|l| (l.vert, l.vert_compress) = (Some(true), Some(pv == 1))),
            "fittext" => self.fit_text(pv),
            // Snap to grid: on is the default and stored as nothing; only off is kept.
            "cgrid" => self.set_extra(|x| x.snap_to_grid = (!on).then_some(false)),
            // The text's languages (an LCID; 1024 "no language" or one not known leaves it unset).
            "lang" | "langnp" => self.set_extra(|x| x.lang = super::lid::lcid_tag(pv).map(String::from)),
            "langfe" | "langfenp" => self.set_extra(|x| x.lang_ea = super::lid::lcid_tag(pv).map(Box::from)),
            "alang" => self.set_extra(|x| x.lang_bidi = super::lid::lcid_tag(pv).map(Box::from)),
            "accnone" => self.set_extra(|x| x.emphasis = None),
            "accdot" => self.set_extra(|x| x.emphasis = Some(EmphasisMark::Dot)),
            "acccomma" => self.set_extra(|x| x.emphasis = Some(EmphasisMark::Comma)),
            "acccircle" => self.set_extra(|x| x.emphasis = Some(EmphasisMark::Circle)),
            "accunderdot" => self.set_extra(|x| x.emphasis = Some(EmphasisMark::UnderDot)),
            // Horizontal scale, percent (100 = normal); kerning from a size in half-points (0 = off).
            "charscalex" if (1..=600).contains(&pv) => self.set_extra(|x| x.scale = (pv != 100).then_some(pv as f32)),
            "kerning" if (0..=3276).contains(&pv) => self.set_extra(|x| x.kern = (pv != 0).then_some(pv as f32 / 2.0)),
            _ => return false,
        }
        true
    }

    /// A character (`\chcbpat`/`\cb`, `\chcfpat`, `\chshdng`) or cell (`\clcbpat`, `\clcfpat`,
    /// `\clshdng`) shading word: kept on its pattern, and the shading resolved again, so the
    /// words may come in any order.
    fn pattern_word(&mut self, w: &str, pv: i32) {
        let c = self.colors.get(pv.max(0) as usize).copied().flatten();
        let cell = w.starts_with("cl");
        let pat = if cell { &mut self.def_cur.pattern } else { &mut self.st.ch_pattern };
        match w {
            "chcfpat" | "clcfpat" => pat.ink = c,
            "chshdng" | "clshdng" => pat.pct = pv,
            _ => pat.fill = c,
        }
        let colour = pat.colour();
        if cell {
            self.def_cur.own_pattern = true;
            self.def_cur.shading = colour;
        } else {
            self.st.fmt.background = colour;
        }
    }

    /// A row shading word (`\trcbpat`, `\trcfpat`, `\trshdng`): kept on the row's pattern,
    /// which shades the cells without shading of their own when the row ends.
    fn row_pattern_word(&mut self, w: &str, pv: i32) {
        let c = self.colors.get(pv.max(0) as usize).copied().flatten();
        let pat = self.row_style.pattern.get_or_insert_with(Default::default);
        match w {
            "trcfpat" => pat.ink = c,
            "trshdng" => pat.pct = pv,
            _ => pat.fill = c,
        }
    }

    /// `\highlightN`: colour entry `n` as the text's highlight when it is one of the highlight
    /// colours; any other colour stays character shading, and none (0, auto, missing) clears both.
    fn highlight(&mut self, n: i32) {
        let c = self.colors.get(n.max(0) as usize).copied().flatten();
        let h = c.and_then(|c| Highlight::ALL.into_iter().find(|h| *h != Highlight::None && h.rgb() == Some(c)));
        if h.is_none() {
            self.st.fmt.background = c;
        }
        // No colour at all (`\highlight0`) is the highlight stated off.
        self.st.off.highlight = c.is_none();
        self.set_extra(|x| x.highlight = h);
    }

    /// `\csN`: the text's character style, when entry `n` became one of the document's own.
    fn char_style(&mut self, n: i32) {
        let id = self.own_char_style(n);
        self.set_extra(|x| x.style = id);
    }

    /// The run's character spacing, points (0 = normal).
    fn char_spacing(&mut self, pt: f32) {
        self.set_extra(|x| x.spacing = (pt != 0.0).then_some(pt));
    }

    /// An underline word: a style (`\ul`, `\uldb`…), `\ulnone`, or the colour `\ulcN`.
    fn underline_word(&mut self, w: &str, on: bool, pv: i32) -> bool {
        match w {
            "ulnone" => self.underline(Underline::None, false),
            "ulc" => {
                // Entry 0 is the auto colour: no underline colour of its own.
                let c = if pv > 0 { self.colors.get(pv as usize).copied().flatten() } else { None };
                self.set_extra(|x| x.underline_color = c);
            }
            _ => match underline_style(w) {
                Some(style) => self.underline(style, on),
                None => return false,
            },
        }
        true
    }

    /// The run's underline turned on in `style`, or off (any underline word with parameter 0).
    fn underline(&mut self, style: Underline, on: bool) {
        self.st.fmt.underline = on;
        self.st.off.underline = !on;
        self.set_extra(|x| x.underline = on.then_some(style));
    }

    /// A bold (`\b`, `\ab`) or italic (`\i`, `\ai`) word: complex-script formatting after
    /// `\rtlch`, the ordinary formatting after `\ltrch` or with no direction word (which Word reads
    /// as left-to-right, for the `a` form too).
    fn script_bold(&mut self, italic: bool, on: bool) {
        match self.st.dir {
            Some(true) if italic => self.set_extra(|x| x.italic_cs = Some(on)),
            Some(true) => self.set_extra(|x| x.bold_cs = Some(on)),
            _ if italic => {
                self.st.fmt.italic = on;
                self.st.off.italic = !on;
            }
            _ => {
                self.st.fmt.bold = on;
                self.st.off.bold = !on;
            }
        }
    }

    /// A font word (`\fN` or `\afN`): the slot word before it (`\loch`, `\hich`,
    /// `\dbch`) decides which font it names, else the direction word before it (none reads as
    /// left-to-right). The code page of
    /// `\fN` is set by the caller whichever font it names.
    fn font_word(&mut self, pv: i32) {
        let name = self.fonts.get(&pv).filter(|n| n.len() <= model::MAX_FONT_NAME).cloned();
        let slot = self.st.slot.take();
        let Some(n) = name else { return };
        match (slot, self.st.dir) {
            (Some(FontSlot::DoubleByte), _) => self.set_extra(|x| x.font_ea = Some(n.to_string())),
            (Some(FontSlot::High), _) => {}
            (None, Some(true)) => self.set_extra(|x| x.font_cs = Some(n.to_string())),
            (Some(FontSlot::Low), _) | (None, _) => self.base_font(pv, n),
        }
    }

    /// The run's ordinary font: a monospaced one marks the text as code.
    fn base_font(&mut self, pv: i32, n: super::Arc<str>) {
        if model::is_mono(&n) && pv == self.deff {
            // The default font (`\deff`), monospaced or not, is the document's: text in it is
            // plain text, as after `\plain`.
            self.st.fmt.code = false;
            self.st.fmt.font = None;
            self.st.mono = None;
        } else if model::is_mono(&n) {
            self.st.fmt.code = true;
            self.st.fmt.font = None;
            self.st.mono = Some(n);
        } else {
            self.st.fmt.code = false;
            self.st.fmt.font = Some(n);
            self.st.mono = None;
        }
    }

    /// Sets part of the run's East Asian layout: a run without one starts a new region with a
    /// fresh id; one that has one (both kinds on one run) adds to it.
    fn east_asian_layout(&mut self, f: impl FnOnce(&mut EastAsianLayout)) {
        let mut l = self.st.fmt.extra.as_ref().and_then(|x| x.east_asian_layout.clone()).unwrap_or_default();
        if l.id.is_none() {
            self.eal_ids = self.eal_ids.saturating_add(1);
            l.id = Some(self.eal_ids);
        }
        f(&mut l);
        self.set_extra(|x| x.east_asian_layout = Some(l));
    }

    /// `\fittextN`: N twips starts a new Fit Text region with a fresh id; -1 continues the last
    /// region (nothing when there is none).
    fn fit_text(&mut self, pv: i32) {
        let fit = if pv >= 0 {
            self.fit_ids = self.fit_ids.saturating_add(1);
            let t = FitText { width: pv.min(31_680) as f32 / 20.0, id: Some(self.fit_ids) };
            self.last_fit = Some(t);
            Some(t)
        } else if pv == -1 {
            self.last_fit
        } else {
            None
        };
        if let Some(t) = fit {
            self.set_extra(|x| x.fit_text = (t.width > 0.0).then_some(t));
        }
    }

    /// Changes the run's character properties beyond the [`Fmt`] fields; none left is `None`.
    pub(super) fn set_extra(&mut self, f: impl FnOnce(&mut CharProps)) {
        let x = self.st.fmt.extra.get_or_insert_with(Default::default);
        f(x);
        if **x == CharProps::default() {
            self.st.fmt.extra = None;
        }
    }

    fn in_info(&self) -> bool {
        self.info_depth.is_some_and(|d| self.depth() > d)
    }

    /// Where a `{\*\docvar …}` group goes: a document variable in the main document; anywhere
    /// else (a header, note, field or shape) it is not one and is skipped.
    fn docvar_dest(&mut self) -> Dest {
        if self.st.dest == Dest::Body && self.sub.is_none() && self.hf.is_none() && self.st.field.is_none() && self.shapes.is_empty() {
            self.info_more.var_parts.clear();
            Dest::DocVar
        } else {
            Dest::Skip
        }
    }
}

/// A character border, underline or strikethrough word of a paragraph or character style's
/// stylesheet entry, read as the run's are: `\chbrdr` starts the border, and the border words
/// after it describe it until a paragraph border side (`\brdrt`, `\box`…) starts. A stated
/// "no border" (`\brdrnone`) is kept as an invisible border: it undoes a base style's.
fn style_line_word(def: &mut StyleDef, w: &str, on: bool, pv: i32) {
    use wordcraft_doc::props::Border;
    // A table or section entry's aren't read.
    if !matches!(def.entry, StyleEntry::Para | StyleEntry::Char) {
        return;
    }
    match w {
        "chbrdr" => {
            def.border_open = true;
            def.para_side = None;
        }
        "brdrt" | "brdrl" | "brdrb" | "brdrr" | "brdrbtw" | "brdrbar" | "box" => {
            def.border_open = false;
            def.para_side = match w {
                "brdrbtw" => Some('h'),
                "box" => Some('x'),
                "brdrbar" => Some('v'),
                _ => w.chars().last(),
            };
        }
        "caps" => def.caps = Some(on),
        "scaps" => def.small_caps = Some(on),
        "v" => def.hidden_text = Some(on),
        "cgrid" => def.snap_off = !on,
        "super" => def.vert_align = Some(if on { VertAlign::Superscript } else { VertAlign::Baseline }),
        "sub" => def.vert_align = Some(if on { VertAlign::Subscript } else { VertAlign::Baseline }),
        "nosupersub" => def.vert_align = Some(VertAlign::Baseline),
        "highlight" => def.highlight = Some(pv),
        "ulc" => def.underline_color = Some(pv),
        "chcbpat" | "cb" => def.ch_fill = Some(pv),
        "chcfpat" => def.ch_ink = Some(pv),
        "chshdng" => def.ch_pct = Some(pv),
        "cbpat" => def.para_fill = Some(pv),
        "cfpat" => def.para_ink = Some(pv),
        "shading" => def.para_pct = Some(pv),
        "brdrw" if !def.border_open => {
            let width = (pv as f32 / 20.0).clamp(0.25, 6.0);
            each_para_side(def, |b, _| b.width = width);
        }
        "brdrcf" if !def.border_open => each_para_side(def, |_, c| *c = Some(pv)),
        "brsp" if !def.border_open => {
            let space = (pv as f32 / 20.0).clamp(0.0, 31.0);
            each_para_side(def, |b, _| b.space = space);
        }
        "brdrw" if def.border_open => {
            if let Some(b) = &mut def.border {
                b.width = (pv as f32 / 20.0).clamp(0.25, 6.0);
            }
        }
        "brdrcf" if def.border_open && def.border.is_some() => def.border_color = Some(pv),
        "brsp" if def.border_open => {
            if let Some(b) = &mut def.border {
                b.space = (pv as f32 / 20.0).clamp(0.0, 31.0);
            }
        }
        "strike" => def.strike = Some(on),
        "striked" => def.double_strike = Some(on),
        "ulnone" => def.underline = Some(Underline::None),
        _ => {
            if let Some(style) = border_style(w).filter(|_| def.border_open) {
                def.border = Some(Border { style, ..Border::single(0.5) });
                def.border_color = None;
            } else if let Some(style) = border_style(w).filter(|_| def.para_side.is_some()) {
                // A paragraph side's line: a stated none leaves the side without a border.
                let b = (style != wordcraft_doc::props::BorderStyle::None).then_some(Border { style, ..Border::single(0.5) });
                for i in para_side_slots(def.para_side) {
                    if let Some(slot) = def.para_borders.get_mut(*i) {
                        *slot = b;
                    }
                    if let Some(c) = def.para_border_colors.get_mut(*i) {
                        *c = None;
                    }
                }
            } else if let Some(u) = underline_style(w) {
                def.underline = Some(if on { u } else { Underline::None });
            }
        }
    }
}

/// The `StyleDef::para_borders` slots (top, left, bottom, right, between) paragraph border
/// side `side` describes; none for the bar border, which has no model value.
fn para_side_slots(side: Option<char>) -> &'static [usize] {
    match side {
        Some('t') => &[0],
        Some('l') => &[1],
        Some('b') => &[2],
        Some('r') => &[3],
        Some('h') => &[4],
        Some('x') => &[0, 1, 2, 3],
        _ => &[],
    }
}

/// Applies `f` to each border (and its colour index) of the paragraph side a style entry's
/// border words describe, where that side has a border.
fn each_para_side(def: &mut StyleDef, mut f: impl FnMut(&mut wordcraft_doc::props::Border, &mut Option<i32>)) {
    for i in para_side_slots(def.para_side) {
        if let (Some(Some(b)), Some(c)) = (def.para_borders.get_mut(*i), def.para_border_colors.get_mut(*i)) {
            f(b, c);
        }
    }
}

/// The border style border word `w` (`\brdrs`, `\brdrdb`…) names; `None` when `w` isn't one.
pub(super) fn border_style(w: &str) -> Option<wordcraft_doc::props::BorderStyle> {
    use wordcraft_doc::props::BorderStyle;
    Some(match w {
        "brdrnone" | "brdrnil" | "brdrtbl" => BorderStyle::None,
        "brdrs" | "brdrsh" | "brdrhair" => BorderStyle::Single,
        "brdrth" => BorderStyle::Thick,
        "brdrdb" | "brdrwavydb" => BorderStyle::Double,
        "brdrtnthsg" => BorderStyle::ThinThickSmallGap,
        "brdrthtnsg" => BorderStyle::ThickThinSmallGap,
        "brdrtnthtnsg" => BorderStyle::ThinThickThinSmallGap,
        "brdrtnthmg" => BorderStyle::ThinThickMediumGap,
        "brdrthtnmg" => BorderStyle::ThickThinMediumGap,
        "brdrtnthtnmg" => BorderStyle::ThinThickThinMediumGap,
        "brdrtnthlg" => BorderStyle::ThinThickLargeGap,
        "brdrthtnlg" => BorderStyle::ThickThinLargeGap,
        "brdrtnthtnlg" => BorderStyle::ThinThickThinLargeGap,
        "brdrdot" => BorderStyle::Dotted,
        "brdrdash" | "brdrdashsm" => BorderStyle::Dashed,
        "brdrdashd" | "brdrdashdd" => BorderStyle::DotDash,
        "brdrtriple" => BorderStyle::Triple,
        "brdrwavy" => BorderStyle::Wave,
        _ => return None,
    })
}

/// The underline an underline control word turns on (RTF 1.9.1).
fn underline_style(w: &str) -> Option<Underline> {
    Some(match w {
        // Word opens a hairline underline as a single underline.
        "ul" | "ulhair" => Underline::Single,
        "ulw" => Underline::Words,
        "uldb" => Underline::Double,
        "ulth" => Underline::Thick,
        "uld" => Underline::Dotted,
        "ulthd" => Underline::DottedHeavy,
        "uldash" => Underline::Dash,
        "ulthdash" => Underline::DashedHeavy,
        "ulldash" => Underline::DashLong,
        "ulthldash" => Underline::DashLongHeavy,
        "uldashd" => Underline::DotDash,
        "ulthdashd" => Underline::DashDotHeavy,
        "uldashdd" => Underline::DotDotDash,
        "ulthdashdd" => Underline::DashDotDotHeavy,
        "ulwave" => Underline::Wave,
        "ulhwave" => Underline::WavyHeavy,
        "ululdbwave" => Underline::DoubleWave,
        _ => return None,
    })
}

/// A word of a row definition (`\trowd`, the table's and row's words, the cells' and `\cellx`):
/// what a row's formatting before a tracked change (`\oldtprops`) may hold.
fn is_row_def_word(w: &str) -> bool {
    ["tr", "cl", "tbl", "tpos", "tph", "tpv", "tdfrmtxt"].iter().any(|p| w.starts_with(p))
        || matches!(w, "ts" | "rtlrow" | "ltrrow" | "tabsnoovrlp" | "cellx")
}

/// The target of a `HYPERLINK` field instruction; `%22` is a quote, as the writer stores one.
pub(super) fn hyperlink(instr: &str) -> Option<String> {
    wordcraft_doc::link::hyperlink_target(instr).map(|t| t.replace("%22", "\""))
}

/// Adds a tab stop at `twips` (`\tx`, or a bar tab `\tb`) to `tabs`, with the pending alignment
/// and leader words read before it, which it then clears. A stop at a position already set
/// replaces it; at most [`MAX_TABS`] are kept.
pub(super) fn push_tab_stop(tabs: &mut Vec<TabStop>, pending: (&mut TabAlign, &mut TabLeader), twips: i32, bar: bool) {
    let (align, leader) = pending;
    let stop = TabStop { pos: twips as f32 / 20.0, align: if bar { TabAlign::Bar } else { *align }, leader: *leader };
    (*align, *leader) = (TabAlign::Left, TabLeader::None);
    if let Some(t) = tabs.iter_mut().find(|t| t.pos == stop.pos) {
        *t = stop;
    } else if tabs.len() < MAX_TABS {
        tabs.push(stop);
    }
}

/// The font alignment a paragraph word names (RTF 1.9.1 "Paragraph formatting properties");
/// `\fafixed` has no model value and reads as automatic, as Word reads it.
/// The kashida level of `\qkN` (`\qk0` low, `\qk10` medium, `\qk20` high; others to the nearest).
pub(super) fn kashida_level(n: i32) -> wordcraft_doc::props::Kashida {
    use wordcraft_doc::props::Kashida;
    match n {
        ..5 => Kashida::Low,
        5..15 => Kashida::Medium,
        _ => Kashida::High,
    }
}

pub(super) fn font_alignment(word: &str) -> Option<wordcraft_doc::props::TextAlignment> {
    use wordcraft_doc::props::TextAlignment;
    match word {
        "faauto" | "fafixed" => Some(TextAlignment::Auto),
        "fahang" => Some(TextAlignment::Top),
        "facenter" => Some(TextAlignment::Center),
        "faroman" => Some(TextAlignment::Baseline),
        "favar" => Some(TextAlignment::Bottom),
        _ => None,
    }
}

/// Character formatting words a field instruction's run keeps (a phonetic guide's base text is in
/// it); the instruction's group ends them.
fn instruction_run_word(word: &str) -> bool {
    matches!(word, "plain" | "b" | "i" | "strike" | "fs" | "f" | "cf" | "ul" | "ulnone" | "super" | "sub" | "nosupersub" | "caps" | "scaps")
}

#[cfg(test)]
mod object_result_tests {
    use super::super::{FBlock, Inline, parse};

    #[test]
    fn result_text_stays_in_place_and_metadata_stays_hidden() {
        let rtf = br"{\rtf1 Before{\object\objemb{\*\objclass Package{\result hidden}}{\objname name{\result hidden}}{\*\objdata 0102{\result hidden}}{\*\unknown{\result hidden}}{\result visible}}After}";
        let flow = parse(rtf).unwrap();
        let text: String = flow
            .blocks
            .iter()
            .filter_map(|block| match block {
                FBlock::Para(p) => Some(&p.inlines),
                FBlock::Table(_) => None,
            })
            .flatten()
            .filter_map(|inline| match inline {
                Inline::Text(text, _) => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(text, "BeforevisibleAfter");
    }
}

#[cfg(test)]
mod link_tip_tests {
    use super::super::{export, import};
    use wordcraft_doc::Document;

    /// The (text, link, ScreenTip) of each run in the first paragraph.
    fn runs(d: &Document) -> Vec<(String, Option<String>, Option<String>)> {
        let p = d.body.iter().find_map(|b| b.as_para()).expect("a paragraph");
        p.run_ranges().map(|(r, c)| (p.text[r].to_string(), c.link.clone(), c.link_tip.as_deref().map(str::to_string))).collect()
    }

    #[test]
    fn a_screen_tip_in_other_scripts_round_trips() {
        // The two CJK characters as `\uN?` escapes, N = 26085 and 26412.
        let cjk: String = [26085u32, 26412].iter().map(|n| format!("\\u{n}?")).collect();
        let rtf = format!(
            r#"{{\rtf1\ansi\uc1{{\field{{\*\fldinst{{HYPERLINK "http://example.com" \\o "Say \\"hi\\" a\{{b\}}\\\\c \u233? {cjk}"}}}}{{\fldrslt{{link}}}}}}\par}}"#
        );
        let want = "Say \"hi\" a{b}\\c \u{e9} \u{65e5}\u{672c}";
        let d = import(rtf.as_bytes()).unwrap();
        assert_eq!(runs(&d)[0].2.as_deref(), Some(want));
        let out = export(&d);
        assert!(out.contains(r#"\\o "Say \\"hi\\" a\{b\}\\\\c "#), "{out}");
        assert_eq!(runs(&import(out.as_bytes()).unwrap())[0].2.as_deref(), Some(want));
    }

    #[test]
    fn plain_inside_the_result_keeps_the_screen_tip() {
        let rtf = br#"{\rtf1\ansi{\field{\*\fldinst{HYPERLINK "http://example.com" \\o "tip"}}{\fldrslt{\plain link}}}\par}"#;
        let d = import(rtf).unwrap();
        assert_eq!(runs(&d)[0], ("link".into(), Some("http://example.com".into()), Some("tip".into())));
    }

    #[test]
    fn a_link_written_as_plain_text_has_no_screen_tip() {
        let rtf = br#"{\rtf1\ansi{\field{\*\fldinst{HYPERLINK "javascript:alert(1)" \\o "tip"}}{\fldrslt{link}}}\par}"#;
        let out = export(&import(rtf).unwrap());
        assert!(!out.contains("HYPERLINK") && !out.contains("tip"), "{out}");
    }
}

#[cfg(test)]
mod jexpand_scope_tests {
    use super::super::import;

    /// `\jexpand` in a style, a header or a footnote is not the document's own word.
    #[test]
    fn jexpand_outside_the_document_formatting_does_not_count() {
        for rtf in [
            r"{\rtf1\ansi{\stylesheet{\s0\jexpand Normal;}}\pard Text.\par}",
            r"{\rtf1\ansi{\header\jexpand\pard Head\par}\pard Text.\par}",
            r"{\rtf1\ansi\pard Text{\footnote\jexpand\pard Note\par}.\par}",
        ] {
            assert!(import(rtf.as_bytes()).unwrap().settings.rtf_justification, "{rtf}");
        }
    }

    /// Word opens every RTF file with `w:balanceSingleByteDoubleByteWidth` and
    /// `w:useWord97LineBreakRules` on, `\jexpand` or not, so its proportional fonts don't squeeze.
    #[test]
    fn rtf_documents_turn_on_the_sbcs_dbcs_and_word97_pair() {
        for rtf in [r"{\rtf1\ansi\jexpand\pard Text.\par}", r"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\pard\f0 Text.\par}"] {
            let d = import(rtf.as_bytes()).unwrap();
            assert!(d.settings.balance_sbcs_dbcs_width && d.settings.use_word97_line_break_rules, "{rtf}");
            assert!(!d.settings.squeezes_proportional_spaces(), "{rtf}");
        }
    }
}
