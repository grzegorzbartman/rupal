//! The `settings.php` reader never panics.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data);
    let settings = rupal_php_compat::read_settings_php(&source);
    let _ = settings.setting("hash_salt");
});
