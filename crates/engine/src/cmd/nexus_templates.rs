//! NexusOffice (W1.3): the list of Vietnamese office templates (`crate::nexus_templates_vi`), for
//! the Home gallery and the automation interface. `file.new {"template": id}` opens one.

use serde_json::{Value, json};

use super::{CommandSpec, always, cmd};
use crate::nexus_templates_vi::CATALOG;
use crate::{Result, Session};

pub const ID: &str = "file.templatesVi";

pub fn specs() -> Vec<CommandSpec> {
    vec![cmd!(
        query "file.templatesVi",
        "Vietnamese Templates",
        ["File", "New"],
        None,
        "{} → {templates: [{id (pass to file.new as template), name, group, keywords (without marks, for search)}]}: a monthly report, a weekly staff meeting and an internal training session, in Vietnamese",
        always,
        list
    )]
}

fn list(_: &mut Session, _: &Value) -> Result<Value> {
    let templates: Vec<Value> = CATALOG.iter().map(|t| json!({"id": t.id, "name": t.name, "group": t.group, "keywords": t.keywords})).collect();
    Ok(json!({ "templates": templates }))
}
