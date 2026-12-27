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

/// Every template has our drawn look on the layouts it uses, under the text, and the look is saved.
#[test]
fn every_template_is_dressed_and_keeps_its_look_in_a_pptx() {
    for t in super::CATALOG {
        let doc = crate::templates::build(t.id, deckcraft_model::defaults::WIDE).unwrap();
        let bytes = crate::cmd::file::save_bytes(&doc, "pptx").unwrap();
        let back = deckcraft_pptx::import(&bytes).unwrap();
        for d in [&doc, &back] {
            for l in &d.masters[0].layouts {
                let drawn = l.shapes.iter().take_while(|s| s.ph.is_none()).count();
                assert!(drawn >= 3 && l.shapes.iter().skip(drawn).all(|s| s.ph.is_some()), "{} {}: {drawn}", t.id, l.name);
            }
        }
        let mut ids: Vec<u32> = doc.masters[0].layouts.iter().flat_map(|l| &l.shapes).map(|s| s.id.0).collect();
        let all = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all, "{}: ids are unique", t.id);
    }
}
