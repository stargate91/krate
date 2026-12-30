mod cover;
mod cover_export;
mod engine;
mod io_steps;
mod paths;
mod pure;
mod text;
mod types;

pub use cover::{
    CoverBatchResult, CoverModifyOp, apply_cover_modify_to_list, run_cover_batch, run_cover_modify,
};

pub use engine::{apply_action_group, apply_batch_action, preview_batch_action};
pub use pure::{apply_in_memory_batch_action, preview_action_group};
pub use paths::{
    collect_directory_renames, collect_filename_renames, resolve_directory_target,
    resolve_directory_target_with_rules,
};
pub use text::{
    SUPPORTED_CODEPAGES, convert_codepage_str, to_sentence_case, to_sentence_case_with_options,
    to_title_case, to_title_case_with_delimiters, to_title_case_with_options, trim_spaces,
};
pub use types::{
    ActionGroup, BatchAction, BatchPreviewChange, CaseMode, CoverBatchAction, CoverExportOverwrite,
    FieldTarget, GroupedActionGroups, default_action_groups, group_action_groups_by_folder,
};
