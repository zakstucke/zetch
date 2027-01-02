/// Simplifies creating path errs:
macro_rules! raise_invalid_path {
    ($path:expr, $cur_index:expr) => {
        zerr!(
            Error::FilePathError,
            "Invalid key '{}' at path location '{}'.",
            $path[$cur_index],
            $path[..$cur_index].join(".")
        )
    };
}

pub(crate) use raise_invalid_path;
