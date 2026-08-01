use super::{filetype::FileType, langs, traverser::TravNode, utils::raise_invalid_path};
use crate::prelude::*;

static EMPTY_OBJ: &str = "{}";
static EMPTY_ARR: &str = "[]";

/// Handle putting.
///
/// Note the file should already be checked to be valid for the given type and so the initial load should raise `InternalError` if it fails (aka it shouldn't fail.)
pub fn handle_put(
    to_write_val: &serde_json::Value,
    path: &[&str],
    ft: FileType,
    file_contents: &str,
    only_if_missing: bool,
    allow_append: bool,
) -> Result<Option<String>, Error> {
    let mut manager = langs::Manager::new(ft, file_contents)?;
    let to_write_json = serde_json::to_string(&to_write_val).context(Error::InternalError)?;

    let mut modified = false;

    // To reaccess root to compile, need to drop traverser, hence block:
    {
        let trav = manager.traverser()?;
        for (path_index, key) in path.iter().enumerate() {
            let is_last = path_index == path.len() - 1;

            let active = trav.active()?;
            match active {
                TravNode::Array => {
                    let array_len = trav.array_len()?;

                    let index = if key.trim().to_lowercase() == "-1" {
                        if allow_append {
                            array_len
                        } else {
                            return Err(zerr!(
                                Error::InvalidPutValue,
                                "'-1' is a CLI-only shorthand for appending; use Document::push() to append to an array."
                            ));
                        }
                    } else {
                        trav.key_as_index(key)?
                    };

                    let mut push = false;
                    match index.cmp(&array_len) {
                        // Fine:
                        std::cmp::Ordering::Less => (),
                        // One greater than current max index, allow pushing onto end
                        std::cmp::Ordering::Equal => push = true,
                        // Out of bounds:
                        std::cmp::Ordering::Greater => {
                            return Err(raise_invalid_path!(
                                path,
                                path.len() - 1,
                                trav.active_as_serde()?
                            )
                            .attach(format!("Array index '{key}' is out of bounds.")));
                        }
                    }

                    let to_add = if is_last { &to_write_json } else { EMPTY_OBJ };

                    // If push is true means was missing, either way need to add, if last always replacing/adding:
                    if is_last || push {
                        if push {
                            trav.array_push(to_add)?;
                            modified = true;
                        } else {
                            if only_if_missing {
                                return Ok(None);
                            }

                            // Replacing an existing value, don't rewrite if identical value:
                            let existing = match trav.active_as_serde()? {
                                serde_json::Value::Array(mut arr) => arr.swap_remove(index),
                                _ => {
                                    return Err(zerr_int!(
                                        "Couldn't extract existing array value."
                                    ));
                                }
                            };
                            if &existing != to_write_val {
                                trav.array_set_index(index, to_add)?;
                                modified = true;
                            }
                        }
                    }
                    trav.array_enter(index)?;
                }
                TravNode::Object => {
                    let existing = match trav.active_as_serde()? {
                        serde_json::Value::Object(mut obj) => obj.remove(*key),
                        _ => return Err(zerr_int!("Couldn't extract existing object value.")),
                    };

                    if is_last {
                        if only_if_missing && existing.is_some() {
                            return Ok(None);
                        }
                        // Don't rewrite if the value already exists and is identical:
                        if existing.is_none() || (&existing.unwrap() != to_write_val) {
                            trav.object_set_key(key, &to_write_json)?;
                            modified = true;
                        }
                    } else if existing.is_none() {
                        // Fill in intermediary objects in puts if missing:
                        if let Some(Ok(_)) = path.get(path_index + 1).map(|next_key| {
                            if allow_append && next_key.trim().to_lowercase() == "-1" {
                                Ok(0)
                            } else {
                                trav.key_as_index(next_key)
                            }
                        }) {
                            trav.object_set_key(key, EMPTY_ARR)?;
                        } else {
                            trav.object_set_key(key, EMPTY_OBJ)?;
                        }
                        modified = true;
                    }

                    trav.object_enter(key)?;
                }
                TravNode::Other => {
                    return Err(raise_invalid_path!(
                        path,
                        path.len() - 1,
                        trav.active_as_serde()?
                    ));
                }
            }
        }
        trav.finish()?;
    };

    // Rewrite the file only if modified, if not don't want to touch:
    if modified {
        Ok(Some(manager.rewrite()?))
    } else {
        Ok(None)
    }
}
