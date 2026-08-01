use super::{filetype::FileType, langs, traverser::TravNode, utils::raise_invalid_path};
use crate::prelude::*;

/// Handle reads prints the result to stdout in the user specified format.
///
/// Note the file should already be checked to be valid for the given type and so the initial load should raise `InternalError` if it fails (aka it shouldn't fail.)
pub fn handle_read<S: AsRef<str>>(
    path: impl IntoIterator<Item = S>,
    ft: FileType,
    file_contents: &str,
) -> Result<serde_json::Value, Error> {
    let path = path
        .into_iter()
        .map(|s| s.as_ref().to_string())
        .collect::<Vec<_>>();
    let mut manager = langs::Manager::new(ft, file_contents)?;

    let trav = manager.traverser()?;

    for key in &path {
        match trav.active()? {
            TravNode::Array => {
                let index = trav.key_as_index(key)?;

                if index >= trav.array_len()? {
                    return Err(
                        raise_invalid_path!(path, path.len() - 1, trav.active_as_serde()?)
                            .attach(format!("Array index '{key}' is out of bounds.")),
                    );
                }

                trav.array_enter(index)?;
            }
            TravNode::Object => {
                if !trav.object_key_exists(key)? {
                    return Err(
                        raise_invalid_path!(path, path.len() - 1, trav.active_as_serde()?)
                            .attach(format!("Object key '{key}' does not exist.")),
                    );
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

    let as_serde = trav.active_as_serde()?;

    trav.finish()?;

    Ok(as_serde)
}
