use std::{fs, path::PathBuf};

use crate::{
    DIRECTORY_NAME, INDEX_FILE_NAME, MANIFEST_FILE_NAME,
    classifier::Matcher,
    index::Index,
    manifest::Manifest,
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

    pub fn write(self) {
        let sylo_directory: PathBuf = self.root.join(DIRECTORY_NAME);

        let _ = fs::create_dir_all(&sylo_directory);

        write_manifest(&sylo_directory.join(MANIFEST_FILE_NAME), self.manifest);
        write_index(&sylo_directory.join(INDEX_FILE_NAME), self.index);
    }
}
