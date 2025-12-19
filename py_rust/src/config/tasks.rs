use std::path::Path;

use futures::future::try_join_all;
use serde::{Deserialize, Serialize};

use crate::{
    prelude::*,
    state::{
        State,
        parent_state::{CACHED_STATE_ENV_VAR, store_parent_state},
    },
    timeit_async,
    utils::cmd::run_cmd,
};

pub static IN_TASK_ENV_VAR: &str = "ZETCH_IN_TASK";

pub fn parent_task_active() -> bool {
    std::env::var(IN_TASK_ENV_VAR).is_ok()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Task {
    pub commands: Vec<String>,
}

impl Task {
    /// Run the task, post tasks will be given the env var to the post ctx path.
    async fn run(
        &self,
        config_filepath: &Path,
        cached_config_loc: Option<&Path>,
    ) -> Result<(), Report<Zerr>> {
        // Make sure no recursion:
        if parent_task_active() {
            return Err(zerr!(
                Zerr::TaskRecursionError,
                "Tasks being run recursively. Make sure you're not running a zetch command that triggers tasks from inside tasks.\nE.g. 'zetch render'.\n\nHint: 'zetch render|var' commands in 'pre' tasks won't work with due to recursive task constraints,\n       however, 'zetch var' does work in 'post' tasks thanks to some internal magic."
            ));
        }

        let pre_or_post_str = if cached_config_loc.is_none() {
            "pre"
        } else {
            "post"
        };

        let config_dir = config_filepath.parent().ok_or_else(|| {
            zerr!(
                Zerr::InternalError,
                "Failed to get parent dir of config file: {}",
                config_filepath.display()
            )
        })?;

        let mut envvars = vec![];
        envvars.push((IN_TASK_ENV_VAR, "1".to_string()));
        if let Some(cached_config_loc) = cached_config_loc {
            envvars.push((
                CACHED_STATE_ENV_VAR,
                cached_config_loc.display().to_string(),
            ));
        }

        let desc = format!("Cmd ({pre_or_post_str})");
        timeit_async!(&desc, {
            run_cmd(config_dir, self.commands.as_slice(), &envvars)
        })
        .await?;

        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Default)]
pub struct Tasks {
    #[serde(default = "Vec::new")]
    pub pre: Vec<Task>,
    #[serde(default = "Vec::new")]
    pub post: Vec<Task>,
}

impl Tasks {
    /// Run the pre tasks in parallel that are given no special environment:
    pub async fn run_pre(&self, config_filepath: &Path) -> Result<(), Report<Zerr>> {
        // Run all in parallel:
        try_join_all(self.pre.iter().map(|task| {
            let config_filepath = config_filepath.to_owned();
            async move { task.run(&config_filepath, None).await }
        }))
        .await?;

        Ok(())
    }

    // Run the post tasks in parallel:
    pub async fn run_post(&self, conf: &State) -> Result<(), Report<Zerr>> {
        // Will cache the config so subcommands using it will work.
        let path_buf = store_parent_state(conf)?;
        let path = path_buf.as_path();

        try_join_all(self.post.iter().map(|task| {
            let path = path.to_owned();
            async move { task.run(&conf.final_config_path, Some(&path)).await }
        }))
        .await?;

        Ok(())
    }
}
