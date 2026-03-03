use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "grove",
    about = "Todo browser + worktree + tmuxinator launcher"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Browse todos, create worktree, launch layout (default)
    Browse,
}

impl Cli {
    pub fn effective_command(&self) -> Command {
        match &self.command {
            Some(cmd) => match cmd {
                Command::Browse => Command::Browse,
            },
            None => Command::Browse,
        }
    }
}
