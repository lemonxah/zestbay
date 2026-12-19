use std::process::{Command, Stdio};

pub const SOURCE_URL: &str = "https://github.com/lemonxah/zestbay";
pub const WEBSITE_URL: &str = "https://zestworx.com/zestbay";

pub fn issues_url() -> String {
    format!("{SOURCE_URL}/issues")
}

pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn bug_report_url(version: &str, toolkit: &str) -> String {
    let body = format!(
        "ZestBay {version}, {toolkit}\n\n**What happened?**\n\n\n**What did you expect?**\n\n\n**How can it be reproduced?**\n"
    );
    format!("{}/new?labels=bug&body={}", issues_url(), encode_uri_component(&body))
}

pub fn feature_request_url() -> String {
    let body = "**What would you like ZestBay to do?**\n\n\n**Why would it help?**\n";
    format!(
        "{}/new?labels=enhancement&title={}&body={}",
        issues_url(),
        encode_uri_component("Feature request: "),
        encode_uri_component(body)
    )
}

pub fn open_external(url: &str) {
    let spawned = Command::new("xdg-open")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => log::warn!("Failed to open {url}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_js() {
        assert_eq!(encode_uri_component("Feature request: "), "Feature%20request%3A%20");
        assert_eq!(encode_uri_component("a*b(c)~'!_.-"), "a*b(c)~'!_.-");
        assert_eq!(encode_uri_component("**x**\n"), "**x**%0A");
        assert_eq!(encode_uri_component("\u{b5}"), "%C2%B5");
        assert_eq!(encode_uri_component("a/b?c&d=e#f,g"), "a%2Fb%3Fc%26d%3De%23f%2Cg");
    }

    #[test]
    fn builds_issue_urls() {
        assert_eq!(
            bug_report_url("1.2.3", "iced 0.14"),
            "https://github.com/lemonxah/zestbay/issues/new?labels=bug&body=ZestBay%201.2.3%2C%20iced%200.14%0A%0A**What%20happened%3F**%0A%0A%0A**What%20did%20you%20expect%3F**%0A%0A%0A**How%20can%20it%20be%20reproduced%3F**%0A"
        );
        assert!(feature_request_url().starts_with(
            "https://github.com/lemonxah/zestbay/issues/new?labels=enhancement&title=Feature%20request%3A%20&body=**What%20would"
        ));
    }
}
