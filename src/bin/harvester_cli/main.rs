mod setup_commands;
mod spy_commands;
mod timer_commands;

use std::env;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("harvester=info"))
        .init();
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");

    match cmd {
        "status" => timer_commands::cmd_status(),
        "today" => timer_commands::cmd_today(),
        "start" => timer_commands::cmd_start(&args[2..]),
        "stop" => timer_commands::cmd_stop(),
        "resume-last" => timer_commands::cmd_resume_last(),
        "sync" => timer_commands::cmd_sync(),
        "setup" => {
            if let Err(err) = setup_commands::cmd_setup() {
                eprintln!("Error: {err}");
                std::process::exit(1);
            }
        }
        "config" => cmd_config(&args[2..]),
        "spy" => spy_commands::cmd_spy(&args[2..]),
        _ => print_help(),
    }
}

fn print_help() {
    eprintln!(
        "harvester-cli - Harvest time tracking CLI

Usage: harvester-cli <command> [args]

Commands:
  status       Show running timer
  today        Show today's entries
  start        Start a timer (fuzzy match: harvester-cli start <query>)
  stop         Stop the running timer
  resume-last  Resume last task (or previous if one is running)
  sync         Sync projects and time entries from Harvest
  setup        Store credentials in OS keychain
  config       Manage user config (subcommands: init, path)
  spy          Spy tools (subcommands: daemon, status, pause, resume, matches, explain, logs, fix-note, apply, prompt, notify-test, reset)"
    );
}

fn cmd_config(args: &[String]) {
    let sub = args.first().map(String::as_str).unwrap_or("help");
    match sub {
        "init" => setup_commands::cmd_config_init(),
        "path" => setup_commands::cmd_config_path(),
        _ => print_config_help(),
    }
}

fn print_config_help() {
    eprintln!(
        "harvester-cli config

Usage:
  harvester-cli config init    Create default config.toml in user config dir
  harvester-cli config path    Print config file path"
    );
}
