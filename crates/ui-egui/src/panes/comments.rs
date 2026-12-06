use super::{BTreeMap, StoryRef, Stroke, Tokens, Ui, WordApp, json, regular, semibold};

#[cfg(test)]
thread_local! {
    static LIST_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod cache_tests;

/// Draws the Comments pane: New Comment and scrollable comment and reply cards with edit, go-to,
/// reply, resolve or reopen, and delete actions.
pub(super) fn comments(app: &mut WordApp, ui: &mut Ui) {
    if crate::widgets::icon_text_button(ui, "newComment", tl!("New Comment"), regular(12.5)).clicked() {
        let _ = app.run("review.newComment", json!({"text": ""}));
    }
    ui.separator();
    let list = cached_comments(app);
    let t = Tokens::get(ui.ctx());
    // Comment ids are the document's own; another window's document has the same ones.
    let document = app.session.document_id();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for c in list.iter() {
            let id = c.id;
            let reply = c.reply;
            let when = app.session.doc.comments.get(&id).map(crate::local_time::comment_time).unwrap_or_default();
            egui::Frame::NONE.fill(t.input).stroke(Stroke::new(1.0, t.border)).corner_radius(6).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if reply {
                    ui.add_space(0.0);
                }
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&c.author).font(semibold(12.0)));
                    ui.label(egui::RichText::new(when).small().weak());
                    if c.resolved {
                        ui.label(egui::RichText::new(tl!("Resolved")).small().color(t.green));
                    }
                });
                // Editable comment text (one undo step per edit, like the balloons).
                comment_editor(app, ui, id, None, false);
                let open_key = egui::Id::unique(("comment_reply_open", document, id));
                // A resolved thread takes no reply until it is reopened (#8951); an open reply
                // field closes, its draft kept.
                if c.thread_resolved {
                    ui.data_mut(|d| d.remove::<bool>(open_key));
                }
                let mut replying = ui.data(|d| d.get_temp::<bool>(open_key)).unwrap_or(false);
                ui.horizontal(|ui| {
                    if ui.small_button(tl!("Go to")).clicked()
                        && let Some(a) = c.anchor.as_ref()
                    {
                        let _ = app.run("caret.set", json!({"pos": a}));
                    }
                    if !c.thread_resolved && ui.small_button(tl!("Reply")).clicked() {
                        replying = true;
                        ui.data_mut(|d| d.insert_temp(open_key, true));
                        ui.data_mut(|d| d.insert_temp(egui::Id::unique(("comment_reply_focus", document, id)), true));
                    }
                    let resolved = c.resolved;
                    if ui.small_button(if resolved { tl!("Reopen") } else { tl!("Resolve") }).clicked() {
                        let _ = app.run("review.resolveComment", json!({"id": id}));
                    }
                    if ui.small_button(tl!("Delete")).clicked() {
                        let _ = app.run("review.deleteComment", json!({"id": id}));
                    }
                });
                if replying {
                    let focus = ui.data_mut(|d| d.remove_temp::<bool>(egui::Id::unique(("comment_reply_focus", document, id)))).unwrap_or(false);
                    if reply_editor(app, ui, id, None, focus) {
                        ui.data_mut(|d| d.remove::<bool>(open_key));
                    }
                }
            });
            ui.add_space(6.0);
        }
    });
}

type CommentCards = std::sync::Arc<Vec<CommentCard>>;

struct CommentCard {
    id: u32,
    author: String,
    reply: bool,
    resolved: bool,
    /// The thread's state: its first comment's (#8951).
    thread_resolved: bool,
    anchor: Option<wordcraft_doc::Pos>,
}

/// One ordered comment list owned by its window. Closing the window releases it;
/// changing the document or its revision replaces it. Draft text stays live.
#[derive(Default)]
pub(crate) struct CommentCache {
    stamp: Option<(u64, u64)>,
    items: CommentCards,
}

fn cached_comments(app: &mut WordApp) -> CommentCards {
    let stamp = (app.session.document_id(), app.session.rev());
    let cache = &mut app.comment_cache;
    if cache.stamp != Some(stamp) {
        #[cfg(test)]
        LIST_BUILDS.with(|n| n.set(n.get() + 1));
        cache.items = std::sync::Arc::new(
            wordcraft_engine::cmd::review::comment_list(&app.session)
                .into_iter()
                .filter_map(|(id, anchor)| {
                    let c = app.session.doc.comments.get(&id)?;
                    let root = wordcraft_engine::cmd::review::thread_root_id(&app.session, id);
                    let thread_resolved = app.session.doc.comments.get(&root).is_some_and(|r| r.resolved);
                    Some(CommentCard { id, author: c.author.clone(), reply: c.parent.is_some(), resolved: c.resolved, thread_resolved, anchor })
                })
                .collect(),
        );
        cache.stamp = Some(stamp);
    }
    cache.items.clone()
}

/// What has been typed in comment and reply fields but not yet written to the document (#1348).
/// Drafts belong to one document ([`Session::document_id`](wordcraft_engine::Session::document_id)):
/// when another document replaces it they are dropped, so a comment there with the same id never
/// shows them. A draft is removed only once its command succeeds; a refused edit keeps it.
#[derive(Default)]
pub(crate) struct CommentDrafts {
    document: u64,
    edits: BTreeMap<u32, String>,
    replies: BTreeMap<u32, String>,
}

impl CommentDrafts {
    /// The drafts for `document`, dropping any left from another one.
    fn of(&mut self, document: u64) -> &mut Self {
        if self.document != document {
            self.edits.clear();
            self.replies.clear();
            self.document = document;
        }
        self
    }

    /// Nothing typed and not yet written.
    pub(crate) fn is_empty(&self) -> bool {
        self.edits.is_empty() && self.replies.is_empty()
    }
}

/// The pending draft of comment `id`'s text in the open document, if any.
#[cfg(test)]
pub(crate) fn comment_draft(app: &WordApp, id: u32) -> Option<String> {
    let d = &app.comment_drafts;
    if d.document == app.session.document_id() { d.edits.get(&id).cloned() } else { None }
}

/// Whether the open document has a comment or reply draft not yet written to it (typed, or
/// kept after the document refused it): closing the page would lose it.
pub(crate) fn has_comment_drafts(app: &WordApp) -> bool {
    let d = &app.comment_drafts;
    d.document == app.session.document_id() && !(d.edits.is_empty() && d.replies.is_empty())
}

fn drafts(app: &mut WordApp) -> &mut CommentDrafts {
    let document = app.session.document_id();
    app.comment_drafts.of(document)
}

/// A comment's text, editable in place (the Comments pane and the balloons). Typing stays in a
/// draft until the field loses focus; then [`commit_comment`] writes it back with one
/// `review.editComment`, so each editing session is one undo step.
pub(crate) fn comment_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) {
    let Some((part, resolved)) = app.session.doc.comments.get(&id).map(|c| (c.part, c.resolved)) else { return };
    let draft = if resolved { None } else { drafts(app).edits.get(&id).cloned() };
    let mut text = draft.unwrap_or_else(|| app.session.doc.plain_text(StoryRef::Part(part)));
    // Read-only where comments can't change (a protected document), so nothing is typed in vain.
    // A resolved comment's text stays visible, but it can't be edited until it is reopened.
    let editable = !resolved && crate::widgets::enabled(app, "review.editComment");
    let field = field_id(app, ui, "comment_edit", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(tl!("Add a comment"));
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    if resolved {
        return;
    }
    if focus {
        r.request_focus();
    }
    if r.changed() {
        drafts(app).edits.insert(id, text);
    }
    if r.lost_focus() {
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Escape throws the draft away: the field shows the comment's text again.
            drafts(app).edits.remove(&id);
        } else {
            // A refusal is on the status line, and the draft stays in the field.
            let _ = commit_comment(app, id);
        }
    }
}

/// Lines of a comment's text that its card or balloon shows; longer text scrolls in its field and
/// is cut off in a balloon that isn't selected (#3382).
pub(crate) const COMMENT_ROWS: usize = 10;

/// The height a text field's frame and padding add to its text, in points.
const FIELD_FRAME: f32 = 4.0;

/// A comment or reply field at most [`COMMENT_ROWS`] lines tall. Longer text scrolls inside it,
/// and the field keeps its caret in view.
fn capped_field(ui: &mut Ui, scroll_id: egui::Id, font: Option<&egui::FontId>, edit: egui::TextEdit<'_>) -> egui::Response {
    let font = font.cloned().unwrap_or_else(|| egui::FontSelection::Default.resolve(ui.style()));
    let row = ui.fonts_mut(|f| f.row_height(&font));
    let max = row * COMMENT_ROWS as f32 + FIELD_FRAME;
    egui::ScrollArea::vertical().id_salt(scroll_id).max_height(max).auto_shrink([false, true]).show(ui, |ui| ui.add(edit)).inner
}

/// A comment field's widget id, per document: egui's own state for the field (its cursor, undo
/// history and scroll position) never carries over to another document's comment with the same id.
fn field_id(app: &WordApp, ui: &Ui, kind: &str, id: u32) -> egui::Id {
    ui.scope_id().with((kind, app.session.document_id(), id))
}

/// Write a comment's draft text back, when it has one that differs from the comment. The draft
/// is dropped once written (or when there is nothing to write); a refused edit keeps it.
/// A draft of a resolved comment (Undo can resolve a thread again while its text is being typed) is refused and
/// kept until the comment is reopened (#9446).
pub(crate) fn commit_comment(app: &mut WordApp, id: u32) -> Result<(), String> {
    let Some(text) = drafts(app).edits.get(&id).cloned() else { return Ok(()) };
    match edit_params(&app.session.doc, id, &text) {
        Ok(Some(params)) => {
            app.run("review.editComment", params)?;
        }
        Ok(None) => {}
        Err(e) => {
            app.status(e.clone());
            return Err(e);
        }
    }
    drafts(app).edits.remove(&id);
    Ok(())
}

/// The `review.editComment` that writes `text` to comment `id`, when the comment is there and its text differs.
/// A resolved comment takes no edit: the draft waits for Reopen.
fn edit_params(doc: &wordcraft_doc::Document, id: u32, text: &str) -> Result<Option<serde_json::Value>, String> {
    let Some(comment) = doc.comments.get(&id) else { return Ok(None) };
    if text == doc.plain_text(StoryRef::Part(comment.part)) {
        return Ok(None);
    }
    if comment.resolved {
        return Err(tl!("This comment is resolved. Reopen it to save the draft.").to_string());
    }
    Ok(Some(json!({"id": id, "text": text})))
}

/// A comment of the open document whose edit draft is waiting for the comment to be reopened (#9446).
pub(crate) fn resolved_comment_draft(app: &WordApp) -> Option<u32> {
    let d = &app.comment_drafts;
    if d.document != app.session.document_id() {
        return None;
    }
    let doc = &app.session.doc;
    d.edits.keys().copied().find(|id| doc.comments.get(id).is_some_and(|c| c.resolved))
}

/// Drop the edit drafts of comments a command removed (an Undo of the reply they were typed in, say), so a comment
/// added later with the same id never takes them (#9437). True when one was dropped.
fn drop_orphan_drafts(session: &wordcraft_engine::Session, drafts: &mut CommentDrafts) -> bool {
    if drafts.document != session.document_id() {
        return false;
    }
    let before = drafts.edits.len();
    drafts.edits.retain(|id, _| session.doc.comments.contains_key(id));
    drafts.edits.len() != before
}

/// After a command that succeeded: drop drafts whose comment is gone, and when Undo or Redo resolved a thread
/// again under an edit draft, keep the draft and say on the status line how to save it (#9446). The history
/// command still acts on its own step.
pub(crate) fn after_comment_command(app: &mut WordApp, command: &str, succeeded: bool) {
    if !succeeded {
        return;
    }
    if drop_orphan_drafts(&app.session, &mut app.comment_drafts) {
        app.status(tl!("The comment was removed. Its draft could not be saved.").to_string());
    }
    if matches!(command, "edit.undo" | "edit.undoTo" | "edit.redo")
        && let Some(id) = resolved_comment_draft(app)
    {
        let _ = commit_comment(app, id);
    }
}

/// Run `command` in a document in the background, addressed by the control channel, with the same draft rules
/// as the window: Resolve writes its drafts first (#9335), and a draft whose comment the command removed is
/// dropped (#9437).
pub(crate) fn run_parked_command(
    session: &mut wordcraft_engine::Session,
    drafts: Option<&mut CommentDrafts>,
    command: &str,
    params: &serde_json::Value,
) -> wordcraft_engine::CmdResult {
    let Some(drafts) = drafts else { return session.run(command, params) };
    if command == "review.resolveComment" {
        flush_parked_comment_drafts(session, drafts);
    }
    let r = session.run(command, params);
    drop_orphan_drafts(session, drafts);
    r
}

/// The comment a reply to `id` answers: replies to a reply join its thread.
fn thread_root(doc: &wordcraft_doc::Document, id: u32) -> u32 {
    match doc.comments.get(&id).and_then(|c| c.parent) {
        Some(p) if doc.comments.contains_key(&p) => p,
        _ => id,
    }
}

/// A field for replying to a comment. When it loses focus a non-empty reply is posted with
/// `review.reply`; returns true when the field is done (posted or left empty). A refused reply
/// keeps the field open with its text.
pub(crate) fn reply_editor(app: &mut WordApp, ui: &mut Ui, id: u32, font: Option<egui::FontId>, focus: bool) -> bool {
    let mut text = drafts(app).replies.get(&id).cloned().unwrap_or_default();
    let editable = crate::widgets::enabled(app, "review.reply");
    let field = field_id(app, ui, "comment_reply", id);
    let mut edit = egui::TextEdit::multiline(&mut text)
        .id(field)
        .interactive(editable)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .hint_text(tl!("Write a reply"));
    if let Some(f) = &font {
        edit = edit.font(f.clone());
    }
    let r = capped_field(ui, field.with("scroll"), font.as_ref(), edit);
    if focus {
        r.request_focus();
    }
    if r.changed() {
        drafts(app).replies.insert(id, text);
    }
    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        // Escape throws the reply away and closes the field.
        drafts(app).replies.remove(&id);
        return true;
    }
    r.lost_focus() && commit_reply(app, id).is_ok()
}

/// Post a pending reply draft to comment `id` (nothing when there is none or it is blank). The
/// draft is dropped once posted; a refused reply keeps it.
pub(crate) fn commit_reply(app: &mut WordApp, id: u32) -> Result<(), String> {
    let Some(text) = drafts(app).replies.get(&id).cloned() else { return Ok(()) };
    if let Some(params) = reply_params(&app.session.doc, id, &text) {
        app.run("review.reply", params)?;
    }
    drafts(app).replies.remove(&id);
    Ok(())
}

/// The `review.reply` that posts `text` to comment `id`'s thread, when the comment is there and the text isn't blank.
fn reply_params(doc: &wordcraft_doc::Document, id: u32, text: &str) -> Option<serde_json::Value> {
    (!text.trim().is_empty() && doc.comments.contains_key(&id)).then(|| json!({"id": thread_root(doc, id), "text": text.trim_end()}))
}

/// Write every pending comment and reply draft to the document, so a save has them and a close,
/// New or Open sees them as unsaved changes (#1348). Every draft is tried; the first refusal is
/// returned (and is on the status line), and refused drafts stay.
pub(crate) fn flush_comment_drafts(app: &mut WordApp) -> Result<(), String> {
    let (edits, replies): (Vec<u32>, Vec<u32>) = {
        let d = drafts(app);
        (d.edits.keys().copied().collect(), d.replies.keys().copied().collect())
    };
    let mut first = Ok(());
    for id in edits {
        let r = commit_comment(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    for id in replies {
        let r = commit_reply(app, id);
        if first.is_ok() {
            first = r;
        }
    }
    first
}

/// Write every pending draft before `review.resolveComment` runs with `params` (#9196): a resolved comment takes
/// no edits, so a draft still open then would be lost. When the document refuses an edit of a comment in the
/// thread being resolved, that refusal is returned so the thread stays unresolved and keeps its draft (#9190);
/// refusals elsewhere stay on the status line and the resolve goes on.
pub(crate) fn flush_drafts_before_resolve(app: &mut WordApp, params: &serde_json::Value) -> Result<(), String> {
    let target = match params.get("id") {
        Some(id) => id.as_u64().and_then(|n| u32::try_from(n).ok()),
        None => wordcraft_engine::cmd::review::comment_at_caret(&app.session),
    };
    let thread = target.map(|id| top_of_thread(&app.session.doc, id));
    // A draft of a comment already resolved waits for Reopen; it must not stop Reopen itself (#9446).
    let edits: Vec<u32> = drafts(app).edits.keys().copied().collect();
    let edits: Vec<u32> = edits.into_iter().filter(|id| !app.session.doc.comments.get(id).is_some_and(|c| c.resolved)).collect();
    let mut refused = None;
    for id in edits {
        if let Err(e) = commit_comment(app, id)
            && refused.is_none()
            && thread.is_some_and(|t| top_of_thread(&app.session.doc, id) == t)
        {
            refused = Some(e);
        }
    }
    let replies: Vec<u32> = drafts(app).replies.keys().copied().collect();
    for id in replies {
        let _ = commit_reply(app, id);
    }
    refused.map_or(Ok(()), Err)
}

/// The first comment of `id`'s thread, following replies to replies up; a parent cycle from a hostile file ends
/// the walk.
fn top_of_thread(doc: &wordcraft_doc::Document, id: u32) -> u32 {
    let mut root = id;
    let mut seen = std::collections::BTreeSet::new();
    while seen.insert(root) {
        match doc.comments.get(&root).and_then(|c| c.parent).filter(|p| doc.comments.contains_key(p)) {
            Some(parent) => root = parent,
            None => break,
        }
    }
    root
}

/// Write the comment and reply drafts of a document in the background, while the control channel
/// addresses its session, before a thread there is resolved (#9335): as in the window, every draft
/// is tried and one the document refuses stays.
fn flush_parked_comment_drafts(session: &mut wordcraft_engine::Session, drafts: &mut CommentDrafts) {
    if drafts.document != session.document_id() {
        return;
    }
    let doc = &session.doc;
    // A draft of a resolved comment is refused and kept for Reopen (#9446).
    let edits: Vec<(u32, Option<serde_json::Value>)> =
        drafts.edits.iter().filter_map(|(id, text)| Some((*id, edit_params(doc, *id, text).ok()?))).collect();
    let replies: Vec<(u32, Option<serde_json::Value>)> = drafts.replies.iter().map(|(id, text)| (*id, reply_params(doc, *id, text))).collect();
    for (id, params) in edits {
        if params.is_none_or(|p| session.run("review.editComment", &p).is_ok()) {
            drafts.edits.remove(&id);
        }
    }
    for (id, params) in replies {
        if params.is_none_or(|p| session.run("review.reply", &p).is_ok()) {
            drafts.replies.remove(&id);
        }
    }
}

/// Put a comment edit and a reply draft in the open document, as typing in their fields does.
#[cfg(test)]
pub(crate) fn put_comment_drafts(app: &mut WordApp, id: u32, edit: &str, reply: &str) {
    let d = drafts(app);
    d.edits.insert(id, edit.to_owned());
    d.replies.insert(id, reply.to_owned());
}

/// Put an edit draft of comment `id` in the open document, as typing in its field does.
#[cfg(test)]
pub(crate) fn set_comment_draft(app: &mut WordApp, id: u32, text: &str) {
    drafts(app).edits.insert(id, text.to_owned());
}
