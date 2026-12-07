use std::fs::File;
use std::io::BufReader;
use std::io::prelude::*;

/// Check if a Linux kernel module is loaded. Return
pub fn have_linux_module(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        let file = File::open("/proc/modules").expect("Couldn't open /proc/modules for reading");
        let reader = BufReader::new(file);

        return reader
            .lines()
            .map_while(Result::ok)
            .any(|line| line.split_whitespace().next() == Some(name));
    }

    false
}
