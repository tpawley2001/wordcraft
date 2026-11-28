//! Paragraph formatting, lists and styles (Home › Paragraph, Home › Styles).

use serde_json::{Value, json};
use std::sync::Arc;
use wordcraft_doc::collate::{SortKey, sort_key};
use wordcraft_doc::numbering::ListKind;
use wordcraft_doc::props::{Align, Border, BorderStyle, Borders, Kashida, LineSpacing, NumRef, ParaProps, Rgb, TabAlign, TabLeader, TabStop};
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{Block, CharProps, Pos};

use super::sel_result;
use crate::{CmdError, CmdResult, CommandSpec, Session, p};

mod format;
mod lists;
mod outline;
mod style_pane;
mod styles;
mod tabs_borders;
mod tools;

use format::{
    align, asian_typography, cancel_line_spacing, collapsed, cur, direction, hanging_indent, line_spacing, ls, remove_hanging, set_align, set_props,
    tog,
};
pub use format::{cur as selection_para, drop_direct_indents, fmt, indent, outdent};
pub(crate) use lists::restart_at;
pub use lists::{ListButtons, list_buttons, manage_list, style_description, touch_all};
use lists::{continue_numbering, continue_numbering_enabled, list, restart_numbering};
pub(crate) use outline::{ensure_heading_style, set_heading};
use outline::{move_paras, outline_step, sort};
use style_pane::{pane_list, pane_options};
use styles::{apply_style, apply_styles, create_style, delete_style, modify_style, reapply_prompt, set_visibility, style_id, update_to_match};
pub use tabs_borders::border_sides;
use tabs_borders::{borders, tabs};
use tools::{
    blank_between, convert_breaks, indent_to_spaces, remove_blank, remove_extra_spaces, remove_line_breaks, separate_paragraphs, spaces_to_indent,
    trim_leading,
};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("para.alignLeft", "Align Left", "Home › Paragraph", |s, _| align(s, Align::Left)).key("Mod+L"),
        CommandSpec::new("para.alignCenter", "Center", "Home › Paragraph", |s, _| align(s, Align::Center)).key("Mod+E"),
        CommandSpec::new("para.alignRight", "Align Right", "Home › Paragraph", |s, _| align(s, Align::Right)).key("Mod+R"),
        CommandSpec::new("para.justify", "Justify", "Home › Paragraph", |s, _| align(s, Align::Justify)).key("Mod+J"),
        CommandSpec::new("para.distribute", "Distributed", "Home › Paragraph", |s, _| align(s, Align::Distribute)).key("Mod+Shift+J"),
        CommandSpec::new("para.align", "Alignment", "Home › Paragraph", |s, v| {
            let (a, kashida) = match p::req_str(v, "value")? {
                "left" => (Align::Left, None),
                "center" => (Align::Center, None),
                "right" => (Align::Right, None),
                "justify" | "both" => (Align::Justify, None),
                // Arabic Justify Low, Medium and High: justified, stretching the letters' joins.
                "justifyLow" => (Align::Justify, Some(Kashida::Low)),
                "justifyMedium" => (Align::Justify, Some(Kashida::Medium)),
                "justifyHigh" => (Align::Justify, Some(Kashida::High)),
                "distribute" => (Align::Distribute, None),
                // Logical edges, whatever the paragraph's direction.
                "start" => return fmt(s, &|p| (p.align, p.kashida) = (Some(Align::Left), None)),
                "end" => return fmt(s, &|p| (p.align, p.kashida) = (Some(Align::Right), None)),
                x => return Err(CmdError::Params(format!("unknown alignment `{x}`"))),
            };
            // An explicit value sets it (no toggling back to the start edge like the buttons).
            set_align(s, a, kashida)
        })
        .params(
            r#"{"value": "left|center|right|justify|distribute (as seen on the page) | justifyLow|justifyMedium|justifyHigh (Arabic kashida justification) | start|end (reading direction)"}"#,
        ),
        CommandSpec::new("para.rtl", "Right-to-Left Text Direction", "Home › Paragraph", |s, v| direction(s, v, true))
            .params(r#"{"value"?: bool (false = left to right)}"#),
        CommandSpec::new("para.ltr", "Left-to-Right Text Direction", "Home › Paragraph", |s, v| direction(s, v, false))
            .params(r#"{"value"?: bool (false = right to left)}"#),
        // ⌘M minimizes the window on macOS; Word for Mac indents with Control+Shift+M.
        CommandSpec::new("para.indent", "Increase Indent", "Home › Paragraph", indent).key(super::mac_or("Ctrl+Shift+M", "Mod+M")),
        CommandSpec::new("para.outdent", "Decrease Indent", "Home › Paragraph", outdent).key("Mod+Shift+M"),
        CommandSpec::new("para.hangingIndent", "Hanging Indent", "Home › Paragraph › Paragraph", hanging_indent).key("Mod+T"),
        CommandSpec::new("para.removeHanging", "Reduce Hanging Indent", "Home › Paragraph › Paragraph", remove_hanging).key("Mod+Shift+T"),
        CommandSpec::new("para.indents", "Indents", "Layout › Paragraph", |s, v| {
            let (l, r, f) = (p::f32(v, "left"), p::f32(v, "right"), p::f32(v, "firstLine"));
            fmt(s, &|p| {
                if let Some(x) = l {
                    p.indent_left = Some(x.clamp(-1584.0, 1584.0));
                }
                if let Some(x) = r {
                    p.indent_right = Some(x.clamp(-1584.0, 1584.0));
                }
                if let Some(x) = f {
                    p.indent_first = Some(x.clamp(-1584.0, 1584.0));
                }
                p.cancel_char_indents(l.is_some(), r.is_some(), f.is_some());
            })
        })
        .params(r#"{"left"?: pt, "right"?: pt, "firstLine"?: pt (negative = hanging)}"#),
        CommandSpec::new("para.lineSpacing", "Line and Paragraph Spacing", "Home › Paragraph", line_spacing)
            .params(r#"{"value": number (multiple) } | {"atLeast": pt} | {"exactly": pt}"#),
        CommandSpec::new("para.single", "Single Spacing", "Home › Paragraph › Line Spacing", |s, _| ls(s, LineSpacing::Multiple(1.0))).key("Mod+1"),
        CommandSpec::new("para.double", "Double Spacing", "Home › Paragraph › Line Spacing", |s, _| ls(s, LineSpacing::Multiple(2.0))).key("Mod+2"),
        CommandSpec::new("para.oneAndHalf", "1.5 Line Spacing", "Home › Paragraph › Line Spacing", |s, _| ls(s, LineSpacing::Multiple(1.5))).key("Mod+5"),
        CommandSpec::new("para.spacing", "Paragraph Spacing", "Layout › Paragraph", |s, v| {
            let (b, a) = (p::f32(v, "before"), p::f32(v, "after"));
            let (b_auto, a_auto) = (p::bool(v, "beforeAuto"), p::bool(v, "afterAuto"));
            // A number replaces automatic spacing, as typing one in Word's Paragraph dialog does.
            let rp = cur(s);
            let b_auto = b_auto.or((b.is_some() && rp.before_auto).then_some(false));
            let a_auto = a_auto.or((a.is_some() && rp.after_auto).then_some(false));
            fmt(s, &|p| {
                if let Some(x) = b {
                    p.space_before = Some(x.clamp(0.0, 1584.0));
                }
                if let Some(x) = a {
                    p.space_after = Some(x.clamp(0.0, 1584.0));
                }
                if let Some(on) = b_auto {
                    p.space_before_auto = Some(on);
                }
                if let Some(on) = a_auto {
                    p.space_after_auto = Some(on);
                }
            })?;
            cancel_line_spacing(s, b.is_some(), a.is_some())
        })
        .params(r#"{"before"?: pt, "after"?: pt, "beforeAuto"?: bool, "afterAuto"?: bool (automatic, HTML-style spacing: 14 pt)}"#),
        CommandSpec::new("para.addSpaceBefore", "Add Space Before Paragraph", "Home › Paragraph › Line Spacing", |s, _| {
            let rp = cur(s);
            let has = rp.space_before > 0.0;
            fmt(s, &|p| {
                p.space_before = Some(if has { 0.0 } else { 12.0 });
                if rp.before_auto {
                    p.space_before_auto = Some(false);
                }
            })?;
            cancel_line_spacing(s, true, false)
        })
        .key("Mod+0"),
        CommandSpec::new("para.removeSpaceAfter", "Remove Space After Paragraph", "Home › Paragraph › Line Spacing", |s, _| {
            let rp = cur(s);
            let has = rp.space_after > 0.0;
            fmt(s, &|p| {
                p.space_after = Some(if has { 0.0 } else { 8.0 });
                if rp.after_auto {
                    p.space_after_auto = Some(false);
                }
            })?;
            cancel_line_spacing(s, false, true)
        }),
        // Back to the paragraph style: direct indents, spacing, alignment and a directly applied
        // bullet or number go (as in Word); the style and drop cap stay. A list the style
        // carries isn't stored on the paragraph, so it is untouched. ⌘Q quits on macOS, so Word for Mac uses ⌃Q.
        CommandSpec::new("para.reset", "Reset Paragraph Formatting", "Home › Paragraph", |s, _| {
            fmt(s, &|p| {
                *p = ParaProps {
                    style: p.style.take(),
                    drop_cap: p.drop_cap.take(),
                    drop_cap_margin: p.drop_cap_margin.take(),
                    drop_cap_distance: p.drop_cap_distance.take(),
                    drop_cap_font: p.drop_cap_font.take(),
                    drop_cap_sized: p.drop_cap_sized.take(),
                    ..Default::default()
                }
            })
        })
        .key(super::mac_or("Ctrl+Q", "Mod+Q")),
        CommandSpec::new("para.style", "Apply Style", "Home › Styles", apply_style).params(r#"{"style": string (name or id)}"#),
        CommandSpec::new("para.normal", "Normal Style", "Home › Styles", |s, _| apply_style(s, &json!({"style": "Normal"}))).key("Mod+Shift+N"),
        CommandSpec::new("para.heading1", "Heading 1", "Home › Styles", |s, _| apply_style(s, &json!({"style": "Heading1"}))).key("Mod+Alt+1"),
        CommandSpec::new("para.heading2", "Heading 2", "Home › Styles", |s, _| apply_style(s, &json!({"style": "Heading2"}))).key("Mod+Alt+2"),
        CommandSpec::new("para.heading3", "Heading 3", "Home › Styles", |s, _| apply_style(s, &json!({"style": "Heading3"}))).key("Mod+Alt+3"),
        CommandSpec::new("para.bullets", "Bullets", "Home › Paragraph", |s, v| list(s, v, ListKind::Bullet)).params(r#"{"kind"?: "bullet" | single char, "off"?: bool}"#).key("Mod+Shift+L"),
        CommandSpec::new("para.numbering", "Numbering", "Home › Paragraph", |s, v| list(s, v, ListKind::Numbered))
            .params(r#"{"kind"?: "numbered|numberedParen|outline|upperLetter|lowerLetter|lowerLetterDot|lowerRoman", "off"?: bool}"#),
        CommandSpec::new("para.multilevel", "Multilevel List", "Home › Paragraph", |s, v| list(s, v, ListKind::Legal)).params(r#"{"kind"?: "legal|outline"}"#),
        CommandSpec::new("para.listLevel", "Change List Level", "Home › Paragraph › Bullets", |s, v| {
            let lvl = p::u64(v, "level").unwrap_or(0).min(8) as u8;
            fmt(s, &|p| {
                if let Some(n) = p.numbering.as_mut() {
                    let moved = n.level != lvl;
                    n.level = lvl;
                    if moved {
                        format::drop_direct_indents(p);
                    }
                }
            })
        })
        .params(r#"{"level": 0-8}"#),
        CommandSpec::new("para.restartNumbering", "Restart at 1", "Home › Paragraph › Numbering", restart_numbering),
        CommandSpec::new("para.continueNumbering", "Continue Numbering", "Home › Paragraph › Numbering", continue_numbering).when(continue_numbering_enabled),
        CommandSpec::new("para.moveUp", "Move Paragraph Up", "Home › Paragraph", |s, _| move_paras(s, true))
            .key(if cfg!(target_os = "macos") { "Ctrl+Shift+Up" } else { "Alt+Shift+Up" }),
        CommandSpec::new("para.moveDown", "Move Paragraph Down", "Home › Paragraph", |s, _| move_paras(s, false))
            .key(if cfg!(target_os = "macos") { "Ctrl+Shift+Down" } else { "Alt+Shift+Down" }),
        CommandSpec::new("para.promote", "Promote", "Home › Paragraph", |s, _| outline_step(s, true))
            .key(if cfg!(target_os = "macos") { "Ctrl+Shift+Left" } else { "Alt+Shift+Left" }),
        CommandSpec::new("para.demote", "Demote", "Home › Paragraph", |s, _| outline_step(s, false))
            .key(if cfg!(target_os = "macos") { "Ctrl+Shift+Right" } else { "Alt+Shift+Right" }),
        CommandSpec::new("para.shading", "Shading", "Home › Paragraph", |s, v| {
            let c = p::str(v, "color").and_then(Rgb::parse);
            // Text selected within one paragraph is shaded itself, as in Word, so No Color takes
            // off a shading a file gave the text (#4685); a caret or paragraphs shade paragraphs.
            // `paragraph` (Borders and Shading › Apply to: Paragraph) shades the paragraphs anyway.
            if p::bool(v, "paragraph") != Some(true) {
                // As in Word, whole cells selected take the shading themselves, edge to edge,
                // rather than each paragraph inside the cell margins.
                if s.cell_range().is_some() {
                    return super::table::shade_cells(s, c);
                }
                if shades_text(s) {
                    let c = super::format::text_shade(s, c);
                    return super::format::apply(s, &|x| x.shading = c);
                }
            }
            fmt(s, &|p| p.shading = c)
        })
        .params(
            r#"{"color": "RRGGBB" | null, "paragraph"?: bool} (whole table cells selected: the cells are shaded, as table.shading; text selected inside one paragraph is shaded itself, as in Word; `paragraph: true` shades the paragraphs instead, as Borders and Shading › Apply to: Paragraph)"#,
        ),
        CommandSpec::new("para.borders", "Borders", "Home › Paragraph", borders).params(
            r#"{"kind": "bottom|top|left|right|none|all|outside|inside|horizontalLine", "width"?: pt, "color"?: "RRGGBB", "style"?: "single|double|dotted|dashed|thick|triple|dotDash|wave", "sides"?: Sides} where Sides = {"top"|"left"|"bottom"|"right"|"between": {"style"?, "width"?: pt, "color"?: "RRGGBB", "space"?: pt (0-31, distance from text)} | null}: exactly these sides (others off), instead of `kind`"#,
        ),
        CommandSpec::new("para.sort", "Sort", "Home › Paragraph", sort).params(r#"{"keys"?: [{"field"?: n, "type"?: "text|number|date", "descending"?: bool}] (1 to 3), "separator"?: "tab|comma|<one character>", "header"?: bool, "descending"?: bool, "caseSensitive"?: bool}"#),
        CommandSpec::new("para.keepNext", "Keep with Next", "Home › Paragraph › Line and Page Breaks", |s, v| tog(s, v, |p| p.keep_next, |p, b| p.keep_next = Some(b)))
            .params(r#"{"value"?: bool}"#),
        CommandSpec::new("para.keepLines", "Keep Lines Together", "Home › Paragraph › Line and Page Breaks", |s, v| tog(s, v, |p| p.keep_lines, |p, b| p.keep_lines = Some(b)))
            .params(r#"{"value"?: bool}"#),
        CommandSpec::new("para.pageBreakBefore", "Page Break Before", "Home › Paragraph › Line and Page Breaks", |s, v| {
            tog(s, v, |p| p.page_break_before, |p, b| p.page_break_before = Some(b))
        })
        .params(r#"{"value"?: bool}"#),
        CommandSpec::new("para.widowControl", "Widow/Orphan Control", "Home › Paragraph › Line and Page Breaks", |s, v| {
            tog(s, v, |p| p.widow_control, |p, b| p.widow_control = Some(b))
        })
        .params(r#"{"value"?: bool}"#),
        CommandSpec::new("para.asianTypography", "Asian Typography", "Home › Paragraph › Asian Typography", asian_typography).params(
            r#"{"kinsoku"?: bool (East Asian line-breaking rules), "wordWrap"?: bool (false: Latin words may break at any character), "overflowPunct"?: bool (hanging punctuation), "topLinePunct"?: bool (compress punctuation at the start of a line), "autoSpaceDE"?: bool (space between Asian and Latin text), "autoSpaceDN"?: bool (space between Asian text and numbers), "textAlignment"?: "top"|"center"|"baseline"|"bottom"|"auto" (how characters of different sizes line up on a line)} — values left out stay as they are; returns them at the caret"#,
        ),
        CommandSpec::new("para.tabs", "Tabs", "Home › Paragraph › Paragraph", tabs).params(
            r#"{"tabs"?: [TabStop] (replace the direct stops), "set"?: [TabStop], "clear"?: [pt], "clearAll"?: bool, "default"?: pt} where TabStop = {"pos": pt, "align"?: "left|center|right|decimal|bar", "leader"?: "none|dot|hyphen|underscore|middleDot"}"#,
        ),
        CommandSpec::new("para.outlineLevel", "Outline Level", "Home › Paragraph › Paragraph", |s, v| {
            let l = p::u64(v, "level").map(|x| x.min(9) as u8);
            fmt(s, &|p| p.outline_level = l)
        }),
        // The Paragraph dialog's "Collapsed by default" (#1745), greyed for body text.
        CommandSpec::new("para.collapsed", "Collapsed by default", "Home › Paragraph › Paragraph", collapsed)
            .params(r#"{"value"?: bool} — the selected headings (paragraphs with an outline level) hide what is under them, up to the next heading of their level or higher; toggles without `value`; body text is left alone"#)
            .when(|s| cur(s).outline_level.is_none().then_some("only headings (paragraphs with an outline level) collapse")),
        CommandSpec::new("para.set", "Set Paragraph Formatting", "Home › Paragraph › Paragraph", set_props).params(
            r#"{"props": ParaProps ("kashida": "low|medium|high"|null sets or clears the Arabic justification level on its own), "onPage"?: {"align"?: "left|center|right|justify|distribute", "left"?: pt, "right"?: pt} (alignment and indents as seen on the page: each paragraph's own direction, after `props`, says which edge is its start)}"#,
        ),
        CommandSpec::new("para.dialog", "Paragraph Settings", "Home › Paragraph", |s, _| {
            s.push_ui_request(json!({"open": "paragraph"}));
            sel_result(s)
        })
        .pure(),
        CommandSpec::new("styles.create", "Create a Style", "Home › Styles", create_style).params(r#"{"name": string, "basedOn"?: string, "fromSelection"?: bool}"#),
        CommandSpec::new("styles.modify", "Modify Style", "Home › Styles", modify_style).params(r#"{"style": string, "chr"?: CharProps, "para"?: ParaProps, "name"?: string, "next"?: string, "autoUpdate"?: bool (paragraph styles only: Automatically update)}"#),
        CommandSpec::new("styles.reapplyPrompt", "Prompt to update style", "Home › Styles", reapply_prompt)
            .params(r#"{"style": string (name or id)} — whether applying this paragraph style to the selection should first ask to update the style or reapply it (File › Options › Advanced › Prompt to update style on, every selected paragraph already in the style, not Normal, with direct formatting). Changes nothing. Returns {"prompt", "style", "name"}."#)
            .pure(),
        CommandSpec::new("styles.updateToMatch", "Update Style to Match Selection", "Home › Styles", update_to_match).params(r#"{"style"?: string}"#),
        CommandSpec::new("styles.delete", "Delete Style", "Home › Styles", delete_style).params(r#"{"style": string (name or id; custom styles only)}"#),
        CommandSpec::new("styles.manage", "Manage Styles", "Home › Styles", |s, v| {
            let sort = p::str(v, "sort").unwrap_or("recommended");
            if !matches!(sort, "recommended" | "alphabetical") {
                return Err(CmdError::Params(format!("unknown sort `{sort}` (recommended|alphabetical)")));
            }
            let list = manage_list(s, sort == "alphabetical");
            let sheet = &s.doc.styles;
            let selected = p::str(v, "style").and_then(|name| sheet.find(name)).or_else(|| {
                let state = super::format::state(s);
                state.get("style").and_then(Value::as_str).and_then(|name| sheet.find(name))
            });
            let selected = selected.map(|st| {
                // The list represents a linked pair by its paragraph style.
                if st.kind == StyleKind::Character
                    && let Some(paragraph) = st.linked.as_deref().and_then(|id| sheet.get(id))
                    && paragraph.kind == StyleKind::Paragraph
                    && paragraph.linked.as_deref() == Some(st.id.as_str())
                {
                    return &paragraph.id;
                }
                &st.id
            });
            let mut request = json!({"open": "manageStyles"});
            if let Some(id) = selected {
                request["style"] = json!(id);
            }
            s.push_ui_request(request);
            Ok(list)
        })
        .params(r#"{"style"?: string (name or id; defaults to the style at the caret), "sort"?: "recommended|alphabetical"} → [{id, name, type: "paragraph|character|linked|table", builtIn, inGallery, hidden, basedOn, priority, format, props: {chr: CharProps, para: ParaProps}}]"#)
        .pure(),
        CommandSpec::new("styles.paneOptions", "Style Pane Options", "Home › Styles › Styles Pane", pane_options).params(
            r#"{"show"?: "inUse|all", "sort"?: "alphabetical|recommended|font|basedOn|type"} → {"show", "sort"} (the options after the change; none given: a read)"#,
        ),
        CommandSpec::new("styles.paneList", "Styles Pane List", "Home › Styles › Styles Pane", pane_list)
            .params(r#"{} → [{"id", "name", "type": "paragraph|character|linked"}] (the styles the Styles pane shows, in its order)"#)
            .pure(),
        CommandSpec::new("styles.setVisibility", "Show or Hide Style", "Home › Styles", set_visibility)
            .params(r#"{"style": string, "gallery"?: bool (Styles gallery, w:qFormat), "hidden"?: bool (hidden from style lists, w:semiHidden)}"#),
        CommandSpec::new("styles.list", "Styles", "Home › Styles", |s, _| {
            Ok(Value::Array(
                s.doc.styles.styles.iter().map(|st| json!({"id": st.id, "name": st.name, "kind": st.kind, "quick": st.quick, "basedOn": st.based_on})).collect(),
            ))
        })
        .pure(),
        CommandSpec::new("styles.pane", "Styles Pane", "Home › Styles", |s, _| {
            s.view.styles_pane = !s.view.styles_pane;
            sel_result(s)
        })
        .key("Mod+Alt+Shift+S")
        .pure(),
        // Styles pane › Disable Linked Styles: a linked style then always applies as a paragraph
        // style, never as its character half on part of a paragraph.
        CommandSpec::new("styles.disableLinked", "Disable Linked Styles", "Home › Styles", |s, v| {
            let on = p::toggle(v, s.view.disable_linked_styles)?;
            s.view.disable_linked_styles = on;
            Ok(json!({"value": on}))
        })
        .params(r#"{"value"?: bool (missing: toggles)}"#)
        .pure(),
        CommandSpec::new("styles.apply", "Apply Styles", "Home › Styles", apply_styles)
            .params(r#"{"style"?: string (name or id)}"#)
            // On macOS ⌘⇧S is Save As, as in Word for Mac.
            .key(super::non_mac("Mod+Shift+S"))
            .pure(),
        CommandSpec::new("styles.addToGallery", "Add to Style Gallery", "Home › Styles", |s, v| {
            let id = style_id(s, p::req_str(v, "style")?)?;
            let on = p::switch(v, true)?;
            if let Some(st) = Arc::make_mut(&mut s.doc.styles).get_mut(&id) {
                st.quick = on;
            }
            sel_result(s)
        })
        .params(r#"{"style": string (name or id), "value"?: bool (default true)}"#),
        // Advanced paragraph tools (#5043, as in WPS Office): conversions and cleanup over the
        // selection, or the whole document with `scope: "all"`. One undo step per command.
        CommandSpec::new("para.convertBreaks", "Convert Line Breaks to Paragraphs", "Home › Paragraph › Paragraph Tools", convert_breaks)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.blankBetween", "Insert Blank Paragraphs Between", "Home › Paragraph › Paragraph Tools", blank_between)
            .params(r#"{"scope"?: "selection|all", "after"?: bool (also after the last paragraph)}"#),
        CommandSpec::new("para.separateParagraphs", "Separate Paragraphs", "Home › Paragraph › Paragraph Tools", separate_paragraphs)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.removeBlank", "Delete Blank Paragraphs", "Home › Paragraph › Paragraph Tools", remove_blank)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.trimLeadingSpaces", "Remove Leading Spaces", "Home › Paragraph › Paragraph Tools", trim_leading)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.removeExtraSpaces", "Remove Extra Spaces", "Home › Paragraph › Paragraph Tools", remove_extra_spaces)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.spacesToIndent", "Convert Spaces to Indentation", "Home › Paragraph › Paragraph Tools", spaces_to_indent)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.indentToSpaces", "Convert Indents to Spaces", "Home › Paragraph › Paragraph Tools", indent_to_spaces)
            .params(r#"{"scope"?: "selection|all"}"#),
        CommandSpec::new("para.removeLineBreaks", "Remove Line Breaks", "Home › Paragraph › Paragraph Tools", remove_line_breaks)
            .params(r#"{"scope"?: "selection|all"}"#),
    ]
}

/// Whether Shading applies to the selected text rather than to paragraphs: a selection inside one
/// paragraph, short of its mark. A selection reaching past the mark ends at the next paragraph's
/// start, so all of a paragraph's text is still text, except in the last paragraph of its story,
/// cell or box, where it stands for the paragraph with its mark. A selected picture, shape or text
/// box is its object character, not text (a field's object character is).
fn shades_text(s: &Session) -> bool {
    let (a, b) = s.sel.ordered();
    if a == b || a.story != b.story || a.path != b.path {
        return false;
    }
    let Some(p) = s.doc.para_at(&a) else { return false };
    if super::objects::object_selection(s).is_some() {
        return false;
    }
    let last = s.doc.next_para(a.story, &a.path).is_none_or(|q| q.parent() != a.path.parent());
    !(last && a.off == 0 && b.off >= p.len())
}
