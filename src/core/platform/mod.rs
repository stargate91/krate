mod cli;
mod os;
mod paths;

pub use cli::{CliArgs, parse_cli_args, split_command_args};
pub use os::{get_volume_label, register_windows_explorer_menu};
pub use paths::{
    app_config_dir, default_library_db_path, detect_portable_dir, instance_lock_path,
};

