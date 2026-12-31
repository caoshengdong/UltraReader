//! Printing through CUPS, which both Linux and macOS have: `lp` takes a PDF as it is.

use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// The program with its messages in English, so that they can be read here.
fn tool(name: &str) -> Command {
    let mut command = Command::new(name);
    command.env("LC_ALL", "C").stdin(Stdio::null());
    command
}

fn told(name: &str, arguments: &[&str]) -> Option<String> {
    let output = tool(name).args(arguments).stderr(Stdio::null()).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The printers in `names`, one a line, and which of them is the one of the system.
fn described(names: &str, default: &str) -> Value {
    let default = default.rsplit_once(": ").map_or("", |(_, name)| name.trim());
    names.lines().filter_map(|line| line.split_whitespace().next())
        .map(|name| json!({"name": name, "default": name == default})).collect()
}

/// `[{"name", "default"}]`, or an error where this system cannot print.
pub fn printers() -> Result<String, String> {
    // An older CUPS does not know `-e`.
    let names = told("lpstat", &["-e"]).or_else(|| told("lpstat", &["-a"]));
    let names = names.ok_or("这台电脑上没有可用的打印机")?;
    Ok(described(&names, &told("lpstat", &["-d"]).unwrap_or_default()).to_string())
}

/// What `lp` is told for `{"printer", "pages", "copies", "sides": "one" | "long" | "short", "gray"}`.
fn arguments(wanted: &Value, title: &str) -> Result<Vec<String>, String> {
    let printer = wanted["printer"].as_str().filter(|name| !name.is_empty()).ok_or("没有选择打印机")?;
    let copies = wanted["copies"].as_u64().unwrap_or(1).clamp(1, 99);
    let pages: String = wanted["pages"].as_str().unwrap_or_default().split_whitespace().collect();
    let is_range = |part: &str| {
        let mut ends = part.splitn(2, '-').map(|end| end.parse::<u32>().ok().filter(|page| *page > 0));
        match (ends.next().flatten(), ends.next()) {
            (Some(_), None) => true,
            (Some(from), Some(Some(to))) => from <= to,
            _ => false,
        }
    };
    if !pages.is_empty() && !pages.split(',').all(is_range) {
        return Err("页码范围不对，例如 1-3,8".to_owned());
    }
    let mut told = vec!["-d".to_owned(), printer.to_owned(), "-n".to_owned(), copies.to_string(), "-t".to_owned(), title.to_owned()];
    if !pages.is_empty() {
        told.extend(["-P".to_owned(), pages]);
    }
    let mut option = |text: &str| told.extend(["-o".to_owned(), text.to_owned()]);
    option("fit-to-page");
    option(match wanted["sides"].as_str() {
        Some("long") => "sides=two-sided-long-edge",
        Some("short") => "sides=two-sided-short-edge",
        _ => "sides=one-sided",
    });
    if wanted["gray"].as_bool() == Some(true) {
        option("print-color-mode=monochrome");
    }
    Ok(told)
}

/// Gives a PDF to the printer. `lp` has taken it when this returns.
pub fn print(path: &str, title: &str, wanted: &Value) -> Result<(), String> {
    let output = tool("lp").args(arguments(wanted, title)?).arg("--").arg(path).stdout(Stdio::null())
        .output().map_err(|_| "这台电脑上没有可用的打印机")?;
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().trim_start_matches("lp:").trim().to_owned();
    Err(if message.is_empty() { "打印机没有接受这份文件".to_owned() } else { message })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nothing here calls `lp`: a test must not print.

    #[test]
    fn what_is_wanted_becomes_arguments() {
        let told = arguments(&json!({"printer": "Office", "pages": "1-3, 8", "copies": 2, "sides": "long", "gray": true}), "A Book").unwrap();
        assert_eq!(told.join(" "), "-d Office -n 2 -t A Book -P 1-3,8 -o fit-to-page -o sides=two-sided-long-edge -o print-color-mode=monochrome");
        let plain = arguments(&json!({"printer": "Office"}), "A").unwrap().join(" ");
        assert_eq!(plain, "-d Office -n 1 -t A -o fit-to-page -o sides=one-sided");
        for pages in ["3-1", "a", "1,,2", "0", "-2", "1-"] {
            assert!(arguments(&json!({"printer": "Office", "pages": pages}), "A").is_err(), "{pages}");
        }
        assert!(arguments(&json!({}), "A").is_err());
    }

    #[test]
    fn printers_are_told() {
        let told = described("Office\nHome accepting requests since Monday\n", "system default destination: Home\n");
        assert_eq!(told, json!([{"name": "Office", "default": false}, {"name": "Home", "default": true}]));
        assert_eq!(described("Office", "no system default destination"), json!([{"name": "Office", "default": false}]));
    }
}
