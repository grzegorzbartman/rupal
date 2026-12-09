//! The input logic of a single-value `managed_file` element
//! (`ManagedFile::valueCallback()` and `ManagedFile::submit()` for the
//! remove button).
//!
//! PHP saves uploads inside the value callback while the form is processed.
//! Rupal's form callbacks are synchronous, so the form's controller calls
//! [`resolve`] before it builds the form and gives the element the result
//! (the file IDs and the loaded files). The order of effects is the same for
//! a submitted form: every upload of the request is saved, whichever button
//! was clicked; the remove button empties the value and deletes a temporary
//! file.

use crate::{FileModuleError, FileRecord, UploadContext, UploadTarget, load_multiple};
use rupal_file::uploaded::UploadedFiles;

/// The request facts of one `managed_file` element.
#[derive(Debug, Clone)]
pub struct ManagedFileRequest<'a> {
    /// `implode('_', #parents)`: the upload is `files[<prefix>]`, the buttons
    /// `<prefix>_upload_button` and `<prefix>_remove_button`.
    pub parents_prefix: &'a str,
    /// The submitted `fids` value (`user_picture[0][fids]`) when the form
    /// was submitted, `None` when there is no input (GET).
    pub input_fids: Option<&'a str>,
    /// `#default_value` (the field items' target IDs).
    pub default_fids: Vec<i64>,
    /// The remove button was the triggering element.
    pub remove_clicked: bool,
}

/// The element value after the request.
#[derive(Debug, Clone, Default)]
pub struct ManagedFileValue {
    /// `#value['fids']`.
    pub fids: Vec<i64>,
    /// `#files`: the loaded files of `fids`.
    pub files: Vec<FileRecord>,
    /// Upload violations (HTML) for the form error of the element.
    pub upload_errors: Vec<String>,
    /// The original name of a refused upload.
    pub refused_upload: Option<String>,
    /// Status messages of the upload's validators (HTML): the resize of
    /// `FileImageDimensions`.
    pub statuses: Vec<String>,
}

/// `explode(' ', $input['fids'])` with `(int)` casts.
pub fn parse_fids(input: &str) -> Vec<i64> {
    if input.is_empty() {
        return Vec::new();
    }
    input
        .split(' ')
        .map(|f| {
            let digits: String = f
                .trim_start()
                .chars()
                .enumerate()
                .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && *c == '-'))
                .map(|(_, c)| c)
                .collect();
            digits.parse().unwrap_or(0)
        })
        .collect()
}

/// `ManagedFile::valueCallback()` (single value, logged-in user) followed by
/// `ManagedFile::submit()` when the remove button was clicked.
///
/// # Errors
///
/// A database or file system error.
pub async fn resolve(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    req: &ManagedFileRequest<'_>,
    uploads: &UploadedFiles,
) -> Result<ManagedFileValue, FileModuleError> {
    resolve_with_dimensions(ctx, target, req, uploads, None).await
}

/// [`resolve`] of an image field with `FileImageDimensions`.
///
/// # Errors
///
/// A database or file system error.
pub async fn resolve_with_dimensions(
    ctx: &UploadContext<'_>,
    target: &UploadTarget,
    req: &ManagedFileRequest<'_>,
    uploads: &UploadedFiles,
    dimensions: Option<&crate::ImageDimensions>,
) -> Result<ManagedFileValue, FileModuleError> {
    let mut out = ManagedFileValue::default();
    match req.input_fids {
        Some(input) => {
            let mut fids = parse_fids(input);
            let mut force_default = false;
            let upload = uploads.get(&["files", req.parents_prefix]);
            let saved = match upload {
                Some(file) => match crate::save_upload_with_dimensions(
                    ctx,
                    target,
                    file,
                    dimensions,
                    &mut out.statuses,
                )
                .await?
                {
                    Ok(f) => Some(f),
                    Err(errors) => {
                        out.upload_errors = errors;
                        out.refused_upload = Some(file.original_name.clone());
                        None
                    }
                },
                None => None,
            };
            if let Some(f) = saved {
                fids = vec![f.fid];
            } else if !fids.is_empty() {
                let mut kept = Vec::new();
                for f in load_multiple(ctx.conn, &fids).await? {
                    kept.push(f.fid);
                    // Temporary files of other users are never allowed.
                    if f.is_temporary() && f.uid != ctx.uid {
                        force_default = true;
                        break;
                    }
                }
                fids = if force_default { Vec::new() } else { kept };
            }
            if force_default {
                fids = load_multiple(ctx.conn, &req.default_fids)
                    .await?
                    .iter()
                    .map(|f| f.fid)
                    .collect();
            }
            out.fids = fids;
        }
        None => {
            out.fids = load_multiple(ctx.conn, &req.default_fids)
                .await?
                .iter()
                .map(|f| f.fid)
                .collect();
        }
    }
    out.files = load_multiple(ctx.conn, &out.fids).await?;
    if req.remove_clicked {
        // ManagedFile::submit(): a temporary file is deleted at once; a
        // permanent one is left to the field's usage tracking.
        for f in &out.files {
            if f.is_temporary() {
                crate::delete(ctx.conn, ctx.fs, f).await?;
            }
        }
        out.fids.clear();
        out.files.clear();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fids_like_php_int_casts() {
        assert_eq!(parse_fids(""), Vec::<i64>::new());
        assert_eq!(parse_fids("2"), vec![2]);
        assert_eq!(parse_fids("2 5"), vec![2, 5]);
        assert_eq!(parse_fids("3abc x"), vec![3, 0]);
    }
}
