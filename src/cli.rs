use crate::credentials;
use crate::db::Db;
use crate::service::{self, HarvestService};

/// Load credentials and open DB, or print error and exit.
pub fn load_service_or_exit() -> HarvestService {
    let config = credentials::load_config().unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        std::process::exit(1);
    });
    let db = service::open_db().unwrap_or_else(|| {
        eprintln!("Error: could not open database");
        std::process::exit(1);
    });
    HarvestService::new(config, db)
}

/// Open the database, or print error and exit.
pub fn open_db_or_exit() -> Db {
    service::open_db().unwrap_or_else(|| {
        eprintln!("Error: could not open database");
        std::process::exit(1);
    })
}
