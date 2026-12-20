//! User and group names from /etc/passwd and /etc/group, read once.
use std::collections::HashMap;
use std::sync::OnceLock;

fn table(path: &str) -> HashMap<u32, String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            Some((f.get(2)?.parse().ok()?, f[0].to_owned()))
        })
        .collect()
}

pub fn user_name(uid: u32) -> String {
    static T: OnceLock<HashMap<u32, String>> = OnceLock::new();
    T.get_or_init(|| table("/etc/passwd"))
        .get(&uid)
        .cloned()
        .unwrap_or_else(|| uid.to_string())
}

pub fn group_name(gid: u32) -> String {
    static T: OnceLock<HashMap<u32, String>> = OnceLock::new();
    T.get_or_init(|| table("/etc/group"))
        .get(&gid)
        .cloned()
        .unwrap_or_else(|| gid.to_string())
}
