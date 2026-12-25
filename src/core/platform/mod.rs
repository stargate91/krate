mod cli;
mod clipboard;
mod os;
mod paths;

pub use cli::{CliArgs, parse_cli_args, split_command_args};
pub use clipboard::{copy_cover_to_clipboard, paste_cover_from_clipboard};
pub use os::{get_volume_label, register_windows_explorer_menu, system_ansi_code_page};
pub use paths::{
    app_config_dir, default_library_db_path, default_logs_dir, detect_portable_dir,
    instance_lock_path,
};

