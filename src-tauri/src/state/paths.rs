use std::path::{Path, PathBuf};

/// `~/Library/Application Support/jobless-developer`
pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .expect("no data dir")
        .join("jobless-developer")
}

/// Run workspace: `<data>/runs/<id>/workspace`; artifacts: `<data>/runs/<id>/artifacts`;
/// per-stage pi dirs: `<data>/runs/<id>/pi/<stage id>`; base-branch snapshot of
/// `.jobless-developer/`: `<data>/runs/<id>/base`.
pub fn run_dir(data_dir: &Path, run_id: &str) -> PathBuf {
    data_dir.join("runs").join(run_id)
}
