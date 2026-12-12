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
    };

    match cli.command {
        Commands::Start => CliResult::RunServer(ResolvedSettings {
            settings: load_config(cli.config_file.as_ref()),
        }),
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
            let resolved = match cli.config_file {
                Some(config_file) => {
                    let content = fs::read_to_string(config_file)
                        .unwrap_or_else(|error| panic!("failed to read config: {error}"));
                    let settings = toml::from_str(&content)
                        .unwrap_or_else(|error| panic!("failed to parse config: {error}"));
                    ResolvedSettings { settings }
                }
                None => default,
            };
            CliResult::SeedDatabase { count, resolved }
        }
    }
}

pub struct ResolvedSettings {
    pub settings: Settings,
}

fn load_config(custom_path: Option<&PathBuf>) -> Settings {
    let path = custom_path
        .cloned()
        .unwrap_or_else(|| PathBuf::from("config.toml"));

    if path.exists() {
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Error reading config file {}: {}", path.display(), e));
        toml::from_str(&content)
            .unwrap_or_else(|e| panic!("Error parsing config file {}: {}", path.display(), e))
    } else if let Some(custom_path) = custom_path {
        panic!("Config file {} does not exist", custom_path.display());
    } else {
        Settings::default()
    }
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
    let settings = if config.exists() {
        load_config(Some(config))
    } else {
        Settings::default()
    };
    match toml::to_string_pretty(&settings) {
        Ok(toml) => println!("{toml}"),
        Err(e) => {
            eprintln!("Error serializing config: {e}");
            std::process::exit(1);
        }
    }
}
