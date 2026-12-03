//! A Product's pasted umbrella Chart.yaml: its dependencies' names, alone
//! and with the same text as the release's values.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sanshain_service::helm;

fuzz_target!(|data: &[u8]| {
    let Ok(chart) = std::str::from_utf8(data) else {
        return;
    };
    let _ = helm::dependency_names(chart, None);
    let _ = helm::dependency_names(chart, Some(chart));
});
