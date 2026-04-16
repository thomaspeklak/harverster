use harvester::credentials;
use harvester::user_config::{self, InitConfigStatus};

pub fn cmd_setup() -> Result<(), String> {
    use harvester::api::HarvestClient;
    use harvester::models::Config;
    use std::io::{self, Write};

    print!("Harvest PAT: ");
    io::stdout()
        .flush()
        .map_err(|e| format!("stdout flush failed: {e}"))?;
    let mut pat = String::new();
    io::stdin()
        .read_line(&mut pat)
        .map_err(|e| format!("stdin read failed: {e}"))?;
    let pat = pat.trim().to_string();

    print!("Harvest Account ID: ");
    io::stdout()
        .flush()
        .map_err(|e| format!("stdout flush failed: {e}"))?;
    let mut account_id = String::new();
    io::stdin()
        .read_line(&mut account_id)
        .map_err(|e| format!("stdin read failed: {e}"))?;
    let account_id = account_id.trim().to_string();

    print!("Verifying credentials... ");
    io::stdout()
        .flush()
        .map_err(|e| format!("stdout flush failed: {e}"))?;
    let client = HarvestClient::new(&Config {
        pat: pat.clone(),
        account_id: account_id.clone(),
        ..Config::default()
    });
    match client.get_me() {
        Ok(user) => println!("ok ({} {})", user.first_name, user.last_name),
        Err(e) => {
            eprintln!("failed: {e}");
            eprintln!("Credentials NOT stored.");
            std::process::exit(1);
        }
    }

    match credentials::store_credentials(&pat, &account_id) {
        Ok(()) => println!("Credentials stored in OS keychain"),
        Err(e) => eprintln!("Error: {e}"),
    }

    Ok(())
}

pub fn cmd_config_init() {
    match user_config::init_user_config() {
        Ok(InitConfigStatus::Created(path)) => {
            println!("Created config file: {}", path.display());
            println!("Edit [theme] / [spy] values and restart harvester.");
        }
        Ok(InitConfigStatus::AlreadyExists(path)) => {
            println!("Config file already exists: {}", path.display());
        }
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}

pub fn cmd_config_path() {
    match user_config::config_path() {
        Ok(path) => println!("{}", path.display()),
        Err(err) => {
            eprintln!("Error: {err}");
            std::process::exit(1);
        }
    }
}
