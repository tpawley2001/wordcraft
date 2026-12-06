//! A reply to a resolved thread keeps the thread in one state (storytold/wordcraft#8951).
use serde_json::json;
use wordcraft_doc::Document;

use crate::Session;

fn id_of(v: serde_json::Value) -> u32 {
    v["id"].as_u64().unwrap() as u32
}

/// A body with one comment and one reply to it: (session, root id, reply id).
fn thread() -> (Session, u32, u32) {
    let mut s = Session::new(Document::from_text("Alpha paragraph one."));
    s.view.proofing = false;
    s.run("select.text", &json!({"text": "paragraph"})).unwrap();
    let root = id_of(s.run("review.newComment", &json!({"text": "A note."})).unwrap());
    let reply = id_of(s.run("review.reply", &json!({"id": root, "text": "First reply."})).unwrap());
    (s, root, reply)
}

fn resolved(s: &Session, id: u32) -> bool {
    s.doc.comments[&id].resolved
}

#[test]
fn a_reply_to_an_open_thread_is_open() {
    let (mut s, root, reply) = thread();
    let new = id_of(s.run("review.reply", &json!({"id": reply, "text": "Second."})).unwrap());
    assert!(!resolved(&s, root) && !resolved(&s, reply) && !resolved(&s, new));
}

#[test]
fn a_reply_to_a_resolved_thread_is_stored_resolved() {
    for target in [0usize, 1] {
        let (mut s, root, reply) = thread();
        s.run("review.resolveComment", &json!({"id": root})).unwrap();
        assert!(resolved(&s, root) && resolved(&s, reply));
        let to = [root, reply][target];
        let new = id_of(s.run("review.reply", &json!({"id": to, "text": "Late reply."})).unwrap());
        assert!(resolved(&s, new), "reply to {to} joined a resolved thread open");
        assert!(resolved(&s, root) && resolved(&s, reply));
    }
}

#[test]
fn reopening_from_the_late_reply_reopens_the_whole_thread() {
    let (mut s, root, reply) = thread();
    s.run("review.resolveComment", &json!({"id": root})).unwrap();
    let new = id_of(s.run("review.reply", &json!({"id": root, "text": "Late reply."})).unwrap());
    s.run("review.resolveComment", &json!({"id": new})).unwrap();
    assert!(!resolved(&s, root) && !resolved(&s, reply) && !resolved(&s, new));
}

#[test]
fn delete_all_resolved_takes_the_late_reply_with_its_thread() {
    let (mut s, root, _reply) = thread();
    s.run("review.resolveComment", &json!({"id": root})).unwrap();
    s.run("review.reply", &json!({"id": root, "text": "Late reply."})).unwrap();
    s.run("review.deleteComment", &json!({"resolved": true})).unwrap();
    assert!(s.doc.comments.is_empty(), "{:?}", s.doc.comments.keys().collect::<Vec<_>>());
}

#[test]
fn a_mixed_thread_from_a_file_follows_its_root() {
    let (mut s, root, reply) = thread();
    // As a file can store it: the root resolved, its reply open.
    s.doc.comments.get_mut(&root).unwrap().resolved = true;
    assert!(!resolved(&s, reply));
    let new = id_of(s.run("review.reply", &json!({"id": reply, "text": "Late reply."})).unwrap());
    assert!(resolved(&s, new));
    assert!(!resolved(&s, reply), "replying doesn't rewrite the other replies' flags");
}
