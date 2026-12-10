use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MANIFEST_VERSION: u32 = 0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,

    #[serde(default)]
    pub tags: BTreeMap<String, String>,

    #[serde(default)]
    pub patterns: BTreeMap<String, Vec<String>>,

    #[serde(default)]
    pub classifiers: BTreeMap<String, Vec<String>>,
}

impl Manifest {
    pub fn new() -> Self {
        Self::latest(BTreeMap::new(), BTreeMap::new(), BTreeMap::new())
    }

    pub fn latest(
        tags: BTreeMap<String, String>,
        patterns: BTreeMap<String, Vec<String>>,
        classifiers: BTreeMap<String, Vec<String>>,
    ) -> Self {
        Manifest {
            version: MANIFEST_VERSION,
            tags,
            patterns,
            classifiers,
        }
    }

    fn validate_tags<'a>(&self, tags: &[Tag], must_or_must_not_exist: bool) -> Result<(), String> {
        for tag in tags {
            match (must_or_must_not_exist, self.tags.contains_key(&tag.name)) {
                (true, false) => return Err(format!("Tag not found: \"{}\".", tag.name)),
                (false, true) => return Err(format!("Tag already exists: \"{}\".", tag.name)),
                _ => (),
            }
        }

        Ok(())
    }

    pub fn list_tags(&self) -> Vec<Tag> {
        self.tags
            .iter()
            .map(|(name, description)| Tag {
                name: name.clone(),
                description: description.clone(),
            })
            .collect()
    }

    /// Validates that every tag does not already exist.
    pub fn create_tags(&mut self, tags: Vec<Tag>) -> Result<Vec<Tag>, String> {
        self.validate_tags(&tags, false)?;

        for tag in &tags {
            self.tags.insert(tag.name.clone(), tag.description.clone());
        }

        Ok(tags)
    }

    /// Validates that every tag already exists.
    pub fn update_tags(&mut self, tags: Vec<Tag>) -> Result<Vec<Tag>, String> {
        self.validate_tags(&tags, true)?;

        for tag in &tags {
            self.tags.insert(tag.name.clone(), tag.description.clone());
        }

        Ok(tags)
    }

    pub fn delete_tags(&mut self, tags: Vec<String>) -> Result<Vec<Tag>, String> {
        let mut deleted_tags: Vec<Tag> = Vec::with_capacity(tags.len());

        for name in tags {
            if let Some(description) = self.tags.remove(&name) {
                deleted_tags.push(Tag { name, description });
            }
        }

        Ok(deleted_tags)
    }
}
