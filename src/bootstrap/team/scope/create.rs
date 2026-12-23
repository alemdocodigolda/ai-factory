use super::{Files, safe_path};
use crate::bootstrap::team::evidence::require;
use std::{io, path::Path};

// A default macOS volume ignores case, so `src/Team` and `src/team` are one folder.
fn collides(known: &Path, new: &Path) -> bool {
    for (a, b) in known.iter().zip(new) {
        if !a.eq_ignore_ascii_case(b) {
            return false;
        }
        if a != b {
            return true;
        }
    }
    true
}

/// Add the files the operator allows the engineer to create. They stay empty until then.
pub fn create(base: &Files, selected: &mut Files, names: &[&str]) -> io::Result<()> {
    for &name in names {
        let path = Path::new(name);
        let taken = base
            .keys()
            .chain(selected.keys())
            .any(|k| collides(k, path));
        require(safe_path(name) && !taken, "Ficheiro novo inválido")?;
        selected.insert(path.into(), String::new());
    }
    Ok(())
}
