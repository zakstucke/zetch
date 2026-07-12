use crate::{
    args::{self, get_version_info},
    prelude::*,
    read_write,
};

pub async fn arg_matcher(args: args::Args) -> Result<(), Error> {
    match &args.command {
        args::Command::Read(fargs) => Ok(read_write::handle_file_cmd(fargs.into()).await?),
        args::Command::Put(fargs) => Ok(read_write::handle_file_cmd(fargs.into()).await?),
        args::Command::Del(fargs) => Ok(read_write::handle_file_cmd(fargs.into()).await?),
        args::Command::Version { output_format: _ } => {
            println!("zetch {}", get_version_info());
            Ok(())
        }
    }
}
