use crate::{args::RunCommand, prelude::*, render, state::State};

pub async fn run(args: &crate::args::Args, run: &RunCommand) -> Result<(), Report<Zerr>> {
    let mut state = State::new(args).await?;

    render::render(&run.render, &mut state).await?;

    let cmd_str = run.cmd.join(" ");
    let cmd = shell_words::split(&cmd_str)
        .context(Zerr::InternalError)
        .attach("Failed to parse command line arguments")?;

    let first_arg = if let Some(arg) = cmd.first() {
        arg
    } else {
        return Ok(());
    };

    let mut cmd = tokio::process::Command::new(first_arg);
    cmd.current_dir(&run.render.root);
    for arg in &run.cmd[1..] {
        cmd.arg(arg);
    }

    for entry in state.ctx.iter() {
        let key = entry.key();
        let serde_value = entry.value();
        let value = serde_json::to_string(serde_value)
            .context(Zerr::InternalError)
            .attach(format!("Failed to serialize env var '{key}'"))?;
        cmd.env(key, value);
    }

    let status = cmd
        .kill_on_drop(true)
        .status()
        .await
        .context(Zerr::UserCommandError)
        .attach_with(|| format!("Failed to run command: '{cmd_str}'"))?;
    if !status.success() {
        return Err(zerr!(
            Zerr::UserCommandError,
            "Command '{}' failed with status: {}",
            cmd_str,
            status
        ));
    }

    Ok(())
}
