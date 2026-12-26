use std::{borrow::BorrowMut, ops::Deref};

use toml_edit::{Decor, Formatted, InlineTable, Item, RawString, Table, Value};

use crate::{
    prelude::*,
    read_write::traverser::{TravNode, Traversable, Traverser},
};

pub fn handle_ensure_toml_table_header(
    path: &[&str],
    contents: &str,
) -> Result<Option<String>, Error> {
    // Keep partial conversions local until the whole path succeeds.
    let original = toml_edit::Document::parse(contents).context(Error::InternalError)?;
    let mut document = original.clone().into_mut();
    // The parser numbers explicit headers consecutively. Doubling gives existing
    // headers even positions and insertion boundaries odd positions. Hidden
    // tables stay unpositioned because they have no header to arrange or format.
    let mut append_position = 1;
    visit_tables_mut(document.as_table_mut(), &mut |table| {
        if let Some(ordinal) = table.position() {
            table.set_position(Some(ordinal * 2));
            append_position = append_position.max(ordinal * 2 + 1);
        }
        Ok(())
    })?;
    let mut insertion_position = 1;
    let mut original_item = Some(original.as_item());
    let mut parent = document.as_table_mut();

    let mut changed = false;
    let mut path = path.iter().copied().peekable();
    while let Some(name) = path.next() {
        let last = path.peek().is_none();
        // Append after this parent's descendants. If none have positions, inherit
        // the chosen boundary; otherwise step past an existing (even) header or
        // reuse a generated (odd) boundary for the rest of the path.
        let mut last_position = None;
        visit_tables_mut(parent, &mut |table| {
            last_position = last_position.max(table.position());
            Ok(())
        })?;
        insertion_position =
            last_position.map_or(insertion_position, |pos| pos + isize::from(pos % 2 == 0));
        original_item = original_item.and_then(|item| item.get(name));
        if !parent.contains_key(name) {
            let mut table = Table::new();
            table.set_position(last.then_some(insertion_position));
            table.set_implicit(!last);
            parent.insert(name, Item::Table(table));
            changed = true;
        }
        let (mut key, item) = parent
            .get_key_value_mut(name)
            .expect("existing or inserted key");
        if item.is_array() {
            let commented = value_has_comments(item.as_value().unwrap())
                || decor_has_comments(key.leaf_decor());
            // Child table headers require expanding the entire inline array to [[...]].
            let mut tables = std::mem::take(item).into_array_of_tables().map_err(|_| {
                zerr!(
                    Error::FilePathError,
                    "Expected a nonempty array of TOML tables at key {name:?}."
                )
            })?;
            if commented {
                return Err(zerr!(
                    Error::UnsupportedCommentLayout,
                    "{UNSUPPORTED_COMMENTS}"
                ));
            }
            // Sharing a boundary preserves array order: toml_edit's stable sort
            // keeps each element together with its subsequently expanded children.
            for table in tables.iter_mut() {
                table.set_position(Some(insertion_position));
            }
            *item = Item::ArrayOfTables(tables);
            key.leaf_decor_mut().clear();
            key.dotted_decor_mut().clear();
            changed = true;
        }
        if let Item::ArrayOfTables(tables) = item {
            // Only arrays interpret the next segment as an index; table keys stay literal.
            let Some(index) = path.next() else { break };
            let index = index
                .parse::<usize>()
                .map_err(|_| zerr!(Error::FilePathError, "Invalid TOML array index {index:?}."))?;
            parent = tables.get_mut(index).ok_or_else(|| {
                zerr!(
                    Error::FilePathError,
                    "TOML array index {index} is out of bounds."
                )
            })?;
            original_item = original_item.and_then(|item| item.get(index));
            continue;
        }
        if let Some(inline) = item.as_inline_table_mut() {
            let original_inline = original_item
                .and_then(Item::as_inline_table)
                .expect("converted inline table exists in the source");
            let mut table = expand_inline_table(inline, original_inline, key.leaf_decor())?;
            // Commented ancestors need visible headers to carry their comments.
            let commented = decor_has_comments(table.decor());
            let hide_header = !last && !commented;
            table.set_position((!hide_header).then_some(insertion_position));
            table.set_implicit(hide_header);
            table.set_dotted(hide_header);
            *item = Item::Table(table);
            key.leaf_decor_mut().clear();
            key.dotted_decor_mut().clear();
            changed = true;
        }
        let kind = item.type_name();
        let child = item.as_table_mut().ok_or_else(|| {
            zerr!(
                Error::FilePathError,
                "Expected a TOML table at key {name:?}, found {kind}."
            )
        })?;
        if last && (child.is_dotted() || child.is_implicit()) {
            for (path, _) in child.get_values() {
                check_comment_layout(decor_text(path.last().unwrap().leaf_decor().prefix()), "")?;
            }
            child.set_position(Some(insertion_position));
            child.set_dotted(false);
            child.set_implicit(false);
            changed = true;
        }
        parent = child;
    }

    if !changed {
        return Ok(None);
    }
    finish_header_layout(&mut document, insertion_position, append_position)?;
    Ok(Some(document.to_string()))
}

fn decor_text(raw: Option<&RawString>) -> &str {
    raw.and_then(RawString::as_str).unwrap_or_default()
}

const UNSUPPORTED_COMMENTS: &str = "Cannot expand this TOML comment layout safely. Move or remove the affected comments, or use explicit table headers first.";

fn check_comment_layout(prefix: &str, suffix: &str) -> Result<(), Error> {
    let mut saw_comment = false;
    for line in prefix.split_inclusive('\n') {
        if saw_comment && line.ends_with('\n') && line.trim().is_empty() {
            return Err(zerr!(
                Error::UnsupportedCommentLayout,
                "{UNSUPPORTED_COMMENTS}"
            ));
        }
        saw_comment |= line.trim_start().starts_with('#');
    }
    if suffix
        .split_once('\n')
        .is_some_and(|(_, rest)| rest.contains('#'))
    {
        return Err(zerr!(
            Error::UnsupportedCommentLayout,
            "{UNSUPPORTED_COMMENTS}"
        ));
    }
    Ok(())
}

fn decor_has_comments(decor: &Decor) -> bool {
    [decor.prefix(), decor.suffix()]
        .into_iter()
        .any(|raw| decor_text(raw).contains('#'))
}

fn value_has_comments(value: &Value) -> bool {
    decor_has_comments(value.decor())
        || match value {
            Value::Array(array) => {
                decor_text(Some(array.trailing())).contains('#')
                    || array.iter().any(value_has_comments)
            }
            Value::InlineTable(table) => {
                decor_text(Some(table.trailing())).contains('#')
                    || table.get_values().iter().any(|(path, value)| {
                        path.iter().any(|key| {
                            decor_has_comments(key.leaf_decor())
                                || decor_has_comments(key.dotted_decor())
                        }) || value_has_comments(value)
                    })
            }
            _ => false,
        }
}

fn visit_tables_mut(
    table: &mut Table,
    visit: &mut impl FnMut(&mut Table) -> Result<(), Error>,
) -> Result<(), Error> {
    visit(table)?;
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(child) => visit_tables_mut(child, visit)?,
            Item::ArrayOfTables(tables) => {
                for child in tables.iter_mut() {
                    visit_tables_mut(child, visit)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn finish_header_layout(
    document: &mut toml_edit::DocumentMut,
    insertion_position: isize,
    append_position: isize,
) -> Result<(), Error> {
    let mut trailing = String::new();
    if insertion_position == append_position && decor_text(Some(document.trailing())).contains('#')
    {
        decor_text(Some(document.trailing())).clone_into(&mut trailing);
        if !trailing.ends_with('\n') {
            trailing.push('\n');
        }
        document.set_trailing("");
    }
    // Boundary 1 is used only when there are no existing headers. Root values
    // and EOF comments can still precede the first generated header.
    let mut starts_document = insertion_position == 1
        && document.as_table().get_values().is_empty()
        && trailing.is_empty();
    visit_tables_mut(document.as_table_mut(), &mut |table| {
        // Only generated sections and their immediate successor need separators.
        let generated = table.position() == Some(insertion_position);
        let following = table.position() == Some(insertion_position + 1);
        if !generated && !following {
            return Ok(());
        }
        let prefix = decor_text(table.decor().prefix());
        check_comment_layout(prefix, "")?;
        let mut prefix = if generated {
            if prefix.contains('#') {
                format!("{}\n", prefix.trim())
            } else {
                String::new()
            }
        } else {
            prefix.to_owned()
        };
        let separated = prefix
            .split_once('\n')
            .is_some_and(|(line, _)| line.trim().is_empty());
        if !starts_document && !separated {
            prefix.insert(0, '\n');
        }
        if generated {
            // EOF comments stay before the first appended section, separated from it.
            prefix.insert_str(0, &trailing);
            trailing.clear();
            starts_document = false;
        }
        table.decor_mut().set_prefix(prefix);
        Ok(())
    })
}

fn expand_inline_table(
    inline: &InlineTable,
    original: &InlineTable,
    key_decor: &Decor,
) -> Result<Table, Error> {
    check_comment_layout(
        decor_text(key_decor.prefix()),
        decor_text(inline.decor().suffix()),
    )?;
    // into_table() formats away entry decorations. Copy the visual entries,
    // including dotted keys, while leaving nested values inline.
    let mut table = Table::new();
    *table.decor_mut() = key_decor.clone();
    table
        .decor_mut()
        .set_suffix(decor_text(inline.decor().suffix()));
    // get_values() groups dotted keys. Source spans recover comma order so
    // interleaved dotted entries keep their own after-comma comments.
    let mut entries: Vec<_> = original
        .get_values()
        .into_iter()
        .zip(inline.get_values())
        .map(|((path, _), entry)| {
            let position = path.last().unwrap().span().expect("parsed key span").start;
            (position, entry)
        })
        .collect();
    entries.sort_by_key(|(position, _)| *position);
    let mut prefix = entries.first().map_or("", |(_, (path, _))| {
        decor_text(path.last().unwrap().leaf_decor().prefix())
    });
    if !entries.is_empty() && prefix.split('\n').next().unwrap_or_default().contains('#') {
        return Err(zerr!(
            Error::UnsupportedCommentLayout,
            "{UNSUPPORTED_COMMENTS}"
        ));
    }
    for (index, (_, (path, value))) in entries.iter().enumerate() {
        let (leaf, parents) = path.split_last().expect("inline entry has a key");
        // A comment after a comma is stored on the next key (or in trailing()),
        // but belongs on this value. Later lines belong above the next entry.
        let (after_comma, next_prefix) = entries.get(index + 1).map_or_else(
            || (decor_text(Some(inline.trailing())), ""),
            |(_, (path, _))| {
                let text = decor_text(path.last().unwrap().leaf_decor().prefix());
                text.split_once('\n').unwrap_or((text, ""))
            },
        );
        let suffix: String = [decor_text(value.decor().suffix()), after_comma]
            .into_iter()
            .filter(|text| text.contains('#'))
            .collect();

        check_comment_layout(prefix, &suffix)?;

        let mut parent = &mut table;
        for key in parents {
            parent = parent
                .entry_format(key)
                .or_insert_with(|| {
                    let mut dotted = Table::new();
                    dotted.set_dotted(true);
                    dotted.set_implicit(true);
                    Item::Table(dotted)
                })
                .as_table_mut()
                .expect("dotted parent");
        }
        let mut key = (*leaf).clone();
        key.leaf_decor_mut().clear();
        if prefix.contains('#') {
            key.leaf_decor_mut()
                .set_prefix(format!("{}\n", prefix.trim()));
        }
        let mut value = (*value).clone();
        let decor = value.decor_mut();
        decor.clear();
        decor.set_suffix(suffix.trim_end());
        parent.insert_formatted(&key, Item::Value(value));
        prefix = next_prefix;
    }
    // Empty tables carry their interior comments above the header.
    if entries.is_empty() {
        let trailing = decor_text(Some(inline.trailing()));
        check_comment_layout(trailing, "")?;
        if trailing.contains('#') {
            let prefix = format!(
                "{}{}\n",
                decor_text(table.decor().prefix()),
                trailing.trim()
            );
            table.decor_mut().set_prefix(prefix);
        }
    }
    Ok(table)
}

pub type TomlTraverser<'t> = Traverser<Active<'t>>;

#[derive(Debug)]
enum Inner<'t> {
    Item(&'t mut Item),
    Value(&'t mut Value),
    Table(&'t mut Table),
}

#[derive(Debug)]
pub struct Active<'t> {
    inner: Inner<'t>,
}

impl<'t> From<&'t mut Item> for Active<'t> {
    fn from(val: &'t mut Item) -> Self {
        Active {
            inner: Inner::Item(val),
        }
    }
}

impl<'t> From<&'t mut Value> for Active<'t> {
    fn from(val: &'t mut Value) -> Self {
        Active {
            inner: Inner::Value(val),
        }
    }
}

impl<'t> From<&'t mut Table> for Active<'t> {
    fn from(val: &'t mut Table) -> Self {
        Active {
            inner: Inner::Table(val),
        }
    }
}

impl<'t, 'r> Traversable<'r> for TomlTraverser<'t> {
    fn active(&self) -> Result<TravNode, Error> {
        self.with_active(|active| {
            let handle_val = |val: &Value| -> Result<TravNode, Error> {
                Ok(match val {
                    Value::Array(_) => TravNode::Array,
                    Value::InlineTable(_) => TravNode::Object,
                    _ => TravNode::Other,
                })
            };

            let node = match &active.inner {
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val(val)?,
                    Item::Table(_) => TravNode::Object,
                    Item::ArrayOfTables(_) => TravNode::Array,
                    Item::None => TravNode::Other,
                },
                Inner::Value(val) => handle_val(val)?,
                Inner::Table(_) => TravNode::Object,
            };

            Ok(node)
        })
    }

    fn active_as_serde(&self) -> Result<serde_json::Value, Error> {
        self.with_active(|active| -> Result<serde_json::Value, Error> {
            Ok(match &active.inner {
                Inner::Item(item) => item_to_serde(item)?,
                Inner::Value(val) => value_to_serde(val)?,
                Inner::Table(tab) => item_to_serde(&Item::Table(tab.deref().clone()))?,
            })
        })
    }

    fn array_enter(&self, index: usize) -> Result<(), Error> {
        self.replace_active(|active| {
            macro_rules! handle_arr {
                ($arr:expr) => {
                    if $arr.len() > index {
                        if let Some(inner) = $arr.get_mut(index) {
                            Ok(inner.into())
                        } else {
                            Err(zerr_int!("Index in bounds already checked..."))
                        }
                    } else {
                        Err(zerr_int!(
                            "Index: '{}' is out of array bounds (array len: '{}')",
                            index,
                            $arr.len()
                        ))
                    }
                };
            }

            let handle_val = |val: &'t mut Value| -> Result<Active<'t>, Error> {
                match val {
                    toml_edit::Value::Array(arr) => {
                        handle_arr!(arr)
                    }
                    _ => Err(zerr_int!()),
                }
            };

            match active.inner {
                Inner::Value(val) => handle_val(val),
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val(val),
                    Item::ArrayOfTables(arr) => handle_arr!(arr),
                    _ => Err(zerr_int!()),
                },
                Inner::Table(_) => Err(zerr_int!()),
            }
        })
    }

    fn array_set_index(&self, index: usize, json_str: &'r str) -> Result<(), Error> {
        self.with_active(|active| {
            macro_rules! handle_val {
                ($val:expr) => {{
                    match $val {
                        toml_edit::Value::Array(arr) => {
                            // Maintain surrounding comments etc if replacing:
                            let new_val = maintain_decor_val(
                                serde_to_value(
                                    serde_json::from_str::<serde_json::Value>(json_str)
                                        .context(Error::InternalError)?,
                                )?,
                                arr.get(index),
                            );
                            arr.replace(index, new_val);
                            Ok(())
                        }
                        _ => Err(zerr_int!()),
                    }
                }};
            }

            match &mut active.inner {
                Inner::Value(val) => handle_val!(val),
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val!(val),
                    Item::ArrayOfTables(arr) => {
                        let mut table = serde_to_table(
                            serde_json::from_str::<serde_json::Value>(json_str)
                                .context(Error::InternalError)?,
                        )?;

                        // No in built replace for array tables, have to hack it together by extracting then replacing:
                        let mut extracted: Vec<Table> = vec![];
                        for _ in 0..arr.len() {
                            extracted.push(arr.get(0).unwrap().clone());
                            arr.remove(0);
                        }

                        // Apply any old surrounding comments/decor to the replaced item:
                        let old = extracted.get(index).ok_or_else(|| zerr_int!())?;
                        *table.decor_mut() = old.decor().clone();

                        // Replace:
                        extracted[index] = table;

                        // Rebuild:
                        for tab in extracted {
                            arr.push(tab);
                        }

                        Ok(())
                    }
                    Item::None | Item::Table(_) => Err(zerr_int!()),
                },
                Inner::Table(_) => Err(zerr_int!()),
            }
        })
    }

    fn array_len(&self) -> Result<usize, Error> {
        self.with_active(|active| match &active.inner {
            Inner::Value(val) => match val {
                toml_edit::Value::Array(arr) => Ok(arr.len()),
                _ => Err(zerr_int!()),
            },
            Inner::Item(item) => match &item {
                Item::Value(toml_edit::Value::Array(arr)) => Ok(arr.len()),
                Item::ArrayOfTables(arr) => Ok(arr.len()),
                _ => Err(zerr_int!()),
            },
            Inner::Table(_) => Err(zerr_int!()),
        })
    }

    fn array_push(&self, json_str: &'r str) -> Result<(), Error> {
        self.with_active(|active| {
            let json_value = serde_json::from_str::<serde_json::Value>(json_str)
                .context(Error::InternalError)?;

            macro_rules! handle_val {
                ($val:expr) => {
                    match $val {
                        toml_edit::Value::Array(arr) => {
                            arr.push(serde_to_value(json_value)?);
                            Ok(())
                        }
                        _ => Err(zerr_int!()),
                    }
                };
            }

            if let Inner::Item(item) = &mut active.inner {
                let replace = if let Item::Value(toml_edit::Value::Array(arr)) = item {
                    arr.is_empty()
                } else {
                    false
                };
                // Note also checking can be converted to a table, this was a bug before.
                if replace && serde_to_table(json_value.clone()).is_ok() {
                    **item = Item::ArrayOfTables(toml_edit::ArrayOfTables::default());
                }
            }

            match &mut active.inner {
                Inner::Value(val) => handle_val!(val),
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val!(val),
                    Item::ArrayOfTables(arr) => {
                        let table = serde_to_table(json_value)?;
                        arr.push(table);
                        Ok(())
                    }
                    Item::None | Item::Table(_) => Err(zerr_int!()),
                },
                Inner::Table(_) => Err(zerr_int!()),
            }
        })
    }

    fn array_delete_index(&self, index: usize) -> Result<(), Error> {
        self.with_active(|active| match active.inner.borrow_mut() {
            Inner::Value(val) => match val {
                toml_edit::Value::Array(arr) => {
                    arr.remove(index);
                    Ok(())
                }
                _ => Err(zerr_int!()),
            },
            Inner::Item(item) => match item.borrow_mut() {
                Item::Value(toml_edit::Value::Array(arr)) => {
                    arr.remove(index);
                    Ok(())
                }
                Item::ArrayOfTables(arr) => {
                    arr.remove(index);
                    Ok(())
                }
                _ => Err(zerr_int!()),
            },
            Inner::Table(_) => Err(zerr_int!()),
        })
    }

    fn object_enter(&self, key: &str) -> Result<(), Error> {
        self.replace_active(|active| {
            macro_rules! handle_obj {
                ($obj:expr) => {
                    if let Some(inner) = $obj.get_mut(key) {
                        Ok(inner.into())
                    } else {
                        Err(zerr_int!("Key missing..."))
                    }
                };
            }

            let handle_val = |val: &'t mut Value| -> Result<Active<'t>, Error> {
                match val {
                    toml_edit::Value::InlineTable(table) => {
                        handle_obj!(table)
                    }
                    _ => Err(zerr_int!()),
                }
            };

            match active.inner {
                Inner::Value(val) => handle_val(val),
                Inner::Table(tab) => handle_obj!(tab),
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val(val),
                    Item::Table(tab) => handle_obj!(tab),
                    Item::None | Item::ArrayOfTables(_) => Err(zerr_int!()),
                },
            }
        })
    }

    fn object_key_exists(&self, key: &str) -> Result<bool, Error> {
        self.with_active(|active| {
            let handle_val = |val: &Value| -> Result<bool, Error> {
                match val {
                    toml_edit::Value::InlineTable(table) => Ok(table.get(key).is_some()),
                    _ => Err(zerr_int!()),
                }
            };

            match &active.inner {
                Inner::Value(val) => handle_val(val),
                Inner::Table(tab) => Ok(tab.get(key).is_some()),
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val(val),
                    Item::Table(tab) => Ok(tab.get(key).is_some()),
                    Item::ArrayOfTables(_) | Item::None => Err(zerr_int!()),
                },
            }
        })
    }

    fn object_set_key(&self, key: &'r str, json_str: &'r str) -> Result<(), Error> {
        self.with_active(|active| {
            let raw_new_val =
                serde_to_value(serde_json::from_str(json_str).context(Error::InternalError)?)?;

            macro_rules! new_val {
                ($table:expr) => {
                    maintain_decor_val(raw_new_val, $table.get(key))
                };
            }

            macro_rules! new_item {
                ($table:expr) => {
                    maintain_decor_item(Item::Value(raw_new_val), $table.get(key))
                };
            }

            macro_rules! replace {
                ($table:expr, $new_obj:expr) => {
                    // Keys in tables also have decor, maintain that if replacing:
                    let old_key_decor = $table
                        .key_mut(key)
                        .map(|k| (k.leaf_decor().clone(), k.dotted_decor().clone()));
                    $table.insert(key, $new_obj);
                    if let Some((old_leaf_decor, old_dotted_decor)) = old_key_decor {
                        if let Some(mut new_key) = $table.key_mut(key) {
                            *new_key.leaf_decor_mut() = old_leaf_decor;
                            *new_key.dotted_decor_mut() = old_dotted_decor;
                        }
                    }
                };
            }

            match &mut active.inner {
                Inner::Value(val) => match val {
                    toml_edit::Value::InlineTable(tab) => {
                        replace!(tab, new_val!(tab));
                    }
                    _ => return Err(zerr_int!()),
                },
                Inner::Table(tab) => {
                    replace!(tab, new_item!(tab));
                }
                Inner::Item(item) => match item {
                    Item::Value(val) => match val {
                        toml_edit::Value::InlineTable(tab) => {
                            replace!(tab, new_val!(tab));
                        }
                        _ => return Err(zerr_int!()),
                    },
                    Item::Table(tab) => {
                        replace!(tab, new_item!(tab));
                    }
                    Item::None | Item::ArrayOfTables(_) => return Err(zerr_int!()),
                },
            }

            Ok(())
        })
    }

    fn object_delete_key(&self, key: &str) -> Result<(), Error> {
        self.with_active(|active| {
            let handle_val = |val: &mut Value| -> Result<(), Error> {
                match val {
                    toml_edit::Value::InlineTable(table) => {
                        table.remove(key);
                        Ok(())
                    }
                    _ => Err(zerr_int!()),
                }
            };

            match &mut active.inner {
                Inner::Value(val) => handle_val(val),
                Inner::Table(tab) => {
                    tab.remove(key);
                    Ok(())
                }
                Inner::Item(item) => match item {
                    Item::Value(val) => handle_val(val),
                    Item::Table(tab) => {
                        tab.remove(key);
                        Ok(())
                    }
                    Item::None | Item::ArrayOfTables(_) => Err(zerr_int!()),
                },
            }
        })
    }

    fn finish(&self) -> Result<(), Error> {
        Ok(())
    }
}

fn value_to_serde(value: &Value) -> Result<serde_json::Value, Error> {
    Ok(match value {
        Value::String(s) => serde_json::Value::String(s.value().clone()),
        Value::Integer(i) => serde_json::Value::Number(serde_json::Number::from(*i.value())),
        Value::Float(f) => serde_json::Value::Number(
            serde_json::Number::from_f64(*f.value()).ok_or_else(|| {
                zerr!(
                    Error::InternalError,
                    "Could not convert Value::Float to serde_json::Number."
                )
            })?,
        ),
        Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
        Value::Datetime(dt) => serde_json::Value::String(dt.to_string()),
        Value::Array(arr) => {
            let mut vec = Vec::new();
            for val in arr {
                vec.push(value_to_serde(val)?);
            }
            serde_json::Value::Array(vec)
        }
        Value::InlineTable(tab) => {
            let mut obj = serde_json::Map::new();
            for (key, val) in tab {
                obj.insert(key.to_string(), value_to_serde(val)?);
            }
            serde_json::Value::Object(obj)
        }
    })
}

// Convert a value to a table (not an inline one, a proper one), raising a user error if its not possible.
#[track_caller]
fn serde_to_table(val: serde_json::Value) -> Result<Table, Error> {
    Ok(match val {
        serde_json::Value::Object(obj) => {
            let mut table = Table::new();
            for (key, val) in obj {
                table.insert(&key, Item::Value(serde_to_value(val)?));
            }
            table
        }
        _ => Err(zerr!(
            Error::InvalidPutValue,
            "Value is not an object, can't convert to table where a table is required. Obj: {}",
            serde_json::to_string(&val).unwrap_or_else(|_| "<serialization error>".to_string())
        ))?,
    })
}

fn item_to_serde(item: &Item) -> Result<serde_json::Value, Error> {
    Ok(match item {
        Item::None => serde_json::Value::Null,
        Item::Value(val) => value_to_serde(val)?,
        Item::Table(table) => {
            let mut obj = serde_json::Map::new();
            for (key, val) in table {
                obj.insert(key.to_string(), item_to_serde(val)?);
            }
            serde_json::Value::Object(obj)
        }
        Item::ArrayOfTables(arr) => {
            let mut vec = Vec::new();
            for table in arr {
                let mut obj = serde_json::Map::new();
                for (key, val) in table {
                    obj.insert(key.to_string(), item_to_serde(val)?);
                }
                vec.push(serde_json::Value::Object(obj));
            }
            serde_json::Value::Array(vec)
        }
    })
}

pub fn serde_to_value(val: serde_json::Value) -> Result<Value, Error> {
    Ok(match val {
        // User error as null can't be represented in toml:
        serde_json::Value::Null => Err(zerr!(
            Error::InvalidPutValue,
            "Null value not supported by toml format."
        ))?,
        serde_json::Value::Bool(b) => Value::Boolean(Formatted::new(b)),
        serde_json::Value::String(s) => Value::String(Formatted::new(s)),
        serde_json::Value::Number(n) => {
            if let Some(n) = n.as_i64() {
                Value::Integer(Formatted::new(n))
            } else if let Some(n) = n.as_f64() {
                Value::Float(Formatted::new(n))
            } else {
                return Err(zerr!(
                    Error::InternalError,
                    "Could not convert serde_json::Number to toml_edit::Value. Number: {:?}",
                    n
                ));
            }
        }
        serde_json::Value::Array(arr) => {
            let mut array = toml_edit::Array::default();
            for val in arr {
                array.push(serde_to_value(val)?);
            }
            Value::Array(array)
        }
        serde_json::Value::Object(obj) => {
            let mut table = toml_edit::InlineTable::default();
            for (key, val) in obj {
                table.insert(key, serde_to_value(val)?);
            }
            Value::InlineTable(table)
        }
    })
}

/// When replacing an item (arr or object), may be able to maintain some of the decor (e.g. comments) attached to the old.
fn maintain_decor_item(mut new: Item, old: Option<&Item>) -> Item {
    if let Some(old) = old {
        match (&mut new, old) {
            // Both values
            (Item::Value(new), Item::Value(old)) => {
                *new.decor_mut() = old.decor().clone();
            }
            // Both tables
            (Item::Table(new), Item::Table(old)) => {
                *new.decor_mut() = old.decor().clone();
            }
            // New is a value, old was a table
            (Item::Value(new), Item::Table(old)) => {
                *new.decor_mut() = old.decor().clone();
            }
            // New is a table, old was a value
            (Item::Table(new), Item::Value(old)) => {
                *new.decor_mut() = old.decor().clone();
            }

            // Arrays of tables don't seem to have decor:
            // (Item::Value(_), Item::ArrayOfTables(_)) => todo!(),
            // (Item::Table(_), Item::ArrayOfTables(_)) => todo!(),
            // (Item::ArrayOfTables(_), Item::Value(_)) => todo!(),
            // (Item::ArrayOfTables(_), Item::Table(_)) => todo!(),
            // (Item::ArrayOfTables(_), Item::ArrayOfTables(_)) => todo!(),

            // Anything with None obviously has no decor:
            // (Item::None, Item::None) => todo!(),
            // (Item::None, Item::Value(_)) => todo!(),
            // (Item::None, Item::Table(_)) => todo!(),
            // (Item::None, Item::ArrayOfTables(_)) => todo!(),
            // (Item::Value(_), Item::None) => todo!(),
            // (Item::Table(_), Item::None) => todo!(),
            // (Item::ArrayOfTables(_), Item::None) => todo!(),
            _ => {}
        }
    }

    new
}

/// When replacing a value, may be able to maintain some of the decor (e.g. comments) attached to the old.
fn maintain_decor_val(mut new: Value, old: Option<&Value>) -> Value {
    if let Some(old) = old {
        *new.decor_mut() = old.decor().clone();
    }
    new
}
