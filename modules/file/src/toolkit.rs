//! The image facts that PHP's GD toolkit reads with `getimagesize()`:
//! moved to [`rupal_file::image_info`] (the
//! `editor_file_reference` and `filter_html_image_secure` filters and the
//! node page read them too).

pub use rupal_file::image_info::{ImageInfo, image_info};
