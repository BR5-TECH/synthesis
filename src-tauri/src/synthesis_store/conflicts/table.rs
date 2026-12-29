//! CFR-FR-IFHX: the join of a TOML record by its keys. The joined file keeps the
//! layout and the unknown keys of the side that it starts from. Pure.

use serde_json::Value;
use toml_edit::{DocumentMut, Item, Table};

use super::pieces::{long_text, outcome, set, Clash, Joined, Outcome, Piece, PieceKind};

/// CFR-FR-GKRP: the keys that hold a save time.
const TIMES: [&str; 2] = ["updatedAt", "updated_at"];

/// Join two versions of a record. `None` where one of them is no TOML.
pub fn join(before: &str, here: &str, there: &str) -> Option<Joined> {
    let read = |text: &str| text.parse::<DocumentMut>().ok();
    let (before, here, there) = (read(before)?, read(here)?, read(there)?);
    let mut result = there.clone();
    let mut walk = Walk { clashes: Vec::new(), fitted: 0, path: Vec::new() };
    walk.table(before.as_table(), here.as_table(), there.as_table(), result.as_table_mut());
    Some(Joined { text: result.to_string(), clashes: walk.clashes, fitted: walk.fitted })
}

/// The keys that hold a text of a person, also where it has one line.
const TEXTS: [&str; 3] = ["body", "instructions", "draftTemplate"];

struct Walk {
    clashes: Vec<Clash>,
    fitted: usize,
    path: Vec<String>,
}

impl Walk {
    fn table(&mut self, before: &Table, here: &Table, there: &Table, out: &mut Table) {
        let mut keys: Vec<String> = here.iter().map(|(key, _)| key.to_string()).collect();
        let more = there.iter().map(|(key, _)| key.to_string());
        keys.extend(more.filter(|key| !here.contains_key(key)));
        for key in keys {
            let of = |table: &Table| table.get(&key).filter(|item| !item.is_none()).cloned();
            self.path.push(key.clone());
            self.key(&key, of(before), of(here), of(there), out);
            self.path.pop();
        }
    }

    fn key(
        &mut self,
        key: &str,
        before: Option<Item>,
        here: Option<Item>,
        there: Option<Item>,
        out: &mut Table,
    ) {
        let (b, h, t) = (value(&before), value(&here), value(&there));
        match outcome(&b, &h, &t) {
            Outcome::Same => return,
            Outcome::There => {
                self.fitted += 1;
                return;
            }
            Outcome::Here => {
                self.fitted += 1;
                put_item(out, key, here);
                return;
            }
            Outcome::Clash => {}
        }
        // Both sides changed it. A table joins by its own keys.
        if let (Some(Item::Table(h)), Some(Item::Table(t))) = (&here, &there) {
            let empty = Table::new();
            let b = before.as_ref().and_then(Item::as_table).unwrap_or(&empty);
            if let Some(Item::Table(inner)) = out.get_mut(key) {
                self.table(b, h, t, inner);
            }
            return;
        }
        if TIMES.contains(&key) {
            if h.as_ref().and_then(Value::as_str) > t.as_ref().and_then(Value::as_str) {
                put_item(out, key, here);
            }
            return;
        }
        if let (Some(h), Some(t)) = (strings(&h), strings(&t)) {
            let merged = set(&strings(&b).unwrap_or_default(), &h, &t);
            self.fitted += 1;
            put_item(
                out,
                key,
                Some(toml_edit::value(merged.into_iter().collect::<toml_edit::Array>())),
            );
            return;
        }
        let text = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).map(str::to_string);
        if let (Some(h), Some(t)) = (text(&h), text(&t)) {
            if let Some(joined) = long_text(text(&b).as_deref(), &h, &t) {
                self.fitted += 1;
                put_item(out, key, Some(toml_edit::value(joined)));
                return;
            }
        }
        let is_long = |v: &Option<Value>| text(v).is_some_and(|s| s.trim_end().contains('\n'));
        let is_text = TEXTS.contains(&key) || is_long(&h) || is_long(&t);
        let is_table = [&here, &there].iter().any(|item| matches!(item, Some(Item::Table(_))));
        let kind = match (is_text, is_table) {
            (_, true) => PieceKind::Presence,
            (true, _) => PieceKind::Text,
            _ => PieceKind::Value,
        };
        self.clashes.push(Clash {
            piece: Piece { kind, key: self.path.clone(), passage: None },
            before: b,
            here: h,
            there: t,
        });
    }
}

fn put_item(table: &mut Table, key: &str, item: Option<Item>) {
    match item {
        Some(item) => {
            table.insert(key, item);
        }
        None => {
            table.remove(key);
        }
    }
}

/// An item as plain data, without its layout.
fn value(item: &Option<Item>) -> Option<Value> {
    fn of(value: &toml_edit::Value) -> Value {
        match value {
            toml_edit::Value::String(s) => Value::from(s.value().as_str()),
            toml_edit::Value::Integer(n) => Value::from(*n.value()),
            toml_edit::Value::Float(n) => Value::from(*n.value()),
            toml_edit::Value::Boolean(b) => Value::from(*b.value()),
            toml_edit::Value::Datetime(d) => Value::from(d.value().to_string()),
            toml_edit::Value::Array(a) => Value::Array(a.iter().map(of).collect()),
            toml_edit::Value::InlineTable(t) => {
                Value::Object(t.iter().map(|(k, v)| (k.to_string(), of(v))).collect())
            }
        }
    }
    fn table(table: &Table) -> Value {
        let entries = table.iter().filter_map(|(k, v)| Some((k.to_string(), entry(v)?)));
        Value::Object(entries.collect())
    }
    fn entry(item: &Item) -> Option<Value> {
        match item {
            Item::None => None,
            Item::Value(value) => Some(of(value)),
            Item::Table(inner) => Some(table(inner)),
            Item::ArrayOfTables(all) => Some(Value::Array(all.iter().map(table).collect())),
        }
    }
    entry(item.as_ref()?)
}

/// A list of words, or `None` for each other value.
fn strings(value: &Option<Value>) -> Option<Vec<String>> {
    let list = value.as_ref()?.as_array()?;
    list.iter().map(|entry| entry.as_str().map(str::to_string)).collect()
}

/// The value of a key now.
pub fn get(text: &str, key: &[String]) -> Option<Value> {
    let document = text.parse::<DocumentMut>().ok()?;
    let mut item = document.as_item();
    for part in key {
        item = item.as_table_like()?.get(part)?;
    }
    value(&Some(item.clone()))
}

/// The record with another value of a key. `None` removes the key.
pub fn put(text: &str, key: &[String], to: Option<&Value>) -> Option<String> {
    let mut document = text.parse::<DocumentMut>().ok()?;
    let (last, tables) = key.split_last()?;
    let mut table = document.as_table_mut();
    for part in tables {
        let entry = table.entry(part).or_insert_with(|| {
            let mut made = Table::new();
            made.set_implicit(true);
            Item::Table(made)
        });
        table = entry.as_table_mut()?;
    }
    put_item(
        table,
        last,
        match to {
            Some(value) => Some(item_of(value)?),
            None => None,
        },
    );
    Some(document.to_string())
}

fn item_of(value: &Value) -> Option<Item> {
    if let Value::Object(entries) = value {
        let mut table = Table::new();
        for (key, value) in entries {
            table.insert(key, item_of(value)?);
        }
        return Some(Item::Table(table));
    }
    // A list of records, for example `[[factory.components]]`.
    if let Value::Array(all) = value {
        let records: Option<Vec<Table>> =
            all.iter().map(|v| item_of(v)?.into_table().ok()).collect();
        if let Some(records) = records.filter(|records| !records.is_empty()) {
            return Some(Item::ArrayOfTables(records.into_iter().collect()));
        }
    }
    fn plain(value: &Value) -> Option<toml_edit::Value> {
        Some(match value {
            Value::String(s) => s.as_str().into(),
            Value::Bool(b) => (*b).into(),
            Value::Number(n) => match n.as_i64() {
                Some(n) => n.into(),
                None => n.as_f64()?.into(),
            },
            Value::Array(all) => {
                let entries: Option<Vec<toml_edit::Value>> = all.iter().map(plain).collect();
                toml_edit::Value::Array(entries?.into_iter().collect())
            }
            Value::Object(entries) => {
                let mut table = toml_edit::InlineTable::new();
                for (key, value) in entries {
                    table.insert(key, plain(value)?);
                }
                toml_edit::Value::InlineTable(table)
            }
            Value::Null => return None,
        })
    }
    plain(value).map(toml_edit::value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn keys(joined: &Joined) -> Vec<(String, PieceKind)> {
        joined.clashes.iter().map(|c| (c.piece.key.join("/"), c.piece.kind)).collect()
    }

    // CFR-FR-IFHX, CFR-FR-GKRP, CFR-FR-KNXU: changes that fit.
    #[test]
    fn different_keys_join() {
        for (case, before, here, there, joined) in [
            (
                "neighboring keys",
                "a = 1\nb = 1\n",
                "a = 2\nb = 1\n",
                "a = 1\nb = 2\n",
                "a = 2\nb = 2\n",
            ),
            (
                "a key that no build knows",
                "a = 1\n",
                "a = 2\n",
                "a = 1\nnew = \"x\" # why\n",
                "a = 2\nnew = \"x\" # why\n",
            ),
            (
                "a save time",
                "n = 1\nupdatedAt = \"1\"\n",
                "n = 2\nupdatedAt = \"3\"\n",
                "n = 1\nupdatedAt = \"2\"\n",
                "n = 2\nupdatedAt = \"3\"\n",
            ),
            (
                "inside one table",
                "[t]\na = 1\nb = 1\n",
                "[t]\na = 2\nb = 1\n",
                "[t]\na = 1\nb = 2\n",
                "[t]\na = 2\nb = 2\n",
            ),
            (
                "two new tables",
                "",
                "[t.\"x/a.md\"]\nk = 1\n",
                "[t.\"b.md\"]\nk = 2\n",
                "[t.\"b.md\"]\nk = 2\n\n[t.\"x/a.md\"]\nk = 1\n",
            ),
            (
                "a list",
                "l = [\"a\", \"b\"]\n",
                "l = [\"a\", \"b\", \"c\"]\n",
                "l = [\"b\", \"d\"]\n",
                "l = [\"b\", \"c\", \"d\"]\n",
            ),
            ("removed on one side", "a = 1\nb = 1\n", "b = 1\n", "a = 1\nb = 2\n", "b = 2\n"),
        ] {
            let result = join(before, here, there).unwrap();
            assert_eq!(result.clashes, [], "{case}");
            let read = |text: &str| text.parse::<toml::Value>().unwrap();
            assert_eq!(read(&result.text), read(joined), "{case}\n{}", result.text);
            assert_eq!(result.text.contains('#'), joined.contains('#'), "{case}");
        }
        let long = |a: &str, b: &str| format!("i = \"\"\"\n{a}\n\n{b}\n\"\"\"\n");
        let result = join(&long("A", "B"), &long("A2", "B"), &long("A", "B2"));
        assert_eq!(get(&result.unwrap().text, &["i".into()]), Some(json!("A2\n\nB2\n")));
    }

    // CFR-FR-FLBQ: one key, two values.
    #[test]
    fn one_key_with_two_values_is_a_conflict() {
        for (case, before, here, there, key, kind) in [
            ("a value", "a = 4\n", "a = 6\n", "a = 2\n", "a", PieceKind::Value),
            (
                "a key in a table",
                "[t]\na = 1\n",
                "[t]\na = 2\n",
                "[t]\na = 3\n",
                "t/a",
                PieceKind::Value,
            ),
            ("removed and changed", "a = 1\n", "", "a = 3\n", "a", PieceKind::Value),
            (
                "a table that is removed",
                "[t.x]\nk = 1\ns = 1\n",
                "",
                "[t.x]\nk = 2\ns = 1\n",
                "t",
                PieceKind::Presence,
            ),
            (
                "a long text",
                "i = \"A\\nB\"\n",
                "i = \"A\\nX\"\n",
                "i = \"A\\nY\"\n",
                "i",
                PieceKind::Text,
            ),
        ] {
            let result = join(before, here, there).unwrap();
            assert_eq!(keys(&result), [(key.to_string(), kind)], "{case}");
            let path = &result.clashes[0].piece.key;
            assert_eq!(get(&result.text, path), get(there, path), "{case}");
            // CFR-FR-GNVQ: the other order keeps the value of this computer.
            let mine = join(before, there, here).unwrap().swapped();
            assert_eq!(get(&mine.text, path), get(here, path), "{case}");
            assert_eq!(mine.clashes[0].here, result.clashes[0].here, "{case}");
            // The waiting value can take the place of the other one.
            let put = put(&result.text, path, result.clashes[0].here.as_ref()).unwrap();
            assert_eq!(get(&put, path), get(here, path), "{case}");
        }
        assert_eq!(join("a = 1", "a = ", "a = 2"), None);
    }
}
