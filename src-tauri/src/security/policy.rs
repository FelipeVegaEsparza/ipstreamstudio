use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PathPolicy {
    pub allowed_roots: Vec<PathBuf>,
}

impl PathPolicy {
    pub fn new(allowed_roots: Vec<PathBuf>) -> Self {
        Self { allowed_roots }
    }

    pub fn allows(&self, path: &Path) -> bool {
        if self.allowed_roots.is_empty() {
            return true;
        }
        let canon = match path.canonicalize() {
            Ok(p) => p,
            Err(_) => path.to_path_buf(),
        };
        self.allowed_roots.iter().any(|root| {
            let root = if root.is_absolute() {
                root.clone()
            } else {
                match std::env::current_dir() {
                    Ok(cwd) => cwd.join(root),
                    Err(_) => return false,
                }
            };
            canon.starts_with(&root)
        })
    }

    pub fn is_safe_relative(path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        !Path::new(path).components().any(|c| matches!(c, Component::ParentDir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_inside_root() {
        let p = PathPolicy::new(vec![PathBuf::from("/tmp")]);
        assert!(p.allows(Path::new("/tmp/foo/bar.mp3")));
        assert!(!p.allows(Path::new("/etc/passwd")));
    }

    #[test]
    fn empty_policy_allows_all() {
        let p = PathPolicy::new(vec![]);
        assert!(p.allows(Path::new("/anything")));
    }

    #[test]
    fn blocks_traversal() {
        assert!(!PathPolicy::is_safe_relative("../etc/passwd"));
        assert!(PathPolicy::is_safe_relative("music/foo.mp3"));
    }
}
