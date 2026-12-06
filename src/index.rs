use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const INDEX_VERSION: u32 = 0;

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash)]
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

    /// Copies `Index` into a new `Vec<File>`.
    pub fn to_file_vec(&self, required_tags: &Vec<String>) -> Vec<File> {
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
}
