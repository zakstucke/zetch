use std::cell::RefCell;

use crate::prelude::*;

#[derive(Debug)]
pub enum TravNode {
    Array,
    Object,
    Other,
}

pub struct Traverser<V> {
    active: RefCell<Option<V>>,
}

impl<V> Traverser<V> {
    pub const fn new(active: V) -> Self {
        Self {
            active: RefCell::new(Some(active)),
        }
    }

    pub fn replace_active(&self, cb: impl FnOnce(V) -> Result<V, Error>) -> Result<(), Error> {
        let new_active = {
            let active = self.active.borrow_mut().take();
            if let Some(active) = active {
                cb(active)?
            } else {
                return Err(zerr!(
                    Error::InternalError,
                    "Active value in traverser is None, this should never happen."
                ));
            }
        };
        *self.active.borrow_mut() = Some(new_active);
        Ok(())
    }

    pub fn with_active<R>(&self, cb: impl FnOnce(&mut V) -> Result<R, Error>) -> Result<R, Error> {
        let mut active = self.active.borrow_mut();
        if let Some(active) = &mut *active {
            cb(active)
        } else {
            Err(zerr!(
                Error::InternalError,
                "Active value in traverser is None, this should never happen."
            ))
        }
    }
}

pub trait Traversable<'r> {
    /// Get the active value as a `TravNode`, indicating if it's an array, object or something else.
    fn active(&self) -> Result<TravNode, Error>;

    /// Get the active value as a `serde_json::Value`, needing for error printing and outputting partials.
    fn active_as_serde(&self) -> Result<serde_json::Value, Error>;

    /// Move active to an array child at the given index.
    /// Already checked:
    /// - active is currently an array
    /// - index exists in current array
    ///
    /// Raise `InternalErr` on any problems.
    fn array_enter(&self, index: usize) -> Result<(), Error>;

    /// Replace a value in the active array.
    /// Already checked:
    /// - active is currently an array
    /// - Index is within bounds
    ///
    /// Raise `InternalErr` on any problems.
    fn array_set_index(&self, index: usize, json_str: &'r str) -> Result<(), Error>;

    /// Get the length of the active array.
    /// Already checked:
    /// - active is currently an array
    ///
    /// Raise `InternalErr` on any problems.
    fn array_len(&self) -> Result<usize, Error>;

    /// Push a value to the active array.
    /// Already checked:
    /// - active is currently an array
    ///
    /// Raise `InternalErr` on any problems.
    fn array_push(&self, json_str: &'r str) -> Result<(), Error>;

    /// Delete an index from an active array.
    /// Already checked:
    /// - active is currently an array
    /// - index exists in current array
    ///
    /// Raise `InternalErr` on any problems.
    fn array_delete_index(&self, index: usize) -> Result<(), Error>;

    /// Move active to an object child with the given key.
    /// Already checked:
    /// - active is currently an object
    /// - key exists in current object
    ///
    /// Raise `InternalErr` on any problems.
    fn object_enter(&self, key: &str) -> Result<(), Error>;

    /// Check if a key exists in an active object.
    /// Already checked:
    /// - active is currently an object
    ///
    /// Raise `InternalErr` on any problems.
    fn object_key_exists(&self, key: &str) -> Result<bool, Error>;

    /// Set a new value for a key in an active object.
    /// Already checked:
    /// - active is currently an object
    ///
    /// Raise `InternalErr` on any problems.
    fn object_set_key(&self, key: &'r str, json_str: &'r str) -> Result<(), Error>;

    /// Delete a key from an active object.
    /// Already checked:
    /// - active is currently an object
    /// - key exists in current object
    ///
    /// Raise `InternalErr` on any problems.
    fn object_delete_key(&self, key: &str) -> Result<(), Error>;

    /// Helper to convert a key to an index, erroring with all needed context if the key isn't a number.
    fn key_as_index(&self, key: &str) -> Result<usize, Error> {
        key.parse::<usize>()
            .context(Error::InternalError)
            .attach(format!("Array index '{key}' is not a number."))
    }

    /// Run any finalization needed at the end of the traverser's usage.
    fn finish(&self) -> Result<(), Error>;
}
