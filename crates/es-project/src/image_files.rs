use crate::error::{Error, Result};
use crate::import::{absolute, link};
use es_model::studio::{EditDocument, ImageId};
use es_render::picture::PictureFile;
use es_studio::set_image_file;
use std::path::{Path, PathBuf};

/// The size is the one the image first shows in: turned as its file says, and never over 8192 a side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageFound {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// Reads all of the picture, so that a damaged one is refused here and not by an export.
pub fn check_image(project: &Path, file: &Path) -> Result<ImageFound> {
    if file.is_dir() {
        return Err(Error::Folder(file.to_path_buf()));
    }
    let path = link(&absolute(file)?, Some(project))?;
    let read = PictureFile::open(file).and_then(|picture| {
        let size = picture.size();
        picture.read().map(|_| size)
    });
    let (width, height) = read.map_err(|why| Error::Image {
        path: file.to_path_buf(),
        why,
    })?;
    Ok(ImageFound {
        path,
        width,
        height,
    })
}

pub(crate) fn relink(doc: &mut EditDocument, dir: &Path, id: ImageId, file: &Path) -> Result<()> {
    let lost = doc.images.iter().find(|i| i.id == id);
    let lost = lost.ok_or(Error::NoSuchImage(id))?.path.clone();
    let found = check_image(dir, file)?;
    let size = (found.width, found.height);
    set_image_file(&mut doc.images, &lost, &found.path, size);
    Ok(())
}
