use super::canvas::leave_full_screen;
use super::{Key, Modifiers, Value, WordApp, json};

/// The registry's name for a key.
pub fn key_name(k: Key) -> Option<&'static str> {
    Some(match k {
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "PageUp",
        Key::PageDown => "PageDown",
        Key::Enter => "Enter",
        Key::Tab => "Tab",
        Key::Backspace => "Backspace",
        Key::Delete => "Delete",
        Key::Escape => "Escape",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Equals | Key::Plus => "=",
        Key::Minus => "-",
        Key::Period => ".",
        Key::Comma => ",",
        Key::IntlBackslash => "<",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Quote => "'",
        Key::Backtick => "`",
        Key::Semicolon => ";",
        Key::Slash => "/",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        _ => return None,
    })
}

/// [`key_name`] for a key pressed with `m`. The key beside the left Shift on European keyboards
/// types < and, with Shift, > (Italian, German, French, Spanish, Nordic layouts); egui has no key
/// for either character, so it gives that key's place. There, Word's Ctrl+< shrinks the font and
/// Ctrl+Shift+< (which types >) grows it.
pub fn key_name_with(k: Key, m: Modifiers) -> Option<&'static str> {
    if k == Key::IntlBackslash && m.shift { Some(">") } else { key_name(k) }
}

/// A key with its modifiers as the registry writes shortcuts (`Mod+Shift+K`).
pub fn combo(m: Modifiers, key: &str, with_shift: bool) -> String {
    let mut s = String::new();
    if m.command {
        s.push_str("Mod+");
    }
    if m.ctrl && !m.command {
        s.push_str("Ctrl+");
    }
    if m.mac_cmd && m.ctrl {
        s.push_str("Ctrl+");
    }
    if m.alt {
        s.push_str("Alt+");
    }
    if m.shift && with_shift {
        s.push_str("Shift+");
    }
    s.push_str(key);
    s
}

/// Shortcuts for interface commands (`ui.*`), which aren't in the engine's keymap: Alt+Q moves
/// to "Tell me" command search, as in Word for Windows (#819). Not on macOS, where Option+Q types
/// a character. On macOS ⌘⌥R collapses or expands the ribbon, as in Word for Mac, and ⌘M
/// minimizes the window.
/// Ctrl+F10 toggles maximization and Alt+F5 restores the window on Linux/Windows, per Word's
/// [function-key table](https://support.microsoft.com/en-us/accessibility/word/keyboard-shortcuts-in-word).
/// Neither window shortcut applies on macOS.
pub(super) fn ui_shortcut(key: Key, m: Modifiers) -> Option<(&'static str, Value)> {
    let alt_only = m.alt && !m.command && !m.ctrl && !m.mac_cmd && !m.shift;
    let mac_cmd_alt = cfg!(target_os = "macos") && m.mac_cmd && m.alt && !m.ctrl && !m.shift;
    match key {
        Key::Q if alt_only && !cfg!(target_os = "macos") => Some(("ui.dialog", json!({"name": "commands"}))),
        Key::R if mac_cmd_alt => Some(("ui.collapseRibbon", json!({}))),
        Key::M if cfg!(target_os = "macos") && m.mac_cmd && !m.alt && !m.ctrl && !m.shift => Some(("ui.minimize", json!({}))),
        // Ctrl+F1 collapses or expands the ribbon, as in Word for Windows (#1678). Not on macOS,
        // where Ctrl+F1 is the system's keyboard-access switch.
        Key::F1 if m.ctrl && !m.alt && !m.shift && !m.mac_cmd && !cfg!(target_os = "macos") => Some(("ui.collapseRibbon", json!({}))),
        Key::F10 if m.ctrl && !m.alt && !m.shift && !m.mac_cmd && !cfg!(target_os = "macos") => Some(("ui.maximizeWindow", json!({}))),
        Key::F5 if alt_only && !cfg!(target_os = "macos") => Some(("ui.restoreWindow", json!({}))),
        _ => None,
    }
}

/// ⌘M belongs to the window, as Window › Minimize's key does in every Mac app: it minimizes the
/// window whatever has the keyboard there (a text field, a dialog), not only from the page, which
/// runs it itself. Customize Keyboard still records it. The key leaves the frame's input, so the
/// other shortcuts don't run it again.
pub fn window_shortcuts(app: &mut WordApp, ctx: &egui::Context) {
    if app.canvas.focused || matches!(app.dialog, Some(crate::dialogs::Dialog::CustomizeKeyboard { .. })) {
        return;
    }
    let mut minimize = false;
    ctx.input_mut(|i| {
        i.events.retain(|e| match e {
            egui::Event::Key { key, pressed, modifiers, .. } if ui_shortcut(*key, *modifiers).is_some_and(|(id, _)| id == "ui.minimize") => {
                minimize |= *pressed;
                false
            }
            _ => true,
        });
    });
    if minimize {
        let _ = app.run("ui.minimize", json!({}));
    }
}

/// Find and run the command bound to this key. Returns true if handled.
pub(super) fn dispatch(app: &mut WordApp, key: Key, m: Modifiers) -> bool {
    let reg = app.session.registry.clone();
    let name = key_name_with(key, m);
    let bound = name.and_then(|n| app.session.keymap.resolve(&reg, &combo(m, n, true)));
    let style = name.and_then(|n| match app.session.keymap.resolve_target(&reg, &combo(m, n, true)) {
        Some(wordcraft_engine::KeyTarget::Style(style)) => Some(style),
        _ => None,
    });
    // Window keys use the registry below so Customize Keyboard can reassign or remove them.
    // Ctrl+F1 keeps its UI fallback when not assigned (#1678); Alt+Q and ⌘⌥R keep their priority.
    if let Some((id, params)) =
        ui_shortcut(key, m).filter(|_| !matches!(key, Key::F5 | Key::F10) && (key != Key::F1 || (bound.is_none() && style.is_none())))
    {
        let _ = app.run(id, params);
        return true;
    }
    if let Some(spec) = bound {
        // Option+Shift+- types an em dash on macOS; Word's Alt+Shift+- (Collapse) only works in
        // Outline view, so elsewhere the key stays typing (#1933).
        if m.alt && !crate::widgets::enabled(app, spec.id) {
            return false;
        }
        // The dead-key accents share one command; the key pressed says which accent it waits for.
        let params = if spec.id == "text.composeAccent" {
            match name.and_then(|n| wordcraft_engine::cmd::text::accent_for_shortcut(&combo(m, n, true))) {
                Some(accent) => json!({"accent": accent}),
                None => json!({}),
            }
        } else {
            json!({})
        };
        if smart_cursoring(app, spec.id, m) {
            return true;
        }
        let params = window_edge_params(app, spec.id, params);
        // Mod+Shift+V pastes the formatting Mod+Shift+C (or the Format Painter) picked up; with
        // none picked up it pastes the clipboard as text only, as Word for Windows does (#1537,
        // #4943). Another key bound to Paste Formatting only pastes formatting.
        let id = if spec.id == "edit.pasteFormat" {
            let formatting = app.session.painter.is_some() || app.session.shape_painter.is_some() || app.session.copied_format.is_some();
            let chord = key == Key::V && m.command && m.shift && !m.alt;
            // A browser sends a paste event after that chord (the desktop doesn't): after
            // pasting formatting it's ignored; with none, it pastes the text there, once. A
            // rebinding to another key makes no paste event.
            let paste_follows = chord && app.canvas.paste_event_follows_chord;
            app.canvas.ignore_next_paste = formatting && paste_follows;
            // Handled from the canvas's key events: its V release (Shift may go up first, so the
            // release reads as plain Mod+V) mustn't paste again through the picture hook. Not
            // from `global_shortcuts` (canvas unfocused), where no release is ever seen.
            if chord && app.canvas.focused {
                app.canvas.pasted = true;
            }
            app.canvas.paste_wait_since = None;
            if !formatting && paste_follows {
                return true;
            }
            if !formatting && chord { "edit.pasteText" } else { spec.id }
        } else {
            spec.id
        };
        if id == "file.close" {
            app.close_from_key();
        } else {
            let _ = app.run(id, params);
        }
        return true;
    }
    if let Some(style) = style {
        let _ = app.run("styles.apply", json!({"style": style}));
        return true;
    }
    let Some(name) = name else { return false };
    // Shift extends caret movement; Shift+Backspace still erases (#707).
    if m.shift
        && let Some(spec) = app.session.keymap.resolve(&reg, &combo(m, name, false))
        && let Some(params) = shift_variant_params(spec.id)
    {
        let params = window_edge_params(app, spec.id, params);
        let _ = app.run(spec.id, params);
        return true;
    }
    false
}

/// Use smart cursoring (File › Options › Advanced, on as in Word): a plain arrow key while the
/// caret's line is scrolled out of the window puts the caret on the first line at the top of the
/// window instead of moving from the old position and scrolling back. Returns true when it did.
fn smart_cursoring(app: &mut WordApp, id: &str, m: Modifiers) -> bool {
    if !m.is_none()
        || !matches!(id, "caret.left" | "caret.right" | "caret.up" | "caret.down")
        || !app.session.prefs.smart_cursoring
        || app.canvas.caret_in_view
    {
        return false;
    }
    let params = window_edge_params(app, "caret.windowTop", json!({}));
    app.run("caret.windowTop", params).is_ok()
}

/// Top of Window / Bottom of Window take the window's edge from the canvas: the engine has no
/// window.
pub(super) fn window_edge_params(app: &mut WordApp, id: &str, mut params: Value) -> Value {
    let bottom = match id {
        "caret.windowTop" => false,
        "caret.windowBottom" => true,
        _ => return params,
    };
    if let Some((page, y)) = crate::canvas::window_edge(app, bottom)
        && let Some(o) = params.as_object_mut()
    {
        o.insert("page".into(), json!(page));
        o.insert("y".into(), json!(y));
    }
    params
}

/// How a command bound to a plain key runs when Shift is also held and nothing is bound to the
/// shifted combo: caret moves extend the selection, Backspace erases as usual (#707).
pub(super) fn shift_variant_params(id: &str) -> Option<Value> {
    if id.starts_with("caret.") {
        Some(json!({"extend": true}))
    } else if id == "text.backspace" {
        Some(json!({}))
    } else {
        None
    }
}

/// Shift+Delete, which cuts the selection and does nothing without one, as in Word for Windows
/// (#1669). On Windows the windowing layer already sends it as a Cut; elsewhere it arrives as the
/// key, and no shortcut was bound to it.
pub(super) fn is_shift_delete(key: Key, m: Modifiers) -> bool {
    key == Key::Delete && m.shift && !m.command && !m.ctrl && !m.alt && !m.mac_cmd
}

/// Shift+F10 opens the context menu, as the Menu key does (#821). (The Menu key itself doesn't
/// reach the app: the windowing layer drops it.)
pub(super) fn is_context_menu_key(key: Key, m: Modifiers) -> bool {
    key == Key::F10 && m.shift && !m.command && !m.alt && !m.ctrl
}

/// F1–F12: shortcuts on these work without the canvas focused.
fn is_function_key(key: Key) -> bool {
    matches!(key, Key::F1 | Key::F2 | Key::F3 | Key::F4 | Key::F5 | Key::F6 | Key::F7 | Key::F8 | Key::F9 | Key::F10 | Key::F11 | Key::F12)
}

/// Keys while editing inside an equation. Returns true when handled.
pub(super) fn equation_key(app: &mut WordApp, key: Key, m: Modifiers) -> bool {
    if m.command || m.alt || (m.ctrl && !cfg!(target_os = "macos")) {
        return false;
    }
    let (id, params) = match key {
        Key::ArrowLeft => ("equation.move", json!({"dir": "left"})),
        Key::ArrowRight => ("equation.move", json!({"dir": "right"})),
        Key::ArrowUp => ("equation.move", json!({"dir": "up"})),
        Key::ArrowDown => ("equation.move", json!({"dir": "down"})),
        Key::Home => ("equation.move", json!({"dir": "home"})),
        Key::End => ("equation.move", json!({"dir": "end"})),
        Key::Tab => ("equation.move", json!({"dir": if m.shift { "prev" } else { "next" }})),
        Key::Backspace => ("equation.backspace", json!({})),
        Key::Delete => ("equation.delete", json!({})),
        Key::Enter => ("equation.enter", json!({})),
        Key::Escape => ("equation.exit", json!({})),
        _ => return false,
    };
    let _ = app.run(id, params);
    true
}

/// Whether releasing `key` with `modifiers` is the plain Paste shortcut (Mod+V or the Paste
/// key) — not Mod+Shift+V (Paste Formatting) or Mod+Alt+V (Paste Special) — so a clipboard
/// picture may be pasted on it (#45).
pub(super) fn is_paste_release(key: Key, modifiers: egui::Modifiers) -> bool {
    (modifiers.command || key == Key::Paste) && !modifiers.alt && !modifiers.shift
}

/// The modifiers a V release stands for: its own, or, when Mod went up before V and no V press
/// came (egui-winit keeps Mod+V presses), those held with Mod.
pub(super) fn paste_release_modifiers(released: Modifiers, press_seen: bool, held: Option<Modifiers>) -> Modifiers {
    if released.command || press_seen { released } else { held.unwrap_or(released) }
}

/// Whether `key` is a Shift, Ctrl, Alt or Super key, whose own presses don't end a Mod+V.
pub(super) fn is_modifier_key(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight
    )
}

/// Whether releasing `key` with `modifiers` is Mod+Alt+V (Paste Special).
pub(super) fn is_paste_special_release(key: Key, modifiers: egui::Modifiers) -> bool {
    key == Key::V && modifiers.command && modifiers.alt && !modifiers.shift
}

/// The adjacent replacement a refused byte-counted equation deletion must discard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EquationReplacementDrop {
    /// No deletion is waiting for a replacement.
    None,
    /// The next event may be the replacement: one `Commit`, or a `Text` starting a pair.
    Awaiting,
    /// The replacement's `Text` was dropped; its immediately following `Commit` also belongs
    /// to that same platform replacement.
    TextDropped,
}

/// Whether a key runs its shortcut with the canvas unfocused (after a ribbon click, say): Mod and
/// Alt shortcuts (Alt+Q reaches Search from anywhere, as in Word, #819) and the function keys.
pub(super) fn is_global_shortcut(key: Key, m: Modifiers) -> bool {
    m.command || m.alt || is_function_key(key)
}

/// Whether a text field keeps a Mod key for itself: Select All, Copy, Cut, Paste, Undo and Redo,
/// egui's Ctrl+H/K/U/W line editing, and moving or deleting by word or line. Copy, Cut and Paste
/// are Mod+C/X/V without Shift (egui-winit's `command_only`), so Mod+Shift+C and Mod+Shift+V run
/// Copy and Paste Formatting from the field; egui's Select All, Undo and Redo also take Shift.
pub(super) fn text_field_keeps(key: Key, m: Modifiers) -> bool {
    matches!(key, Key::A | Key::Y | Key::Z)
        || (!m.shift && matches!(key, Key::C | Key::V | Key::X))
        || (m.ctrl && matches!(key, Key::H | Key::K | Key::U | Key::W))
        || matches!(
            key,
            Key::ArrowLeft
                | Key::ArrowRight
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::Home
                | Key::End
                | Key::Backspace
                | Key::Delete
                | Key::Enter
                | Key::Tab
        )
}

/// Command shortcuts when the canvas isn't focused: nothing has the keyboard, or a button, a
/// pane's title bar or a text field outside dialogs does. A text field (the Navigation pane's
/// search, say) keeps the keys it edits with and Alt (Option types characters on macOS); its
/// other Mod and function-key shortcuts run, as Save As and Find do from Word's search box. A
/// focused widget in an open dialog or popup keeps the keys, so Ctrl+Z on a dialog button can't
/// undo the document behind it.
pub fn global_shortcuts(app: &mut WordApp, ctx: &egui::Context) {
<<<<<<< ours
    // No shortcuts run while a modal dialog is open (#3859); Customize Keyboard records the keys
    // pressed meanwhile.
    if app.canvas.focused || ctx.text_edit_focused() || (ctx.egui_wants_keyboard_input() && crate::panes::overlay_open(app, ctx)) || app.modal_open()
=======
    let field = ctx.text_edit_focused();
    // Customize Keyboard records the keys pressed; they never run commands meanwhile.
    if app.canvas.focused
        || (ctx.egui_wants_keyboard_input() && crate::panes::overlay_open(app, ctx))
        || matches!(app.dialog, Some(crate::dialogs::Dialog::CustomizeKeyboard { .. }))
>>>>>>> theirs
    {
        return;
    }
    let events = ctx.input(|i| i.events.clone());
    let window = app.windows.shown();
    for e in events {
        // The rest of the keys were pressed in a window that closed or went to the back.
        if app.windows.shown() != window {
            break;
        }
        if let egui::Event::Key { key, pressed: true, modifiers, .. } = e {
<<<<<<< ours
            if key == Key::Escape && app.session.pending_text_move.is_some() {
                let _ = app.run("edit.moveTextCancel", json!({}));
=======
            if field {
                // Alt stays with the field: Option types characters on macOS, AltGr is Ctrl+Alt
                // on Windows, and Mod+Alt+1 or Mod+Alt+- would change the document behind it.
                if (modifiers.command || is_function_key(key)) && !modifiers.alt && !text_field_keeps(key, modifiers) {
                    dispatch(app, key, modifiers);
                }
>>>>>>> theirs
                continue;
            }
            if leave_full_screen(app, ctx, key, modifiers, false) {
                continue;
            }
            if is_global_shortcut(key, modifiers) {
                dispatch(app, key, modifiers);
            }
        }
    }
}
