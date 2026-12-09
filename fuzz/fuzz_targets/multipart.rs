//! `multipart/form-data` parsing: PHP's rfc1867 rules
//! with `max_file_uploads` and `max_input_vars`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rupal_http::multipart;
use rupal_kernel::UploadLimits;

fuzz_target!(|data: &[u8]| {
    // The first line is the Content-Type header value; the rest is the body.
    let (header, body) = match data.iter().position(|b| *b == b'\n') {
        Some(i) => (&data[..i], &data[i + 1..]),
        None => (&b"multipart/form-data; boundary=XyZ"[..], data),
    };
    let header = String::from_utf8_lossy(header);
    let boundary = multipart::boundary(&header).unwrap_or_else(|| "XyZ".to_owned());
    if boundary.is_empty() {
        return;
    }
    let limits = UploadLimits {
        upload_max_filesize: 1024,
        post_max_size: 0,
        max_file_uploads: 3,
    };
    let parsed = multipart::parse(body, &boundary, &limits);
    assert!(parsed.files.len() <= 3, "more files than max_file_uploads");
    for file in &parsed.files {
        assert!(
            !file.filename.contains(['/', '\\']),
            "filename keeps a path"
        );
        assert!(
            file.data.len() <= 1024,
            "file larger than upload_max_filesize"
        );
    }
});
