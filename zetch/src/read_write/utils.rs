/// Simplifies creating path errs:
macro_rules! raise_invalid_path {
    ($path:expr, $cur_index:expr, $parent:expr) => {
        zerr!(
            Error::FilePathError,
            "Invalid key '{}' at path location '{}'. Parent value below.",
            $path[$cur_index],
            $path[..$cur_index].join(".")
        )
        .attach($parent)
    };
}

pub(crate) use raise_invalid_path;
