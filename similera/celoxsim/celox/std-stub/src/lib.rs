use std::path::Path; use veryl_path::{PathError, PathSet};
pub fn expand() -> Result<(), PathError> { Ok(()) }
pub fn paths(_: &Path) -> Result<Vec<PathSet>, PathError> { Ok(vec![]) }
