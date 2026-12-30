mod cli;
mod clipboard;
mod os;
mod paths;

pub use cli::{CliArgs, parse_cli_args, split_command_args};
pub use clipboard::{
    copy_cover_to_clipboard, copy_tags_to_system_clipboard, copy_text_to_clipboard,
    decode_tags_clipboard_payload, encode_tags_clipboard_payload, paste_cover_from_clipboard,
    paste_tags_from_system_clipboard,
};
pub use os::{get_volume_label, register_windows_explorer_menu, system_ansi_code_page};
pub use paths::{
    app_config_dir, default_library_db_path, default_logs_dir, detect_portable_dir,
    instance_lock_path,
};

