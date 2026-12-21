//! A rule drafted by a language model from a sentence: always off, always checked.
use crate::paths::{expand, tilde};
use crate::rule::{FIELDS, Rule, RuleError, TYPES};
use std::path::Path;

pub fn draft_prompt(folder: &str) -> String {
    let types: Vec<&str> = TYPES.iter().map(|t| t.0).collect();
    let fields: Vec<String> = FIELDS.iter().map(|f| format!("{{{f}}}")).collect();
    format!(
        "Turn the user's request into one folder rule, as JSON only, with these keys:\n\
name (short), folder (absolute or ~ path), types (list, from: {}; or bare extensions such as \"pdf\"),\n\
pattern (globs on the file name separated by \";\", or \"\"), older_days (integer or 0), larger_mb (integer or 0),\n\
rename (new name without extension, or \"\"), move_to (folder, or \"\"; relative means inside the folder).\n\
rename and move_to may use {}. Dates are the file's modification date.\n\
The rule sees only name, size and date, not contents. If the request needs something else, answer\n\
{{\"error\": \"one sentence, in the user's language\"}}. Default folder: {folder}",
        types.join(", "),
        fields.join(" ")
    )
}

pub fn from_draft(answer: &str, home: &Path) -> Result<Rule, RuleError> {
    let not_rule = || RuleError("The answer was not a rule. Try saying it another way".into());
    let (a, b) = (
        answer.find('{').ok_or_else(not_rule)?,
        answer.rfind('}').ok_or_else(not_rule)?,
    );
    let data: serde_json::Value =
        serde_json::from_str(answer.get(a..=b).ok_or_else(not_rule)?).map_err(|_| not_rule())?;
    if !data.is_object() {
        return Err(not_rule());
    }
    if let Some(e) = data
        .get("error")
        .filter(|e| !e.is_null() && e.as_str() != Some(""))
    {
        return Err(RuleError(
            e.as_str().map_or_else(|| e.to_string(), str::to_string),
        ));
    }
    let s = |k: &str| data[k].as_str().unwrap_or_default().to_string();
    let n = |k: &str| match &data[k] {
        serde_json::Value::Null => Ok(0),
        v => v.as_f64().map(|x| x.max(0.0) as u64).ok_or_else(not_rule),
    };
    let folder = tilde(&expand(&s("folder"), home).to_string_lossy(), home);
    let rule = Rule {
        name: s("name"),
        folder,
        types: data["types"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|t| t.as_str().map_or_else(|| t.to_string(), str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        pattern: s("pattern"),
        older_days: n("older_days")?,
        larger_mb: n("larger_mb")?,
        rename: s("rename"),
        move_to: s("move_to"),
        enabled: false,
        ..Rule::default()
    };
    rule.check(home)?;
    Ok(rule)
}
