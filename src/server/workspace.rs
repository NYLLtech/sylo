use std::{collections::HashSet, fs, path::PathBuf};

use crate::{
    DIRECTORY_NAME, INDEX_FILE_NAME, MANIFEST_FILE_NAME,
    classifier::Matcher,
    index::{File, Index},
    manifest::{Manifest, Tag},
    utils::{load_index, load_manifest, write_index, write_manifest},
};

pub struct Workspace {
    pub root: PathBuf,
    manifest: Manifest,
    pub index: Index,
    matcher: Matcher,
}

impl Workspace {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let root: PathBuf = path.into();
        let sylo_directory: PathBuf = root.join(DIRECTORY_NAME);

        let manifest: Manifest = load_manifest(&sylo_directory.join(MANIFEST_FILE_NAME));
        let index: Index = load_index(&sylo_directory.join(INDEX_FILE_NAME));
        let matcher: Matcher = Matcher::new(&manifest);

        Workspace {
            root,
            manifest,
            index,
            matcher,
        }
    }

    pub fn get_manifest(&self) -> &Manifest {
        &self.manifest
    }

    pub fn get_matcher(&self) -> &Matcher {
        &self.matcher
    }

    pub fn add_files(&mut self, names: Vec<String>) -> Vec<File> {
        let matcher: &Matcher = self.get_matcher();

        let files: Vec<File> = names
            .into_iter()
            .map(|name| File {
                name: name.to_string(),
                tags: matcher.match_name(name),
            })
            .collect();

        let mut added_files: Vec<File> = Vec::with_capacity(files.len());

        for file in files {
            if self.index.files.contains_key(&file.name) {
                continue;
            }

            added_files.push(file.clone());
            self.index.files.insert(file.name, file.tags);
        }

        return added_files;
    }

    pub fn remove_files(&mut self, names: Vec<String>) -> Vec<File> {
        let mut removed_files: Vec<File> = Vec::with_capacity(names.len());

        for name in names {
            if let Some(tags) = self.index.files.remove(&name) {
                removed_files.push(File { name, tags });
            }
        }

        return removed_files;
    }

    pub fn create_tags(&mut self, tags: Vec<Tag>) -> Result<Vec<Tag>, String> {
        self.manifest.create_tags(tags)
    }

    pub fn update_tags(&mut self, tags: Vec<Tag>) -> Result<Vec<Tag>, String> {
        self.manifest.update_tags(tags)
    }

    pub fn delete_tags(&mut self, names: Vec<String>) -> Result<Vec<Tag>, String> {
        self.manifest.delete_tags(names)
    }

    /// Filters out unknown tags and duplicates
    fn filter_tags(&self, tags: Vec<String>) -> HashSet<String> {
        tags.into_iter()
            .filter(|tag| self.manifest.tags.contains_key(tag))
            .collect()
    }

    /// Assigns the known tags to the known files, skipping any that are already assigned.
    /// Returns the affected file names and the tags that were actually assigned.
    pub fn assign_tags(
        &mut self,
        names: Vec<String>,
        tags: Vec<String>,
    ) -> (Vec<String>, Vec<String>) {
        let tags: HashSet<String> = self.filter_tags(tags);

        let mut affected_names: Vec<String> = Vec::new();
        let mut assigned_tags: HashSet<String> = HashSet::new();

        for name in names {
            let file_tags: &mut Vec<String> = match self.index.files.get_mut(&name) {
                Some(file_tags) => file_tags,
                None => continue,
            };

            let mut has_changed: bool = false;

            for tag in &tags {
                if file_tags.contains(tag) {
                    continue;
                }

                file_tags.push(tag.clone());
                assigned_tags.insert(tag.clone());

                has_changed = true;
            }

            if has_changed {
                affected_names.push(name);
            }
        }

        let assigned_tags: Vec<String> = tags
            .into_iter()
            .filter(|tag| assigned_tags.contains(tag))
            .collect();

        (affected_names, assigned_tags)
    }

    /// Unassigns the known tags from the known files, skipping any that are not assigned.
    /// Returns the affected file names and the tags that were actually unassigned.
    pub fn unassign_tags(
        &mut self,
        names: Vec<String>,
        tags: Vec<String>,
    ) -> (Vec<String>, Vec<String>) {
        let tags: HashSet<String> = self.filter_tags(tags);

        let mut affected_names: Vec<String> = Vec::new();
        let mut unassigned_tags: HashSet<String> = HashSet::new();

        for name in names {
            let file_tags: &mut Vec<String> = match self.index.files.get_mut(&name) {
                Some(file_tags) => file_tags,
                None => continue,
            };

            let original_length: usize = file_tags.len();

            for tag in file_tags.iter() {
                if tags.contains(tag.as_str()) {
                    unassigned_tags.insert(tag.clone());
                }
            }

            file_tags.retain(|tag| !tags.contains(tag.as_str()));

            if file_tags.len() != original_length {
                affected_names.push(name);
            }
        }

        let unassigned_tags: Vec<String> = tags
            .into_iter()
            .filter(|tag| unassigned_tags.contains(tag))
            .collect();

        (affected_names, unassigned_tags)
    }

    pub fn write(self) {
        let sylo_directory: PathBuf = self.root.join(DIRECTORY_NAME);

        let _ = fs::create_dir_all(&sylo_directory);

        write_manifest(&sylo_directory.join(MANIFEST_FILE_NAME), self.manifest);
        write_index(&sylo_directory.join(INDEX_FILE_NAME), self.index);
    }
}
