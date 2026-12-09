//! PHP unserialize with and without a class allowlist, and the round trip
//! unserialize → serialize → unserialize for accepted values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rupal_fuzz::same_value;
use rupal_php_compat::{
    ClassAllowlist, UnserializeOptions, serialize, unserialize, unserialize_with,
};

fuzz_target!(|data: &[u8]| {
    // First byte selects the options; the rest is the input.
    let Some((&mode, input)) = data.split_first() else {
        return;
    };
    let result = match mode % 3 {
        0 => unserialize(input),
        1 => unserialize_with(
            input,
            &UnserializeOptions {
                allowlist: ClassAllowlist::any_for_diagnostics(),
                max_depth: 128,
            },
        ),
        _ => unserialize_with(
            input,
            &UnserializeOptions {
                allowlist: ClassAllowlist::new(["Drupal\\Core\\Url", "stdClass"]),
                max_depth: usize::from(mode % 16),
            },
        ),
    };
    let Ok(value) = result else {
        return;
    };
    let bytes = serialize(&value);
    let again = unserialize_with(
        &bytes,
        &UnserializeOptions {
            allowlist: ClassAllowlist::any_for_diagnostics(),
            max_depth: 1024,
        },
    );
    match again {
        Ok(again) => assert!(
            same_value(&value, &again),
            "round trip changed the value: {value:?} != {again:?}"
        ),
        Err(e) => panic!(
            "serialize() output does not unserialize: {e}\n{}",
            String::from_utf8_lossy(&bytes)
        ),
    }
});
