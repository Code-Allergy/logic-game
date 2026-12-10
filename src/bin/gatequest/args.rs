//! A small command-line parser: positional arguments, `--flag`,
//! `--option value` and `--option=value` (no dependency for this).

use std::collections::BTreeMap;

/// Parsed arguments of one command.
#[derive(Debug, Default)]
pub struct Args {
    pub positional: Vec<String>,
    values: BTreeMap<String, Vec<String>>,
    switches: Vec<String>,
}

/// Parse `args` given the options that take a value and the switches that
/// do not. Anything else starting with `--` is an error.
pub fn parse(args: &[String], options: &[&str], switches: &[&str]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            out.positional.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(flag) = a.strip_prefix("--") {
            let (name, inline) = match flag.split_once('=') {
                Some((n, v)) => (n, Some(v.to_string())),
                None => (flag, None),
            };
            if options.contains(&name) {
                let value = match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        args.get(i)
                            .cloned()
                            .ok_or_else(|| format!("--{name} takes a value"))?
                    }
                };
                out.values.entry(name.to_string()).or_default().push(value);
            } else if switches.contains(&name) {
                if inline.is_some() {
                    return Err(format!("--{name} takes no value"));
                }
                out.switches.push(name.to_string());
            } else {
                return Err(format!("unknown option --{name}"));
            }
        } else {
            out.positional.push(a.clone());
        }
        i += 1;
    }
    Ok(out)
}

impl Args {
    pub fn flag(&self, name: &str) -> bool {
        self.switches.iter().any(|s| s == name)
    }

    /// The last value of an option.
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values
            .get(name)
            .and_then(|v| v.last())
            .map(String::as_str)
    }

    /// Every value of an option, comma-separated lists split.
    pub fn list(&self, name: &str) -> Vec<String> {
        self.values
            .get(name)
            .into_iter()
            .flatten()
            .flat_map(|v| v.split(','))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Every value of an option, as given.
    pub fn all(&self, name: &str) -> Vec<String> {
        self.values.get(name).cloned().unwrap_or_default()
    }

    pub fn number(&self, name: &str) -> Result<Option<u64>, String> {
        self.value(name)
            .map(|v| parse_count(v).ok_or_else(|| format!("--{name} takes a number, not \"{v}\"")))
            .transpose()
    }
}

/// A count: decimal, with `_` or `,` separators allowed, or `0x` hex.
pub fn parse_count(text: &str) -> Option<u64> {
    let t: String = text.chars().filter(|c| !matches!(c, '_' | ',')).collect();
    match t.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16).ok(),
        None => t.parse().ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_switches_and_positionals() {
        let a = parse(
            &s(&[
                "ws",
                "--ticks",
                "1_000",
                "--jit",
                "--set=a=1",
                "--set",
                "b=2",
                "x",
            ]),
            &["ticks", "set"],
            &["jit"],
        )
        .unwrap();
        assert_eq!(a.positional, s(&["ws", "x"]));
        assert_eq!(a.number("ticks"), Ok(Some(1000)));
        assert!(a.flag("jit"));
        assert_eq!(a.all("set"), s(&["a=1", "b=2"]));
        assert!(parse(&s(&["--nope"]), &[], &[]).is_err());
        assert!(parse(&s(&["--ticks"]), &["ticks"], &[]).is_err());
        assert!(parse(&s(&["--jit=1"]), &[], &["jit"]).is_err());
        assert_eq!(parse_count("0x10"), Some(16));
    }
}
