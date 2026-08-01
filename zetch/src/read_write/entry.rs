use super::{
    delete::handle_delete, filetype::get_filetype, put::handle_put, read::handle_read,
    source::Source,
};
use crate::{
    args::{DelCommand, FileSharedArgs, PutCommand, ReadCommand, ReadOutputFormat},
    coerce::coerce,
    prelude::*,
};

pub enum FileCommand<'a> {
    Read(&'a ReadCommand),
    Put(&'a PutCommand),
    Delete(&'a DelCommand),
}

impl FileCommand<'_> {
    const fn shared(&self) -> &FileSharedArgs {
        match self {
            FileCommand::Read(cmd) => &cmd.shared,
            FileCommand::Put(cmd) => &cmd.shared,
            FileCommand::Delete(cmd) => &cmd.shared,
        }
    }
}

impl<'a> From<&'a ReadCommand> for FileCommand<'a> {
    fn from(cmd: &'a ReadCommand) -> Self {
        FileCommand::Read(cmd)
    }
}

impl<'a> From<&'a PutCommand> for FileCommand<'a> {
    fn from(cmd: &'a PutCommand) -> Self {
        FileCommand::Put(cmd)
    }
}

impl<'a> From<&'a DelCommand> for FileCommand<'a> {
    fn from(cmd: &'a DelCommand) -> Self {
        FileCommand::Delete(cmd)
    }
}

pub async fn handle_file_cmd(fargs: FileCommand<'_>) -> Result<(), Error> {
    let sargs = fargs.shared();

    let mut source = Source::new(&sargs.source)?;
    let file_contents = source.read()?;

    // Convert the . separated path into a Vec<&str>:
    let path = sargs.content_path.split('.').collect::<Vec<&str>>();

    // Zetch should be used for reading and writing to parts of files, not creating, deleting, reading full files which are very easy to do outside of zetch:
    if path.is_empty() {
        return Err(zerr!(Error::FilePathError, "Path cannot be empty."));
    }

    let ft = get_filetype(sargs, &file_contents, &source)?;
    match fargs {
        FileCommand::Delete(_dargs) => {
            if let Some(changed_content) = handle_delete(&path, ft, &file_contents)? {
                source.write(&changed_content)?;
            }
        }
        FileCommand::Put(pargs) => {
            let to_write_val = coerce(
                &serde_json::Value::String(pargs.put.clone()),
                pargs.coerce.as_ref(),
            )?;
            // The CLI accepts the `-1` append shorthand in the content path:
            if let Some(changed_content) =
                handle_put(&to_write_val, &path, ft, &file_contents, false, true)?
            {
                source.write(&changed_content)?;
            }
        }
        FileCommand::Read(rargs) => {
            let as_serde = handle_read(&path, ft, &file_contents)?;
            // Handle different output formats:
            match rargs.output {
                ReadOutputFormat::Raw => match as_serde {
                    serde_json::Value::String(s) => println!("{s}"),
                    as_serde => println!(
                        "{}",
                        serde_json::to_string(&as_serde).context(Error::InternalError)?
                    ),
                },
                ReadOutputFormat::Json => println!(
                    "{}",
                    serde_json::to_string(&as_serde).context(Error::InternalError)?
                ),
            }
        }
    }

    Ok(())
}
