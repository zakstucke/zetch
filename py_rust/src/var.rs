use std::ops::Deref;

use crate::{
    args::{ReadOutputFormat, VarCommand},
    prelude::*,
    state::State,
};

/// Read a finalised config variable.
pub async fn read_var(args: &crate::args::Args, read: &VarCommand) -> Result<(), Report<Zerr>> {
    let state = State::new(args).await?;

    // Only need to load the specific target:
    let target = state.load_var(read.var.as_str(), false).await?;

    // Handle different output formats:
    match read.output {
        ReadOutputFormat::Raw => match target.deref() {
            serde_json::Value::String(s) => println!("{s}"),
            target => println!(
                "{}",
                serde_json::to_string(&target).context(Zerr::InternalError)?
            ),
        },
        ReadOutputFormat::Json => println!(
            "{}",
            serde_json::to_string_pretty(&target).context(Zerr::InternalError)?
        ),
    }
    Ok(())
}
