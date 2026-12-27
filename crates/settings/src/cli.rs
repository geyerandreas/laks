use clap::{Parser, Subcommand};
use core::option::Option;
use std::{fs, path::PathBuf};

use crate::settings::Settings;

#[derive(Parser)]
#[command(name = "laks", version, about)]
pub struct Cli {
    /// Path to configuration file
    #[arg(id = "config", short = 'c', long = "config", global = true)]
    pub config_file: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    Start,
    /// Configuration management commands
    Config {
        #[command(subcommand)]
        command: ConfigCommands,
    },
    // Only included in `cargo build` / `cargo run` (omitted in `--release`)
    #[cfg(debug_assertions)]
    /// Generate fake projects with multiple wheel versions
    Seed {
        /// Number of projects to generate
        #[arg(default_value_t = 10)]
        count: usize,
    },
}

#[derive(Subcommand)]
pub enum ConfigCommands {
    /// Initialize a new configuration file with default values
    Init {
        /// Output file path
        #[arg(short, long, default_value = "./laks.toml", value_name = "FILE")]
        output: PathBuf,
        /// Overwrite existing configuration file if it exists
        #[arg(short, long)]
        force: bool,
    },
    /// Show the current configuration
    Show {
        /// Path to the configuration file to show
        #[arg(short, long, default_value = "./laks.toml", value_name = "FILE")]
        config: PathBuf,
    },
}

pub enum CliResult {
    RunServer(ResolvedSettings),
    InitConfig,
    ShowConfig,
    #[cfg(debug_assertions)]
    SeedDatabase {
        count: usize,
        resolved: ResolvedSettings,
    },
}

pub fn parse_cli() -> CliResult {
    let cli = Cli::parse();

    let default = ResolvedSettings {
        settings: Settings::default(),
        config_path: None,
    };

    match cli.command {
        Commands::Start => {
            let config_path = cli.config_file.clone();
            let settings = match cli.config_file {
                Some(config_file) => Settings::load_from(&config_file).unwrap_or_else(|error| {
                    eprintln!("Error loading config file: {error}");
                    std::process::exit(1)
                }),
                None => default.settings,
            };
            CliResult::RunServer(ResolvedSettings {
                settings,
                config_path,
            })
        }
        Commands::Config {
            command: ConfigCommands::Init { output, force },
        } => {
            init_config(&output, force);
            CliResult::InitConfig
        }
        Commands::Config {
            command: ConfigCommands::Show { config },
        } => {
            show_config(&config);
            CliResult::ShowConfig
        }
        #[cfg(debug_assertions)]
        Commands::Seed { count } => {
            let config_path = cli.config_file.clone();
            let resolved = match cli.config_file {
                Some(config_file) => {
                    let content = fs::read_to_string(config_file)
                        .unwrap_or_else(|error| panic!("failed to read config: {error}"));
                    let settings = toml::from_str(&content)
                        .unwrap_or_else(|error| panic!("failed to parse config: {error}"));
                    ResolvedSettings {
                        settings,
                        config_path,
                    }
                }
                None => ResolvedSettings {
                    config_path,
                    ..default
                },
            };
            CliResult::SeedDatabase { count, resolved }
        }
    }
}

pub struct ResolvedSettings {
    pub settings: Settings,
    /// The `--config`/`-c` path the CLI was invoked with, if any. `None`
    /// means the server is running on in-memory defaults with no backing
    /// file; the settings API falls back to a default path in that case so
    /// settings changes still have somewhere to persist to.
    pub config_path: Option<PathBuf>,
}

fn init_config(output: &PathBuf, force: bool) {
    if output.exists() && !force {
        eprintln!(
            "Config already exists at {}. Use --force to overwrite.",
            output.display()
        );
        std::process::exit(1);
    }

    match toml::to_string_pretty(&Settings::default()) {
        Ok(toml) => match std::fs::write(output, toml) {
            Ok(()) => {
                println!("Configuration file created: {}", output.display());
            }
            Err(e) => {
                eprintln!("Error writing config file: {e}");
                std::process::exit(1)
            }
        },
        Err(e) => {
            eprintln!("Error serializing config: {e}");
            std::process::exit(1)
        }
    }
}

fn show_config(config: &PathBuf) {
    let settings = Settings::load_from(config).unwrap_or_else(|error| {
        eprintln!("Error loading config file: {error}");
        std::process::exit(1)
    });
    match toml::to_string_pretty(&settings) {
        Ok(toml) => println!("{toml}"),
        Err(e) => {
            eprintln!("Error serializing config: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cli, Commands};
    use clap::Parser;
    use std::path::PathBuf;

    #[test]
    fn config_flag_defaults_to_none_when_omitted() {
        let cli = Cli::try_parse_from(["laks", "start"]).expect("valid CLI invocation");
        assert_eq!(cli.config_file, None);
        assert!(matches!(cli.command, Commands::Start));
    }

    #[test]
    fn config_flag_is_accepted_before_the_subcommand() {
        let cli = Cli::try_parse_from(["laks", "--config", "custom.toml", "start"])
            .expect("a global flag must be accepted before the subcommand");
        assert_eq!(cli.config_file, Some(PathBuf::from("custom.toml")));
    }

    #[test]
    fn config_flag_is_accepted_after_the_subcommand() {
        let cli = Cli::try_parse_from(["laks", "start", "--config", "custom.toml"])
            .expect("a `global = true` flag must also be accepted after the subcommand");
        assert_eq!(cli.config_file, Some(PathBuf::from("custom.toml")));
    }

    #[test]
    fn config_flag_short_form_is_accepted() {
        let cli = Cli::try_parse_from(["laks", "-c", "custom.toml", "start"])
            .expect("the short `-c` alias must work");
        assert_eq!(cli.config_file, Some(PathBuf::from("custom.toml")));
    }
}
