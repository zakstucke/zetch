use crate::{
    args::{self, get_version_info},
    init,
    prelude::*,
    read_write, render, replace_matcher, run_clap_command,
    state::State,
    var,
};

pub async fn arg_matcher(args: args::Args) -> Result<(), Report<Zerr>> {
    match &args.command {
        args::Command::Render(render) => {
            let mut state = State::new(&args).await?;
            render::render(render, &mut state).await?;
            Ok(())
        }
        args::Command::Var(read_var) => Ok(var::read_var(&args, read_var).await?),
        args::Command::Init(init) => Ok(init::init(init).await?),
        args::Command::Run(run) => Ok(run_clap_command::run(&args, run).await?),
        args::Command::ReplaceMatcher(replace) => {
            Ok(replace_matcher::replace(&args, replace).await?)
        }
        args::Command::Read(fargs) => Ok(read_write::handle_file_cmd(&args, fargs.into()).await?),
        args::Command::Put(fargs) => Ok(read_write::handle_file_cmd(&args, fargs.into()).await?),
        args::Command::Del(fargs) => Ok(read_write::handle_file_cmd(&args, fargs.into()).await?),
        args::Command::Version { output_format: _ } => {
            println!("zetch {}", get_version_info());
            Ok(())
        }
    }
}
