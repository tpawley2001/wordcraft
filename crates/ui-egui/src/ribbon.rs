//! The ribbon: tab strip and every tab's groups. Each control runs a command by id.

use egui::{Align2, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value, json};

use crate::colors::{Remember, Target};
use crate::options::MeasureExt;
use crate::theme::{Tokens, medium, regular, semibold};
use crate::widgets::{CONTENT_H, LABEL_H, big, big_toggle, focus_ring, focus_ring_with, group, menu_button, small, split};
use crate::{WordApp, icons};

mod arrange;
mod charts;
mod common;
mod design;
mod draw;
mod header_footer;
mod home;
mod insert;
mod language;
mod layout;
mod mailings;
mod picture;
mod references;
mod review;
mod shape;
mod table;
mod tabs;
#[cfg(test)]
mod tests_header_footer_states;
#[cfg(test)]
mod tests_header_footer_tab;
mod typography;
mod underline;
mod view;

#[cfg(test)]
use arrange::align_menu;
pub(crate) use arrange::{BRING_ITEMS, SEND_ITEMS, order_items, wrap_style_value, wrap_text_items};
use charts::{chart_design, smart_art_design};
pub(crate) use common::mi;
pub(crate) use common::size_menu;
pub(crate) use common::weight_menu;
use common::{custom_groups, edge_cue};
use design::design;
#[cfg(test)]
use design::style_set_box;
use draw::draw;
pub(crate) use home::applied_border;
use home::home;
#[cfg(test)]
use home::painter_double_click;
use insert::insert;
#[cfg(test)]
pub(crate) use language::PROOFING_LANGUAGES;
#[cfg(test)]
pub(crate) use language::all_languages;
#[cfg(test)]
use language::language_checks;
#[cfg(test)]
pub(crate) use language::short_languages;
pub(crate) use language::sort_key;
pub(crate) use language::{
    caret_lang_tag, caret_language, caret_language_proofed, caret_missing_dictionary, caret_no_proof, caret_unreadable_dictionary, language_menu,
};
pub(crate) use language::{display_name, language_list, language_name, same_language, tag_for_pack};
use layout::layout;
// File › Print offers the same Margins list as the Layout tab.
pub(crate) use layout::margins_items;
#[cfg(test)]
use layout::{columns_items, orientation_items};
use mailings::mailings;
use picture::picture_format;
use references::{references, zotero};
use review::{developer, help, review};
use shape::shape_format;
pub(crate) use shape::{EFFECT_MENUS, glow_items, reflection_items, shadow_items, soft_edge_items};
#[cfg(test)]
pub(crate) use shape::{effect_submenu, gradient_menu};
pub(crate) use table::border_styles_gallery;
use table::{table_design, table_layout};
#[cfg(test)]
use tabs::MIN_TAB_W;
use tabs::{
    CONTENT_SWITCH_SLIDE, MORE_TABS_W, TAB_ENTRY_SECS, TAB_ENTRY_SLIDE, ease_out_cubic, note_contextual_tabs, reading_toolbar, slide_underline,
    tab_content_entry, tab_entry,
};
pub use tabs::{
    StripPlan, TABS, TabSpec, contextual_tabs, fit_tabs, has_chart_selected, has_picture_selected, has_shape_selected, has_smart_art_selected,
    in_table_public, plan_strip, resolve_tab,
};
#[cfg(test)]
use underline::{UNDERLINE_STYLES, underline_menu};
use view::{immersive_reader, outlining, view};

/// The tabs the ribbon shows, in order: File, the user's visible tabs in their order (Customize
/// Ribbon), then the contextual ones (the Outlining tab right after File). Keytips' slim-bar
/// badges use the same list, so a tab hidden in Customize Ribbon has no badge anywhere (#1678).
pub(crate) fn visible_tabs(user_tabs: &[wordcraft_engine::ribbon::TabEntry], session: &wordcraft_engine::Session) -> Vec<(String, bool)> {
    let mut tabs: Vec<(String, bool)> = vec![("File".to_string(), false)];
    tabs.extend(user_tabs.iter().filter(|e| !e.hidden).map(|e| (e.name.clone(), e.custom)));
    for ct in contextual_tabs(session) {
        if ct == "Outlining" || ct == "Immersive Reader" {
            tabs.insert(1.min(tabs.len()), (ct.to_string(), false));
        } else if !tabs.iter().any(|(n, _)| n == ct) {
            tabs.push((ct.to_string(), false));
        }
    }
    tabs
}

/// Draws the Read toolbar or the full ribbon, switching to and from the contextual Equation and
/// Outlining tabs and showing the available tab strip.
pub fn show(app: &mut WordApp, ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    if app.session.view.read_mode {
        reading_toolbar(app, ui, t);
        return;
    }
    // Editing an equation brings up the Equation tab; leaving it goes back.
    if app.session.math.is_some() {
        if app.equation_prev_tab.is_none() {
            app.equation_prev_tab = Some(app.ui.tab.clone());
            app.ui.tab = "Equation".into();
        }
    } else if let Some(prev) = app.equation_prev_tab.take()
        && app.ui.tab == "Equation"
    {
        app.ui.tab = prev;
    }
    // Editing a header or footer brings up the Header & Footer tab; leaving it goes back to the
    // tab that was showing.
    let hf_prev_id = egui::Id::unique("header_footer_prev_tab");
    let hf_prev: Option<String> = ui.ctx().data(|d| d.get_temp(hf_prev_id));
    if app.session.in_header_footer() {
        if hf_prev.is_none() {
            ui.ctx().data_mut(|d| d.insert_temp(hf_prev_id, app.ui.tab.clone()));
            app.ui.tab = "Header & Footer".into();
        }
    } else if let Some(prev) = hf_prev {
        ui.ctx().data_mut(|d| d.remove::<String>(hf_prev_id));
        if app.ui.tab == "Header & Footer" {
            app.ui.tab = prev;
        }
    }
    // Outline view brings up the Outlining tab; closing it goes back.
    if app.session.view.mode == wordcraft_layout::ViewMode::Outline {
        if app.outline_prev_tab.is_none() {
            app.outline_prev_tab = Some(app.ui.tab.clone());
            app.ui.tab = "Outlining".into();
        }
    } else if let Some(prev) = app.outline_prev_tab.take()
        && app.ui.tab == "Outlining"
    {
        app.ui.tab = prev;
    }
    // Opening Immersive Reader brings up its tab; closing it goes back to the tab before.
    let prev_id = egui::Id::unique("immersive_prev_tab");
    let prev: Option<String> = ui.ctx().data(|d| d.get_temp(prev_id));
    if app.session.view.immersive {
        if prev.is_none() {
            ui.ctx().data_mut(|d| d.insert_temp(prev_id, app.ui.tab.clone()));
            app.ui.tab = "Immersive Reader".into();
        }
    } else if let Some(prev) = prev {
        ui.ctx().data_mut(|d| d.remove::<String>(prev_id));
        if app.ui.tab == "Immersive Reader" {
            app.ui.tab = prev;
        }
    }
    // The tabs shown: File, the user's tabs in their order (Customize Ribbon, #379), then the
    // contextual ones (the Outlining tab right after File). A contextual tab (Table, Picture
    // Format) may be stored while the selection moved away, and a tab may have been hidden.
    let user_tabs = app.session.ribbon.tabs().into_owned();
    let mut tabs = visible_tabs(&user_tabs, &app.session);
    {
        let names: Vec<&str> = tabs.iter().map(|(n, _)| n.as_str()).collect();
        let next = resolve_tab(&app.ui.tab, &names);
        let next = if names.contains(&next) { next } else { names.iter().copied().find(|n| *n != "File").unwrap_or(next) };
        if next != app.ui.tab {
            app.ui.tab = next.to_string();
        }
    }
    let (now, animate) = (ui.input(|i| i.time), app.animations_on());
    let leaving = {
        let user_names: Vec<&str> = user_tabs.iter().filter(|e| e.custom).map(|e| e.name.as_str()).collect();
        let contextual: Vec<(&str, usize)> = tabs
            .iter()
            .enumerate()
            .map(|(i, (n, _))| (n.as_str(), i))
            .filter(|(n, _)| wordcraft_engine::ribbon::CONTEXTUAL_TABS.contains(n) && !user_names.contains(n))
            .collect();
        note_contextual_tabs(ui.ctx(), &contextual, now, animate)
    };
    // A tab that just left stays in its former slot while it slides and fades away.
    let ghosts: Vec<(String, usize, f64)> = leaving.iter().filter(|(n, ..)| !tabs.iter().any(|(t, _)| t == n)).cloned().collect();
    if !ghosts.is_empty() {
        ui.ctx().request_repaint();
    }
    for (name, at, _) in &ghosts {
        tabs.insert((*at).min(tabs.len()), (name.clone(), false));
    }
    // Tab strip.
    let strip = egui::Panel::top("tabs")
        .exact_size(30.0)
        .frame(egui::Frame::NONE.fill(t.tab_strip).inner_margin(egui::Margin { left: 8, right: 10, top: 0, bottom: 0 }))
        .show(ui, |ui| {
            // The tab strip sits on the navy band, like the title bar; its menus don't.
            let _band = crate::theme::on_band();
            let t = Tokens::get(ui.ctx());
            crate::rtl::root(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                    // Share, Editing mode and Comments keep their room; the tabs get what is left of it
                    // (#897, #2026), and the buttons give up their labels before a tab is drawn over them.
                    let share = tl!("Share");
                    let editing_label = if app.session.doc.settings.track_changes { tl!("Reviewing") } else { tl!("Editing") };
                    let comments = tl!("Comments");
                    let share_w = ui.ctx().fonts_mut(|f| f.layout_no_wrap(share.to_string(), medium(12.0), t.text).size().x);
                    let spaced = |w: f32| w + 2.0;
                    let button_widths = |level: usize| -> f32 {
                        let labels = level == 0;
                        let share_full = (share_w + 36.0).max(74.0);
                        let share_button = if level < 2 { share_full } else { 30.0 };
                        let editing = crate::widgets::icon_text_button_width(ui, editing_label, regular(12.0), true, labels);
                        let comment = crate::widgets::icon_text_button_width(ui, comments, regular(12.0), false, labels);
                        // The gaps (6 + 4 + 8) and the strip's margin.
                        spaced(share_button) + spaced(editing) + spaced(comment) + 18.0 + 12.0
                    };
                    let button_levels = [button_widths(0), button_widths(1), button_widths(2)];
                    let labels: Vec<&str> = tabs.iter().map(|(tab, custom)| if *custom { tab.as_str() } else { tl!(tab) }).collect();
                    let specs: Vec<TabSpec> = tabs
                        .iter()
                        .zip(&labels)
                        .map(|((tab, custom), shown)| TabSpec {
                            text_w: ui.ctx().fonts_mut(|f| f.layout_no_wrap(shown.to_string(), medium(12.5), t.text).size().x),
                            file: tab == "File",
                            active: *tab == app.ui.tab,
                            contextual: !custom && wordcraft_engine::ribbon::CONTEXTUAL_TABS.contains(&tab.as_str()),
                        })
                        .collect();
                    let plan = plan_strip(&specs, button_levels, ui.available_width(), MORE_TABS_W + 2.0);
                    ui.with_layout(crate::rtl::far_side(ui, egui::Align::Center), |ui| {
                        // No document open (#1129): nothing to share, edit or comment on — but only
                        // these buttons. Disabling the whole line took the tab strip with it: the
                        // tabs took clicks that did nothing, so the empty window had no way back to
                        // the Start screen (#3045).
                        ui.add_enabled_ui(app.has_document(), |ui| {
                            let (share_size, share_text) =
                                if plan.buttons < 2 { (((share_w + 36.0).max(74.0), 24.0), true) } else { ((30.0, 24.0), false) };
                            let (r, resp) = ui.allocate_exact_size(vec2(share_size.0, share_size.1), Sense::click());
                            ui.painter().rect_filled(r, 4.0, if resp.hovered() { t.accent_hover } else { t.accent });
                            // Outside the accent fill.
                            focus_ring_with(ui, r.expand(3.0), &resp, 7, t.focus);
                            let rtl = crate::rtl::on();
                            let icon_x = if share_text { crate::rtl::lead_x(rtl, r, 14.0) } else { r.center().x };
                            icons::paint(
                                ui.painter(),
                                Rect::from_center_size(pos2(icon_x, r.center().y), vec2(14.0, 14.0)),
                                "share",
                                t.on_accent,
                                t.on_accent,
                            );
                            if share_text {
                                ui.painter().text(
                                    pos2(crate::rtl::lead_x(rtl, r, 26.0), r.center().y),
                                    crate::rtl::lead_center(rtl),
                                    share,
                                    medium(12.0),
                                    t.on_accent,
                                );
                            }
                            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, share));
                            if resp.on_hover_text(tl!("Export a copy to share (PDF, Word document)")).clicked() {
                                let _ = app.run("ui.backstage", json!({"value": true, "page": "export"}));
                            }
                            ui.add_space(6.0);
                            let track = app.session.doc.settings.track_changes;
                            // Framed parchment buttons on the band: drawn with the ordinary palette.
                            let mode = crate::theme::off_band(|| {
                                if plan.buttons == 0 {
                                    crate::widgets::icon_text_menu_button(ui, "pencil", editing_label, regular(12.0))
                                } else {
                                    crate::widgets::icon_only_button(ui, "pencil", editing_label, regular(12.0), true)
                                }
                            });
                            crate::theme::off_band(|| {
                                crate::rtl::menu(&mode).show(|ui| {
                                    if ui.selectable_label(!track, tl!(tl!("Editing — edit the document directly"))).clicked() {
                                        let _ = app.run("review.trackChanges", json!({"value": false}));
                                        ui.close();
                                    }
                                    if ui.selectable_label(track, tl!(tl!("Reviewing — edits become suggestions"))).clicked() {
                                        let _ = app.run("review.trackChanges", json!({"value": true}));
                                        ui.close();
                                    }
                                })
                            });
                            ui.add_space(4.0);
                            let comments_button = crate::theme::off_band(|| {
                                if plan.buttons == 0 {
                                    crate::widgets::icon_text_button(ui, "comment", comments, regular(12.0))
                                } else {
                                    crate::widgets::icon_only_button(ui, "comment", comments, regular(12.0), false)
                                }
                            });
                            if comments_button.clicked() {
                                let _ = app.run("view.commentsPane", json!({}));
                            }
                        });
                        ui.add_space(8.0);
                        // The tabs fill the room left of the cluster, from the side reading starts from.
                        // (By language: this row sits in the far-side cluster's layout, which fills from the other end.)
                        let tabs_layout = if crate::rtl::on() {
                            egui::Layout::right_to_left(egui::Align::Center)
                        } else {
                            egui::Layout::left_to_right(egui::Align::Center)
                        };
                        ui.with_layout(tabs_layout, |ui| {
                            // The tabs that don't fit go into a » menu at the end of the strip (#897, #2026).
                            for (i, ((tab, custom), _)) in tabs
                                .iter()
                                .zip(&plan.fits)
                                .enumerate()
                                .filter(|(_, ((tab, _), fits))| **fits || ghosts.iter().any(|(n, ..)| n == tab))
                            {
                                let (tab, custom) = (tab.as_str(), *custom);
                                let contextual = !custom && wordcraft_engine::ribbon::CONTEXTUAL_TABS.contains(&tab);
                                // A custom tab's name is the user's own text: shown as typed.
                                let shown = if custom { tab } else { tl!(tab) };
                                let w = plan.widths.get(i).copied().unwrap_or(0.0) - 2.0;
                                let cut = specs.get(i).is_some_and(|sp| sp.text_w + plan.pad > w + 0.5);
                                let ghost = ghosts.iter().find(|(n, ..)| n == tab);
                                let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), if ghost.is_some() { Sense::hover() } else { Sense::click() });
                                if app.ui.keytips == crate::keytips::Phase::Tabs && ghost.is_none() {
                                    crate::keytips::record_tab(r, tab, &app.ui.keytip_prefix, &mut app.keytip_rects);
                                } else if app.ui.keytips == crate::keytips::Phase::Legacy && ghost.is_none() {
                                    // Every tab: they only place the legacy keys' hint (#1697).
                                    crate::keytips::record_tab(r, tab, "", &mut app.keytip_rects);
                                }
                                // A minimized ribbon shows no tab as active (Word), until a tab is clicked.
                                let active = app.ui.tab == tab && !app.ui.backstage && !app.ui.ribbon_collapsed;
                                if ghost.is_none() {
                                    // F6 brings the keyboard to the selected tab (the first one shown when the
                                    // selected tab sits in the More tabs menu).
                                    crate::panes::note_f6_target(app, ui.ctx(), crate::panes::F6Stop::Ribbon, resp.id, active);
                                }
                                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, shown));
                                let hover = ui.ctx().animate_bool_responsive(resp.id.with("hover"), resp.hovered() && !active && ghost.is_none());
                                if hover > 0.0 {
                                    ui.painter().rect_filled(
                                        r.shrink2(vec2(0.0, 4.0)),
                                        4.0,
                                        egui::Color32::TRANSPARENT.lerp_to_gamma(t.hover, hover),
                                    );
                                }
                                focus_ring(ui, r.shrink2(vec2(0.0, 4.0)), &resp, &t);
                                // Entering and departing contextual tabs move and fade without changing layout.
                                let entry = match ghost {
                                    Some((_, _, left)) => {
                                        ui.ctx().request_repaint();
                                        1.0 - ease_out_cubic(((now - left) / TAB_ENTRY_SECS) as f32)
                                    }
                                    None if contextual => tab_entry(ui.ctx(), tab, now, animate),
                                    None => 1.0,
                                };
                                let shift = vec2(-(1.0 - entry) * TAB_ENTRY_SLIDE, 0.0);
                                let color = (if contextual || active { t.accent_text } else { t.text }).gamma_multiply(entry);
                                if cut {
                                    let mut job = egui::text::LayoutJob::single_section(
                                        shown.to_string(),
                                        egui::text::TextFormat::simple(if active { semibold(12.5) } else { medium(12.5) }, color),
                                    );
                                    job.wrap = egui::text::TextWrapping {
                                        max_width: (w - plan.pad).max(1.0),
                                        max_rows: 1,
                                        break_anywhere: true,
                                        overflow_character: Some('…'),
                                    };
                                    let galley = ui.painter().layout_job(job);
                                    ui.painter().galley(r.center() + shift - galley.size() / 2.0, galley, color);
                                } else {
                                    ui.painter().text(
                                        r.center() + shift,
                                        Align2::CENTER_CENTER,
                                        shown,
                                        if active { semibold(12.5) } else { medium(12.5) },
                                        color,
                                    );
                                }
                                let resp = if cut && ghost.is_none() { resp.on_hover_text(shown) } else { resp };
                                if active {
                                    let u = Rect::from_center_size(pos2(r.center().x + shift.x, r.max.y - 2.0), vec2(w - 16.0, 3.0));
                                    slide_underline(ui, tab, u, t.accent.gamma_multiply(entry), now, animate);
                                }
                                if resp.clicked() {
                                    let _ = app.run("ui.tab", json!({"tab": tab}));
                                }
                                if resp.double_clicked() && tab != "File" {
                                    let _ = app.run("ui.collapseRibbon", json!({}));
                                }
                                if ghost.is_none() {
                                    crate::theme::off_band(|| resp.context_menu(|ui| crate::widgets::customize_menu_items(ui, app)));
                                }
                            }
                            let left_out: Vec<(&str, &str)> = tabs
                                .iter()
                                .zip(&labels)
                                .zip(&plan.fits)
                                .filter(|(((tab, _), _), fits)| !**fits && !ghosts.iter().any(|(n, ..)| n == tab))
                                .map(|(((tab, _), shown), _)| (tab.as_str(), *shown))
                                .collect();
                            if !left_out.is_empty() {
                                let (r, resp) = ui.allocate_exact_size(vec2(MORE_TABS_W, 30.0), Sense::click());
                                let hover = ui.ctx().animate_bool_responsive(resp.id.with("hover"), resp.hovered());
                                if hover > 0.0 {
                                    ui.painter().rect_filled(
                                        r.shrink2(vec2(0.0, 4.0)),
                                        4.0,
                                        egui::Color32::TRANSPARENT.lerp_to_gamma(t.hover, hover),
                                    );
                                }
                                focus_ring(ui, r.shrink2(vec2(0.0, 4.0)), &resp, &t);
                                // The active tab is in the menu: the button says so.
                                let holds_active = !app.ui.ribbon_collapsed && left_out.iter().any(|(tab, _)| *tab == app.ui.tab);
                                ui.painter().text(
                                    r.center(),
                                    Align2::CENTER_CENTER,
                                    "»",
                                    medium(12.5),
                                    if holds_active { t.accent_text } else { t.text },
                                );
                                // "»" means nothing read aloud: the button says what it holds.
                                let more = tl!("More tabs");
                                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, more));
                                let resp = resp.on_hover_text(more);
                                crate::theme::off_band(|| {
                                    crate::rtl::menu(&resp).show(|ui| {
                                        for (tab, shown) in left_out {
                                            if ui.selectable_label(!app.ui.ribbon_collapsed && app.ui.tab == tab, shown).clicked() {
                                                let _ = app.run("ui.tab", json!({"tab": tab}));
                                                ui.close();
                                            }
                                        }
                                    })
                                });
                            }
                        });
                    });
                });
            })
        });
    crate::panes::note_f6_area(app, ui.ctx(), crate::panes::F6Stop::Ribbon, strip.response.rect);
    // The tab strip is laid out, so keytips can hang their tab badges on it (a collapsed ribbon
    // still shows the strip). Keytips check this to decide where their badges go.
    app.ribbon_tabs_shown = true;
    if app.ui.ribbon_collapsed {
        return;
    }
    let body = egui::Panel::top("ribbon")
        .exact_size(CONTENT_H + LABEL_H + 10.0)
        .frame(
            egui::Frame::NONE.fill(t.ribbon).inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 4 }).stroke(Stroke::new(1.0, t.border)),
        )
        .show(ui, |ui| {
            // Bring newly selected ribbon content in from the side of its tab.
            let index = tabs.iter().position(|(name, _)| name == &app.ui.tab).unwrap_or(0);
            let (settled, direction) = tab_content_entry(ui.ctx(), &app.ui.tab, index, now, animate);
            let shift = vec2(direction * (1.0 - settled) * CONTENT_SWITCH_SLIDE, 0.0);
            let mut shifted = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect().translate(shift)).layout(*ui.layout()));
            shifted.set_opacity(0.2 + 0.8 * settled);
            let ui = &mut shifted;
            // Right-click on the ribbon (outside a button): Customize Ribbon. Registered first, so
            // the buttons drawn over it keep their own clicks.
            // No document open (#1129): every command is greyed out but Help's.
            if !app.has_document() && app.ui.tab != "Help" {
                ui.disable();
            }
            let bg = ui.interact(ui.max_rect(), ui.scope_id().with("ribbon_background"), Sense::click());
            crate::rtl::context_menu(&bg, |ui| crate::rtl::root(ui, |ui| crate::widgets::customize_menu_items(ui, app)));
            let entry = user_tabs.iter().find(|e| e.name == app.ui.tab);
            crate::ribbon_fit::begin(ui.ctx(), &app.ui.tab, ui.available_width() - 4.0);
            // 0.37 keeps the scroll offset private: an edge-chevron click leaves a one-frame
            // request here and the next scroll area is built at that offset.
            let pending_id = ui.scope_id().with("ribbon_scroll_pending");
            let pending = ui.data(|d| d.get_temp::<f32>(pending_id));
            // Right to left, the groups start at the right edge. A scroll area's content is
            // unbounded, so the row gets a width: the view's, or last frame's content if wider.
            // The scroll position is kept as a distance from the right, where reading starts.
            let rtl = crate::rtl::on();
            let view_w = ui.available_width();
            let row_id = ui.scope_id().with(("ribbon_row", app.ui.tab.as_str()));
            let (content_w, from_right, last_over) = ui.data(|d| d.get_temp::<(f32, f32, f32)>(row_id)).unwrap_or((0.0, 0.0, 0.0));
            let row_w = content_w.max(view_w);
            let set_offset = (last_over - from_right).max(0.0);
            let mut area = egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
            if rtl {
                area = area.horizontal_scroll_offset(set_offset);
            } else if let Some(x) = pending {
                area = area.horizontal_scroll_offset(x);
            }
            let mut measured = 0.0;
            let scroll = area.show(ui, |ui| {
                let size = vec2(if rtl { row_w } else { ui.available_size_before_wrap().x }, ui.available_size_before_wrap().y);
                let body = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                    match entry {
                        // Every tab hidden: nothing to show.
                        Some(e) if e.hidden => return,
                        Some(e) if e.custom => return custom_groups(app, ui, &e.groups),
                        _ => {}
                    }
                    match app.ui.tab.as_str() {
                        "Home" => home(app, ui),
                        "Insert" => insert(app, ui),
                        "Draw" => draw(app, ui),
                        "Design" => design(app, ui),
                        "Layout" => layout(app, ui),
                        "References" => references(app, ui),
                        "Mailings" => mailings(app, ui),
                        "Review" => review(app, ui),
                        "View" => view(app, ui),
                        "Developer" => developer(app, ui),
                        "Zotero" => zotero(app, ui),
                        "Help" => help(app, ui),
                        "Table Design" => table_design(app, ui),
                        "Table Layout" => table_layout(app, ui),
                        "Equation" if app.session.math.is_some() => crate::equation_tab::show(app, ui),
                        "Picture Format" => picture_format(app, ui),
                        "Shape Format" => shape_format(app, ui),
                        "SmartArt Design" => smart_art_design(app, ui),
                        "Outlining" => outlining(app, ui),
                        "Immersive Reader" => immersive_reader(app, ui),
                        "Chart Design" => chart_design(app, ui),
                        "Header & Footer" => header_footer::header_footer(app, ui),
                        _ => home(app, ui),
                    }
                    if let Some(e) = entry {
                        custom_groups(app, ui, &e.groups);
                    }
                };
                if rtl {
                    measured = ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Min), body).response.rect.width();
                } else {
                    crate::rtl::horizontal_top(ui, body);
                }
            });
            if rtl {
                let over = (scroll.content_size.x - scroll.inner_rect.width()).max(0.0);
                // Only the user's own scrolling moves the remembered distance: while the width
                // is still settling, the offset set above lags a frame behind.
                let scrolled = (scroll.state.clamped_offset().x - set_offset).abs() > 0.5 && set_offset <= over;
                let from_right = if scrolled { (over - scroll.state.clamped_offset().x).max(0.0) } else { from_right.min(over) };
                ui.data_mut(|d| d.insert_temp(row_id, (measured, from_right, over)));
                if (over - last_over).abs() > 0.5 {
                    ui.ctx().request_repaint();
                }
            }
            if pending.is_some() {
                let _ = ui.data_mut(|d| d.remove_temp::<f32>(pending_id));
            }
            crate::ribbon_fit::end(ui.ctx());
            // The bar is hidden, so a row wider than the window would be clipped with no sign. Edge chevrons show
            // where more is and scroll it on click. Every command also stays reachable through Search Commands.
            let r = scroll.inner_rect;
            let overflow = scroll.content_size.x - r.width();
            let offset = scroll.state.clamped_offset().x;
            let step = 160.0;
            let mut next = None;
            if offset > 1.0 {
                let left = Rect::from_min_max(r.left_top(), pos2(r.left() + 18.0, r.bottom()));
                if edge_cue(ui, left, "‹", tl!("Scroll ribbon left"), &t) {
                    next = Some(offset - step);
                }
            }
            if overflow - offset > 1.0 {
                let right = Rect::from_min_max(pos2(r.right() - 18.0, r.top()), r.right_bottom());
                if edge_cue(ui, right, "›", tl!("Scroll ribbon right"), &t) {
                    next = Some(offset + step);
                }
            }
            if let Some(x) = next {
                let x = x.clamp(0.0, overflow.max(0.0));
                if rtl {
                    ui.data_mut(|d| d.insert_temp(row_id, (measured, (overflow - x).max(0.0), overflow.max(0.0))));
                }
                ui.data_mut(|d| d.insert_temp(pending_id, x));
                ui.ctx().request_repaint();
            }
        });
    crate::panes::note_f6_area(app, ui.ctx(), crate::panes::F6Stop::Ribbon, body.response.rect);
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_add_text_menu;
#[cfg(test)]
mod tests_align_menu;
#[cfg(test)]
mod tests_align_menu_states;
#[cfg(test)]
mod tests_bibliography_menu;
#[cfg(test)]
mod tests_citation_menu;
#[cfg(test)]
mod tests_cover_bib_galleries;
#[cfg(test)]
mod tests_eraser_menu;
#[cfg(test)]
mod tests_glow_variations;
#[cfg(test)]
mod tests_inner_shadow_menu;
#[cfg(test)]
mod tests_line_numbers_menu;
#[cfg(test)]
mod tests_link_menu;
#[cfg(test)]
mod tests_mail_merge_wizard;
#[cfg(test)]
mod tests_merge_field_menu;
#[cfg(test)]
mod tests_page_number_menu;
#[cfg(test)]
mod tests_perspective_shadow;
#[cfg(test)]
mod tests_quick_tables;
#[cfg(test)]
mod tests_review_menus;
#[cfg(test)]
mod tests_select_menu;
#[cfg(test)]
mod tests_start_mail_merge_dialogs;
#[cfg(test)]
mod tests_toc_menu;
#[cfg(test)]
mod tests_typography_menu;
#[cfg(test)]
mod tests_update_labels;
