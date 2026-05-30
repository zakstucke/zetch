use std::{
    collections::{HashMap, hash_map::Entry},
    path::Path,
};

use once_cell::sync::Lazy;
use parking_lot::Mutex;
use pyo3::{
    ffi::c_str,
    prelude::*,
    types::{PyDict, PyList, PyTuple},
};
use pythonize::pythonize;

use crate::{prelude::*, state::State};

static PY_CONTEXT: Lazy<Mutex<Option<PyObject>>> = Lazy::new(Mutex::default);
static PY_USER_FUNCS: Lazy<Mutex<HashMap<String, PyObject>>> = Lazy::new(Mutex::default);

pub fn load_custom_exts(
    exts: &[String],
    state: &State,
) -> Result<HashMap<String, PyObject>, Report<Zerr>> {
    // Don't touch python if unneeded:
    if exts.is_empty() {
        return Ok(HashMap::new());
    }

    Python::with_gil(|py| {
        // Pythonize a copy of the context and add to the global PY_CONTEXT so its usable from zetch.context():
        let mut py_ctx = PY_CONTEXT.lock();

        if py_ctx.is_some() {
            return Err(zerr!(
                Zerr::InternalError,
                "Custom extensions loaded more than once."
            ));
        }

        let py_ctx_inner = pythonize(py, &state.ctx)
            .context(Zerr::InternalError)?
            .into_pyobject(py)
            .context(Zerr::InternalError)?;
        *py_ctx = Some(py_ctx_inner.clone().into());

        // Create a custom zetch module in python to hold the context and register function:
        let zetch_module = PyModule::new(py, "zetch")
            .context(Zerr::InternalError)?
            .into_pyobject(py)
            .context(Zerr::InternalError)?;

        // Create a CONTEXT var that stores py_ctx_inner:
        zetch_module
            .setattr("CONTEXT", py_ctx_inner)
            .context(Zerr::InternalError)?;

        // Empty list to store the user functions before they're processed:
        zetch_module
            .setattr("__ZETCH_PY_FNS", PyList::empty(py))
            .context(Zerr::InternalError)?;

        // Create a context() function that returns zetch.CONTEXT for backwards compatibility,
        // and the register_function() decorator to register custom functions:
        let py_callback_fns = PyModule::from_code(
            py,
            c_str!(
                r#"
def context():
    import zetch
    return zetch.CONTEXT

def register_function(fn):
    import zetch
    zetch.__ZETCH_PY_FNS.append(fn)
"#
            ),
            c_str!("zetch_callback_fns.py"),
            c_str!("zetch_callback_fns"),
        )
        .context(Zerr::InternalError)?;
        zetch_module
            .setattr(
                "context",
                py_callback_fns
                    .getattr("context")
                    .context(Zerr::InternalError)?,
            )
            .context(Zerr::InternalError)?;
        zetch_module
            .setattr(
                "register_function",
                py_callback_fns
                    .getattr("register_function")
                    .context(Zerr::InternalError)?,
            )
            .context(Zerr::InternalError)?;

        // Add zetch to sys.modules so usable from scripts:
        let sys_modules = py
            .import("sys")
            .context(Zerr::InternalError)?
            .getattr("modules")
            .context(Zerr::InternalError)?;
        sys_modules
            .set_item("zetch", zetch_module.clone())
            .context(Zerr::InternalError)?;

        let syspath_src = py
            .import("sys")
            .context(Zerr::InternalError)?
            .getattr("path")
            .context(Zerr::InternalError)?;
        let syspath = syspath_src.downcast().map_err(|e| {
            zerr!(
                Zerr::InternalError,
                "Failed to get sys.path whilst importing custom extension: '{}'",
                e
            )
        })?;
        for extension_path in state.conf.engine.custom_extensions.iter() {
            let result: Result<(), Report<Zerr>> = (|| {
                // Get the parent dir of the file/module:
                let path = Path::new(extension_path);
                let parent = path.parent().ok_or_else(|| {
                    zerr!(
                        Zerr::InternalError,
                        "Failed to get parent of path '{}'",
                        extension_path
                    )
                })?;
                let name = path
                    .file_stem()
                    .ok_or_else(|| {
                        zerr!(
                            Zerr::InternalError,
                            "Failed to get file stem of path '{}'",
                            extension_path
                        )
                    })?
                    .to_str()
                    .ok_or_else(|| {
                        zerr!(
                            Zerr::InternalError,
                            "Failed to convert file stem to string of path '{}'",
                            extension_path
                        )
                    })?;
                syspath
                    .insert(
                        0,
                        parent
                            .canonicalize() // This was needed to fix after migrating from 0.23 weirdly
                            .context(Zerr::InternalError)?
                            .to_str()
                            .unwrap(),
                    )
                    .context(Zerr::InternalError)?;
                // confirm the file exists:
                if !path.exists() {
                    return Err(zerr!(
                        Zerr::InternalError,
                        "Custom extension '{}' does not exist.",
                        extension_path
                    ));
                }
                py.import(name)
                    .map_err(|e| zerr!(Zerr::CustomPyFunctionError, "{}", e))?;
                Ok(())
            })();

            if result.is_err() {
                return result.attach_with(|| {
                    format!("Failed to import custom extension '{extension_path}'.")
                });
            }
        }

        // Process all the registered custom functions:
        let py_fns_src = zetch_module
            .getattr("__ZETCH_PY_FNS")
            .context(Zerr::InternalError)?;
        let py_fns = py_fns_src
            .downcast::<PyList>()
            .map_err(|e| {
                zerr!(
                    Zerr::InternalError,
                    "Failed to get __ZETCH_PY_FNS from zetch module: '{}'",
                    e
                )
            })
            .context(Zerr::InternalError)?;
        for py_fn in py_fns.iter() {
            register_py_func(py, py_fn.clone())?;
        }

        Ok::<_, rootcause::Report<Zerr>>(())
    })?;

    // Extra the loaded user funcs, this fn is checked to only run once. So no need to clone and maintain global var.
    Ok(std::mem::take(&mut *PY_USER_FUNCS.lock()))
}

pub fn mini_values_to_py_params(
    py: Python,
    values: minijinja::value::Rest<minijinja::Value>,
) -> Result<(Bound<PyTuple>, Option<Bound<PyDict>>), Report<Zerr>> {
    // Loop over the values and extract the args and kwargs given to the func:
    let mut args = vec![];
    let mut kwargs: HashMap<String, minijinja::Value> = HashMap::new();
    for value in values.iter() {
        if value.is_kwargs() {
            for key in value.try_iter().context(Zerr::InternalError)? {
                let kwarg_val = value.get_item(&key).context(Zerr::InternalError)?;
                kwargs.insert(key.into(), kwarg_val);
            }
        } else {
            args.push(value);
        }
    }

    let py_args = PyTuple::new(
        py,
        args.into_iter()
            .map(|v| {
                let py_val = pythonize(py, v).context(Zerr::InternalError)?;
                Ok(py_val)
            })
            .collect::<Result<Vec<_>, Report<Zerr>>>()?,
    )
    .context(Zerr::InternalError)?;

    let py_kwargs = match kwargs.is_empty() {
        true => Ok::<_, Report<Zerr>>(None),
        false => {
            let dic = PyDict::new(py);
            for (key, value) in kwargs {
                let py_val = pythonize(py, &value).context(Zerr::InternalError)?;
                dic.set_item(key, py_val).context(Zerr::InternalError)?;
            }
            Ok(Some(dic))
        }
    }?;

    Ok((py_args, py_kwargs))
}

fn register_py_func(py: Python, py_fn: Bound<PyAny>) -> Result<(), Report<Zerr>> {
    let (module_name, fn_name) = (|| -> core::result::Result<_, PyErr> {
        let module_name = py_fn.getattr("__module__")?.extract::<String>()?;
        let fn_name = py_fn.getattr("__name__")?.extract::<String>()?;
        Ok((module_name, fn_name))
    })()
    .context(Zerr::InternalError)?;

    debug!("Registering custom function: '{}.{}'", module_name, fn_name);

    // Confirm it's a function:
    if !py_fn.is_callable() {
        return Err(zerr!(
            Zerr::CustomPyFunctionError,
            "Failed to register custom function: '{}.{}' as it's not a function",
            module_name,
            fn_name
        ));
    }

    let mut func_store = PY_USER_FUNCS.lock();

    // Raise error if something with the same name already registered:
    if let Entry::Vacant(e) = func_store.entry(fn_name.clone()) {
        e.insert(py_fn.into_pyobject(py).context(Zerr::InternalError)?.into());
    } else {
        return Err(zerr!(
            Zerr::CustomPyFunctionError,
            "Failed to register custom function: '{}.{}' as '{}' is already registered.",
            module_name,
            fn_name,
            fn_name
        ));
    }

    Ok(())
}
