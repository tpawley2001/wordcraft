//! Track formatting (`\trackformattingN`), the RTF form of DOCX `w:doNotTrackFormatting`.

use super::*;

fn formatting(rtf: &str) -> bool {
    import(rtf.as_bytes()).unwrap().settings.track_formatting
}

#[test]
fn track_formatting_defaults_on_and_reads_the_word() {
    assert!(formatting(r"{\rtf1\ansi\sectd a\par}"));
    assert!(!formatting(r"{\rtf1\ansi\trackformatting0\sectd a\par}"));
    assert!(formatting(r"{\rtf1\ansi\trackformatting1\sectd a\par}"));
    assert!(formatting(r"{\rtf1\ansi\trackformatting\sectd a\par}"));
}

#[test]
fn export_writes_trackformatting0_only_when_off_and_it_round_trips() {
    for on in [true, false] {
        let mut d = import(r"{\rtf1\ansi\sectd a\par}".as_bytes()).unwrap();
        d.settings.track_formatting = on;
        let out = export(&d);
        assert_eq!(out.contains("\\trackformatting0"), !on, "{out}");
        assert_eq!(import(out.as_bytes()).unwrap().settings.track_formatting, on, "{out}");
    }
}
