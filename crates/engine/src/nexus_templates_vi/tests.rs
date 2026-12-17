use serde_json::json;

use crate::Session;

/// Every listed template opens as a new deck of several slides, each with its Vietnamese title,
/// in Vietnamese, whatever the session's language.
#[test]
fn every_template_opens_in_vietnamese() {
    let mut s = Session::with_new();
    // A session that starts new decks in English still opens these in Vietnamese.
    s.new_language = Some("en-US".into());
    let list = s.execute(crate::cmd::nexus_templates::ID, &json!({})).unwrap();
    let ids: Vec<String> = list["templates"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids.len(), super::CATALOG.len());
    for id in ids {
        let r = s.execute("file.new", &json!({"template": id})).unwrap();
        assert_eq!(r["template"], json!(id));
        let st = s.active().unwrap();
        assert!(st.doc.slides.len() > 3, "{id}");
        let first = st.doc.slides[0]
            .shapes
            .iter()
            .filter_map(|sh| sh.text.as_ref())
            .flat_map(|t| &t.paragraphs)
            .flat_map(|p| &p.runs)
            .map(|r| r.text.as_str())
            .collect::<String>();
        assert!(!first.is_ascii(), "{id}: Vietnamese text on the first slide: {first}");
        assert_eq!(st.doc.default_lang(), Some("vi-VN"), "{id}: Vietnamese proofing");
    }
}

#[test]
fn the_vietnamese_templates_stay_out_of_upstreams_gallery() {
    assert!(crate::templates::starters().iter().all(|t| !t.name.starts_with("vi.")));
    assert!(crate::templates::find("vi.giaoban").is_some());
}
