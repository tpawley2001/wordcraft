//! Copies kept on close (Keep the last AutoRecovered version) expire after 4 days.
use super::*;

struct Temp(PathBuf);
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn record(store: &mut Store, id: &str, text: &str) {
    let info = RecoveryInfo { id: id.into(), name: "Synthetic draft".into(), saved_at: crate::cmd::now_iso() };
    store.save(Snapshot { version: 1, info, generation: 0, document: Document::from_text(text) }).unwrap();
}
/// The listed ids after a fresh store's scan at `now`.
fn listed_at(root: &Path, now: SystemTime) -> Vec<String> {
    let mut store = Store::new(root.to_path_buf()).unwrap();
    store.scan_at(now).unwrap();
    store.inventory().into_iter().map(|i| i.id).collect()
}

#[test]
fn a_copy_kept_on_close_expires_after_four_days_but_a_crash_copy_stays() {
    let t = Temp(std::env::temp_dir().join(format!("wordcraft-recovery-test-{}", new_id().unwrap())));
    let (kept, crashed) = (new_id().unwrap(), new_id().unwrap());
    let mut store = Store::new(t.0.clone()).unwrap();
    record(&mut store, &kept, "Closed synthetic draft");
    record(&mut store, &crashed, "Crashed synthetic draft");
    store.keep(&kept).unwrap();
    drop(store);
    let now = SystemTime::now();
    let mut both = listed_at(&t.0, now + Duration::from_secs(24 * 60 * 60));
    both.sort();
    let mut expected = vec![kept.clone(), crashed.clone()];
    expected.sort();
    assert_eq!(both, expected, "a day later both are listed");
    assert_eq!(listed_at(&t.0, now + Duration::from_secs(5 * 24 * 60 * 60)), [crashed], "five days later the kept copy is gone");
    assert!(!t.0.join(&kept).exists(), "and deleted from disk");
}

/// A kept copy that is restored and edited is live again: it no longer expires.
#[test]
fn a_kept_copy_written_again_no_longer_expires() {
    let t = Temp(std::env::temp_dir().join(format!("wordcraft-recovery-test-{}", new_id().unwrap())));
    let id = new_id().unwrap();
    let mut store = Store::new(t.0.clone()).unwrap();
    record(&mut store, &id, "Closed synthetic draft");
    store.keep(&id).unwrap();
    store.scan().unwrap();
    store.load(&id).unwrap();
    record(&mut store, &id, "Restored and edited");
    drop(store);
    assert_eq!(listed_at(&t.0, SystemTime::now() + Duration::from_secs(5 * 24 * 60 * 60)), [id]);
}
