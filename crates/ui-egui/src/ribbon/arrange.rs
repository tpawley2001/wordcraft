use super::common::{mi, mi_if};
use super::language::{mi_check, mi_check_if};
use super::{Ui, WordApp, json, menu_button};

#[cfg(test)]
mod tests_pictures_as;

/// Word's text wrapping styles in menu order: label, model value, `arrange.wrap` parameter.
pub(crate) const WRAP_STYLES: [(&str, wordcraft_doc::para::Wrap, &str); 7] = {
    use wordcraft_doc::para::Wrap;
    [
        ("In Line with Text", Wrap::Inline, "inline"),
        ("Square", Wrap::Square, "square"),
        ("Tight", Wrap::Tight, "tight"),
        ("Through", Wrap::Through, "through"),
        ("Top and Bottom", Wrap::TopAndBottom, "topAndBottom"),
        ("Behind Text", Wrap::BehindText, "behindText"),
        ("In Front of Text", Wrap::InFrontOfText, "inFrontOfText"),
    ]
};

/// The `arrange.wrap` value `v` names, or `None` when it names no wrapping style.
pub(crate) fn wrap_style_value(v: &str) -> Option<&'static str> {
    WRAP_STYLES.iter().map(|(_, _, value)| *value).find(|value| *value == v)
}

/// The Wrap Text menu for the selected picture, shape or text box, as the canvas context menu
/// shows it: [`wrap_style_items`], then Set as Default Layout.
pub(crate) fn wrap_text_items(ui: &mut Ui, app: &mut WordApp) {
    wrap_style_items(ui, app);
    ui.separator();
    set_as_default_layout(ui, app);
}

/// The seven styles (the current one checked), then Move with Text / Fix Position on Page for a
/// floating object.
fn wrap_style_items(ui: &mut Ui, app: &mut WordApp) {
    use wordcraft_engine::cmd::objects::{moves_with_text, selected};
    let state = selected(&app.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| (f.wrap, moves_with_text(f))));
    let wrap = state.map(|(w, _)| w);
    for (label, w, v) in WRAP_STYLES {
        mi_check(ui, app, label, wrap == Some(w), "arrange.wrap", json!({"wrap": v}));
    }
    ui.separator();
    // An inline object is neither: it's part of the text.
    let with_text = state.filter(|(w, _)| *w != wordcraft_doc::para::Wrap::Inline).map(|(_, m)| m);
    mi_check(ui, app, "Move with Text", with_text == Some(true), "arrange.moveWithText", json!({"value": true}));
    mi_check(ui, app, "Fix Position on Page", with_text == Some(false), "arrange.moveWithText", json!({"value": false}));
}

/// Bring Forward's menu: one place up, to the front of the floating objects, in front of the
/// text. The right-click menu's Bring to Front lists the same items, To Front first.
pub(crate) const BRING_ITEMS: [(&str, &str); 3] =
    [("Bring Forward", "arrange.bringForward"), ("Bring to Front", "arrange.bringToFront"), ("Bring in Front of Text", "arrange.bringInFrontOfText")];

/// Send Backward's menu, as [`BRING_ITEMS`].
pub(crate) const SEND_ITEMS: [(&str, &str); 3] =
    [("Send Backward", "arrange.sendBackward"), ("Send to Back", "arrange.sendToBack"), ("Send Behind Text", "arrange.sendBehindText")];

/// The items of a stacking-order menu, in `order` (indexes into `items`).
pub(crate) fn order_items(ui: &mut Ui, app: &mut WordApp, items: &[(&str, &str); 3], order: [usize; 3]) {
    for (label, id) in order.into_iter().filter_map(|i| items.get(i)) {
        mi(ui, app, label, id, json!({}));
    }
}

/// Arrange › Bring Forward and Send Backward: split buttons, one place up (down) the stacking
/// order, with their menus.
pub(super) fn order_buttons(ui: &mut Ui, app: &mut WordApp) {
    for (icon, items) in [("bringForward", &BRING_ITEMS), ("sendBackward", &SEND_ITEMS)] {
        let [(label, id), ..] = *items;
        crate::widgets::split_labeled(ui, app, icon, label, crate::widgets::ButtonAction::new(id, json!({}), false), None, |ui, app| {
            order_items(ui, app, items, [0, 1, 2])
        });
    }
}

/// Wrap Text › Set as Default Layout: the selected picture's wrapping becomes File › Options ›
/// Advanced › Insert/paste pictures as (`ui.picturesAs`), as in Word. Off without a picture.
fn set_as_default_layout(ui: &mut Ui, app: &mut WordApp) {
    use wordcraft_doc::para::InlineObject;
    let value = match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, o @ InlineObject::Image { .. })) => {
            o.frame().and_then(|(_, _, f)| WRAP_STYLES.iter().find(|(_, w, _)| *w == f.wrap).map(|(_, _, v)| *v))
        }
        _ => None,
    };
    let resp = ui.add_enabled(value.is_some(), egui::Button::new(tl!("Set as Default Layout")).min_size(egui::vec2(200.0, 0.0)));
    if resp.clicked()
        && let Some(v) = value
    {
        if let Err(e) = app.run("ui.picturesAs", json!({"value": v})) {
            app.status(e);
        }
        ui.close();
    }
}

/// Arrange › Wrap Text: how the selected object sits in the text, Move with Text or Fix Position
/// on Page, (Square, Tight, Through) which of its sides text flows on, and Set as Default Layout.
pub(super) fn wrap_menu(ui: &mut Ui, app: &mut WordApp) {
    let side = wordcraft_engine::cmd::objects::selected(&app.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| f.wrap_text)).unwrap_or_default();
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("wrapText", Some("Wrap\nText"), "Wrap Text", true, "arrange.wrapText"), |ui, app| {
        use wordcraft_doc::para::WrapText;
        wrap_style_items(ui, app);
        ui.separator();
        ui.menu_button(tl!("Wrap Text Sides"), |ui| {
            crate::rtl::root(ui, |ui| {
                for (l, s, v) in [
                    ("Both Sides", WrapText::BothSides, "bothSides"),
                    ("Left Only", WrapText::Left, "left"),
                    ("Right Only", WrapText::Right, "right"),
                    ("Largest Only", WrapText::Largest, "largest"),
                ] {
                    mi_check(ui, app, l, side == s, "arrange.wrapText", json!({"side": v}));
                }
            })
        });
        ui.separator();
        set_as_default_layout(ui, app);
    });
}

/// Arrange › Position: Word's gallery, In Line with Text and the nine With Text Wrapping places.
pub(super) fn position_menu(ui: &mut Ui, app: &mut WordApp) {
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("position", Some("Position"), "Position", true, "arrange.position"), position_items);
}

/// The nine With Text Wrapping places, top row first: `arrange.position`'s preset and the name
/// the item's tooltip and assistive technology give.
const POSITION_PLACES: [(&str, &str); 9] = [
    ("topLeft", "Position in Top Left with Square Text Wrapping"),
    ("topCenter", "Position in Top Center with Square Text Wrapping"),
    ("topRight", "Position in Top Right with Square Text Wrapping"),
    ("middleLeft", "Position in Middle Left with Square Text Wrapping"),
    ("middleCenter", "Position in Middle Center with Square Text Wrapping"),
    ("middleRight", "Position in Middle Right with Square Text Wrapping"),
    ("bottomLeft", "Position in Bottom Left with Square Text Wrapping"),
    ("bottomCenter", "Position in Bottom Center with Square Text Wrapping"),
    ("bottomRight", "Position in Bottom Right with Square Text Wrapping"),
];

/// The Position gallery's items, the one the selected object matches checked, then More Layout
/// Options….
pub(super) fn position_items(ui: &mut Ui, app: &mut WordApp) {
    let current = wordcraft_engine::cmd::objects::position_preset(&app.session);
    ui.label(egui::RichText::new(tl!("In Line with Text")).small().weak());
    mi_check(ui, app, "In Line with Text", current == Some("inline"), "arrange.wrap", json!({"wrap": "inline"}));
    ui.label(egui::RichText::new(tl!("With Text Wrapping")).small().weak());
    let enabled = crate::widgets::enabled(app, "arrange.position");
    crate::rtl::grid(ui, egui::Grid::new("positionPlaces").spacing(egui::vec2(4.0, 4.0)), |ui| {
        for (i, (preset, name)) in POSITION_PLACES.into_iter().enumerate() {
            let checked = current == Some(preset);
            let resp = ui.add_enabled(enabled, egui::Button::new("").selected(checked).min_size(egui::vec2(40.0, 40.0)));
            let label = tl!(name);
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, checked, label));
            paint_place(ui, resp.rect, i, enabled);
            if resp.on_hover_text(label).clicked() {
                crate::widgets::run_from_ribbon(app, "arrange.position", json!({"preset": preset}));
                ui.close();
            }
            if i % 3 == 2 {
                ui.end_row();
            }
        }
    });
    ui.separator();
    // The Layout dialog's Position tab (`arrange.positionOptions` without settings opens it).
    mi(ui, app, "More Layout Options…", "arrange.positionOptions", json!({}));
}

/// A page with text lines and a filled square where place `i` (0..9, top row first) puts the
/// object.
fn paint_place(ui: &Ui, r: egui::Rect, i: usize, enabled: bool) {
    let t = crate::theme::Tokens::get(ui.ctx());
    let p = ui.painter();
    let ink = if enabled { t.text_dim } else { t.text_disabled };
    let page = egui::Rect::from_center_size(r.center(), egui::vec2(26.0, 32.0));
    p.rect_stroke(page, 0.0, egui::Stroke::new(1.0, ink), egui::StrokeKind::Inside);
    let inner = page.shrink(4.0);
    for k in 0..6 {
        let y = inner.top() + 1.0 + k as f32 * (inner.height() - 2.0) / 5.0;
        p.line_segment([egui::pos2(inner.left(), y), egui::pos2(inner.right(), y)], egui::Stroke::new(1.0, ink.gamma_multiply(0.5)));
    }
    let size = egui::vec2(8.0, 8.0);
    let (col, row) = ((i % 3) as f32, (i / 3) as f32);
    let min = inner.min + egui::vec2(col * (inner.width() - size.x) / 2.0, row * (inner.height() - size.y) / 2.0);
    p.rect_filled(egui::Rect::from_min_size(min, size), 0.0, if enabled { t.accent } else { t.text_disabled });
}

/// Arrange › Rotate: turn 90° either way or flip (the angle and mirroring, not the pixels).
pub(super) fn rotate_menu(ui: &mut Ui, app: &mut WordApp, label: Option<&str>) {
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("rotate", label, "Rotate", false, "arrange.rotate"), |ui, app| {
        mi(ui, app, "Rotate Right 90°", "arrange.rotate", json!({"direction": "right"}));
        mi(ui, app, "Rotate Left 90°", "arrange.rotate", json!({"direction": "left"}));
        mi(ui, app, "Flip Vertical", "arrange.rotate", json!({"direction": "flipVertical"}));
        mi(ui, app, "Flip Horizontal", "arrange.rotate", json!({"direction": "flipHorizontal"}));
        ui.separator();
        // The Size dialog, with its Rotation box (`picture.size` without settings opens it).
        mi(ui, app, "More Rotation Options…", "picture.size", json!({}));
    });
}

/// Size › Rotation: the selected object's exact angle (a drag of the field is one undo step).
pub(super) fn rotation_field(ui: &mut Ui, app: &mut WordApp) {
    let deg0 = wordcraft_engine::cmd::objects::selected(&app.session).and_then(|(_, o)| o.frame().map(|(_, _, f)| f.spin().deg)).unwrap_or(0.0);
    ui.label(egui::RichText::new(tl!("Rotation:")).small());
    let mut deg = deg0;
    let r = ui.add(egui::DragValue::new(&mut deg).speed(1.0).range(-360.0..=360.0).max_decimals(1).suffix("°"));
    if r.changed() {
        if r.dragged() && !r.drag_started() {
            app.session.join_next_undo();
        }
        let _ = app.run("arrange.rotation", json!({"degrees": deg}));
    }
}

/// The command the Group menu button follows: Ungroup while a group is selected (Group is off
/// then, as one object has nothing to group), Regroup while one object an Ungroup took out of a
/// group is, Group otherwise (#4229).
pub(super) fn group_menu_command(app: &WordApp) -> &'static str {
    if crate::widgets::enabled(app, "arrange.ungroup") {
        "arrange.ungroup"
    } else if !crate::widgets::enabled(app, "arrange.group") && crate::widgets::enabled(app, "arrange.regroup") {
        "arrange.regroup"
    } else {
        "arrange.group"
    }
}

/// Arrange › Group: Group (Shift+click objects to select several), Regroup (an ungrouped group
/// again, from any one of its objects) and Ungroup.
pub(super) fn group_menu(ui: &mut Ui, app: &mut WordApp, label: Option<&str>) {
    let id = group_menu_command(app);
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("group", label, "Group", false, id), |ui, app| {
        mi(ui, app, "Group", "arrange.group", json!({}));
        mi(ui, app, "Regroup", "arrange.regroup", json!({}));
        mi(ui, app, "Ungroup", "arrange.ungroup", json!({}));
    });
}

/// The Align menu's choice in effect for `picks` selected objects: what it checks, and the
/// `relativeTo` its items send (`None`: leave it out, the engine's default). Align Selected
/// Objects with one object falls back to the default, as it can't line up with itself.
pub(crate) fn align_relative(choice: Option<crate::AlignTo>, picks: usize) -> (crate::AlignTo, Option<crate::AlignTo>) {
    use crate::AlignTo;
    let sent = choice.filter(|c| *c != AlignTo::Selected || picks > 1);
    let shown = sent.unwrap_or(if picks > 1 { AlignTo::Selected } else { AlignTo::Margin });
    (shown, sent)
}

/// Arrange › Align, as Word's menu: Align Left/Center/Right/Top/Middle/Bottom and Distribute
/// Horizontally/Vertically, measured from the page, the margin or the selected objects (the
/// checked one of the three choices below them), then Use Alignment Guides, View Gridlines and
/// Grid Settings… (#3242: a plain button ran `arrange.align` with no `value`, which always centers).
pub(super) fn align_menu(ui: &mut Ui, app: &mut WordApp, label: Option<&str>) {
    menu_button(ui, app, crate::widgets::MenuButtonOptions::new("align", label, "Align", false, "arrange.align"), |ui, app| {
        use crate::AlignTo;
        let picks = wordcraft_engine::cmd::objects::picked_objects(&app.session).len();
        let (shown, sent) = align_relative(app.ui.align_to, picks);
        let with_rel = |mut v: serde_json::Value| {
            if let (Some(rel), Some(o)) = (sent, v.as_object_mut()) {
                o.insert("relativeTo".into(), json!(rel.as_str()));
            }
            v
        };
        for (l, v) in [
            ("Align Left", "left"),
            ("Align Center", "center"),
            ("Align Right", "right"),
            ("Align Top", "top"),
            ("Align Middle", "middle"),
            ("Align Bottom", "bottom"),
        ] {
            mi(ui, app, l, "arrange.align", with_rel(json!({"value": v})));
        }
        ui.separator();
        // Spacing out evenly between the outermost of the selected objects needs a third.
        let can_distribute = shown != AlignTo::Selected || picks >= 3;
        mi_if(ui, app, "Distribute Horizontally", can_distribute, "arrange.distribute", with_rel(json!({"direction": "horizontal"})));
        mi_if(ui, app, "Distribute Vertically", can_distribute, "arrange.distribute", with_rel(json!({"direction": "vertical"})));
        ui.separator();
        for (l, c) in [("Align to Page", AlignTo::Page), ("Align to Margin", AlignTo::Margin), ("Align Selected Objects", AlignTo::Selected)] {
            let on = c != AlignTo::Selected || picks > 1;
            mi_check_if(ui, app, l, shown == c, on, "ui.alignTo", json!({"value": c.as_str()}));
        }
        ui.separator();
        let guides = app.ui.alignment_guides;
        mi_check(ui, app, "Use Alignment Guides", guides, "ui.alignmentGuides", json!({"value": !guides}));
        mi_check(ui, app, "View Gridlines", app.session.view.gridlines, "view.gridlines", json!({}));
        mi(ui, app, "Grid Settings…", "ui.dialog", json!({"name": "gridSettings"}));
    });
}
