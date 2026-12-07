use globset::{Glob, GlobMatcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const INDEX_VERSION: u32 = 0;

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Clone)]
pub struct File {
    pub name: String,
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Index {
    pub version: u32,
    pub files: BTreeMap<String, Vec<String>>,
}

impl Index {
    pub fn new() -> Self {
        Index {
            version: INDEX_VERSION,
            files: BTreeMap::new(),
        }
    }

    /// List the `Index`'s files that have all of the required tags and return them in a `Vec<File>`.
    pub fn list_files(&self, required_tags: &Vec<String>) -> Vec<File> {
        let files_list: Vec<File> = self
            .files
            .iter()
            .filter(|(_, tags)| {
                return required_tags
                    .iter()
                    .all(|required_tag| tags.contains(required_tag));
            })
            .map(|(name, tags)| File {
                name: name.clone(),
                tags: tags.clone(),
            })
            .collect();

        return files_list;
    }

    /// Match the `Index`'s files to the given pattern and return the matches in a `Vec<File>`.
    pub fn match_files(&self, pattern: &str) -> Vec<File> {
        let mut matches: Vec<File> = Vec::new();

        let matcher: GlobMatcher = match Glob::new(pattern) {
            Ok(pattern) => pattern.compile_matcher(),
            Err(_) => return matches,
        };

        for (name, tags) in &self.files {
            if !matcher.is_match(name) {
                continue;
            }

            matches.push(File {
                name: name.clone(),
                tags: tags.clone(),
            })
        }

        return matches;
    }
}
