//! The arguments of each call (PRT-FR-OSZO, PRT-FR-IUOR, PRT-FR-DSMJ,
//! PRT-FR-EAYN).

use serde_json::{Map, Value};

use super::{Access, COMMENTS_TOOL, COMMENT_TOOL, CREATE_TOOL, GET_TOOL, UPDATE_TOOL};

pub(super) const TITLE_LIMIT: usize = 256;
pub(super) const BODY_LIMIT: usize = 60_000;

#[derive(Debug)]
pub(super) struct Create {
    pub title: String,
    pub body: String,
    pub base: Option<String>,
    pub draft: Option<bool>,
}

#[derive(Debug)]
pub(super) struct Read {
    pub number: Option<u64>,
}

#[derive(Debug)]
pub(super) struct Update {
    pub number: Option<u64>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub ready: Option<bool>,
}

#[derive(Debug)]
pub(super) struct Comment {
    pub number: Option<u64>,
    pub body: String,
    pub reply_to: Option<u64>,
}

/// One checked call.
#[derive(Debug)]
pub(super) enum Call {
    Create(Create),
    Get(Read),
    Comments(Read),
    Update(Update),
    Comment(Comment),
}

impl Call {
    pub(super) fn tool(&self) -> &'static str {
        match self {
            Call::Create(_) => CREATE_TOOL,
            Call::Get(_) => GET_TOOL,
            Call::Comments(_) => COMMENTS_TOOL,
            Call::Update(_) => UPDATE_TOOL,
            Call::Comment(_) => COMMENT_TOOL,
        }
    }

    pub(super) fn writes(&self) -> bool {
        !matches!(self, Call::Get(_) | Call::Comments(_))
    }
}

/// The call of the tool `name`, or its refusal. `None` where the set of
/// `access` holds no such tool.
pub(super) fn read(access: Access, name: &str, arguments: Value) -> Option<Result<Call, String>> {
    let full = access == Access::Full;
    Some(match name {
        GET_TOOL => read_number(arguments).map(Call::Get),
        COMMENTS_TOOL if access != Access::State => read_number(arguments).map(Call::Comments),
        CREATE_TOOL if full => read_create(arguments).and_then(check_create),
        UPDATE_TOOL if full => read_update(arguments).and_then(check_update),
        COMMENT_TOOL if full => read_comment(arguments).and_then(check_comment),
        _ => return None,
    })
}

/// The fields of one call. Each refusal names the field at fault, which a
/// derived decoder does not do for a wrong type (PRT-FR-EAYN).
struct Fields(Map<String, Value>);

impl Fields {
    fn of(arguments: Value, known: &[&str]) -> Result<Self, String> {
        let fields = match arguments {
            Value::Null => Map::new(),
            Value::Object(fields) => fields,
            _ => return Err("The arguments must be one object.".to_string()),
        };
        if let Some(field) = fields.keys().find(|key| !known.contains(&key.as_str())) {
            let known: Vec<String> = known.iter().map(|name| format!("`{name}`")).collect();
            return Err(format!(
                "The field `{field}` is not known. The fields are {}.",
                known.join(", ")
            ));
        }
        Ok(Fields(fields))
    }

    fn take<T>(
        &mut self,
        field: &str,
        rule: &str,
        read: impl FnOnce(&Value) -> Option<T>,
    ) -> Result<Option<T>, String> {
        match self.0.remove(field) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => {
                read(&value).map(Some).ok_or_else(|| format!("The field `{field}` must be {rule}."))
            }
        }
    }

    fn text(&mut self, field: &str) -> Result<Option<String>, String> {
        self.take(field, "a text", |value| value.as_str().map(str::to_string))
    }

    fn needed_text(&mut self, field: &str) -> Result<String, String> {
        self.text(field)?.ok_or_else(|| format!("The field `{field}` is missing."))
    }

    fn flag(&mut self, field: &str) -> Result<Option<bool>, String> {
        self.take(field, "true or false", Value::as_bool)
    }

    fn id(&mut self, field: &str) -> Result<Option<u64>, String> {
        self.take(field, "a whole number above 0", |value| value.as_u64().filter(|n| *n > 0))
    }
}

fn read_number(arguments: Value) -> Result<Read, String> {
    Ok(Read { number: Fields::of(arguments, &["number"])?.id("number")? })
}

fn read_create(arguments: Value) -> Result<Create, String> {
    let mut fields = Fields::of(arguments, &["title", "body", "base", "draft"])?;
    Ok(Create {
        title: fields.needed_text("title")?,
        body: fields.needed_text("body")?,
        base: fields.text("base")?,
        draft: fields.flag("draft")?,
    })
}

fn read_update(arguments: Value) -> Result<Update, String> {
    let mut fields = Fields::of(arguments, &["number", "title", "body", "ready"])?;
    Ok(Update {
        number: fields.id("number")?,
        title: fields.text("title")?,
        body: fields.text("body")?,
        ready: fields.flag("ready")?,
    })
}

fn read_comment(arguments: Value) -> Result<Comment, String> {
    let mut fields = Fields::of(arguments, &["number", "body", "reply_to"])?;
    Ok(Comment {
        number: fields.id("number")?,
        body: fields.needed_text("body")?,
        reply_to: fields.id("reply_to")?,
    })
}

fn check_title(title: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("The field `title` is blank. Write what the pull request does.".to_string());
    }
    if title.chars().any(char::is_control) {
        return Err("The field `title` holds a control character. Write one line.".to_string());
    }
    at_most("title", title, TITLE_LIMIT)
}

fn at_most(field: &str, text: &str, limit: usize) -> Result<(), String> {
    if text.chars().count() > limit {
        return Err(format!("The field `{field}` is longer than {limit} characters."));
    }
    Ok(())
}

fn check_create(create: Create) -> Result<Call, String> {
    check_title(&create.title)?;
    at_most("body", &create.body, BODY_LIMIT)?;
    if create.base.as_deref().is_some_and(|base| base.trim().is_empty()) {
        return Err("The field `base` is blank. Name a branch, or leave it out.".to_string());
    }
    Ok(Call::Create(create))
}

fn check_update(update: Update) -> Result<Call, String> {
    if update.ready == Some(false) {
        return Err("The field `ready` can only be true. Leave it out.".to_string());
    }
    if update.title.is_none() && update.body.is_none() && update.ready.is_none() {
        return Err("Give at least one of `title`, `body`, and `ready`.".to_string());
    }
    if let Some(title) = &update.title {
        check_title(title)?;
    }
    at_most("body", update.body.as_deref().unwrap_or_default(), BODY_LIMIT)?;
    Ok(Call::Update(update))
}

fn check_comment(comment: Comment) -> Result<Call, String> {
    if comment.body.trim().is_empty() {
        return Err("The field `body` is blank. Write the comment.".to_string());
    }
    at_most("body", &comment.body, BODY_LIMIT)?;
    Ok(Call::Comment(comment))
}
