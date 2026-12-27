//! Command mediation blocking destructive filesystem operations, raw device
//! writes, fork bombs, reverse shells, and pipe-to-shell downloads.

use crate::error::SecurityError;
use regex::Regex;

#[derive(Debug)]
struct MediationRule {
    name: &'static str,
    regex: Regex,
}

/// Validates shell commands against a curated set of dangerous patterns.
#[derive(Debug)]
pub struct CommandMediator {
    rules: Vec<MediationRule>,
}

impl CommandMediator {
    /// Creates a new mediator with all default safety rules compiled.
    pub fn new() -> Result<Self, SecurityError> {
        let specs: &[(&'static str, &'static str)] = &[
            (
                "rm-root",
                r"(?i)\brm\s+(-[a-z]*r[a-z]*f[a-z]*|-[a-z]*f[a-z]*r[a-z]*|-r\s+-f|-f\s+-r)\s+(/(\s|$|\*)|~(\s|$|/)|\$HOME(\s|$|/)|/\*)",
            ),
            ("fork-bomb", r":\s*\(\s*\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:"),
            ("mkfs", r"(?i)\bmkfs(\.[a-z0-9]+)?\b"),
            (
                "raw-device-write",
                r"(?i)(>|dd\b.*\bof=)\s*/dev/(sd[a-z][0-9]*|nvme[0-9]+n[0-9]+|vd[a-z][0-9]*|hd[a-z][0-9]*|mmcblk[0-9]+)",
            ),
            ("reverse-shell-devtcp", r"(?i)(bash|sh|zsh)\s+.*(/dev/tcp/|/dev/udp/)"),
            ("reverse-shell-nc", r"(?i)\b(nc|ncat|netcat)\s+.*(-e|-c)\s+"),
            ("reverse-shell-python", r"(?i)python[0-9.]*\s+-c\s+.*socket.*connect"),
            ("curl-pipe-shell", r"(?i)\b(curl|wget)\b[^|]*\|\s*(sudo\s+)?(sh|bash|zsh|dash)\b"),
            ("chmod-root-777", r"(?i)\bchmod\s+(-[a-z]+\s+)*777\s+/(\s|$)"),
            ("shutdown-reboot", r"(?i)\b(shutdown|poweroff|halt|reboot)\b"),
            ("wipefs", r"(?i)\bwipefs\b"),
            (
                "rm-root-long",
                r"(?i)\brm\s+.*--recursive.*--force.*\s+(/(\s|$|\*)|~(\s|$|/)|\$HOME(\s|$|/))|\brm\s+.*--force.*--recursive.*\s+(/(\s|$|\*)|~(\s|$|/)|\$HOME(\s|$|/))",
            ),
            ("find-delete-root", r"(?i)\bfind\s+/\s+.*-delete\b"),
        ];

        let mut rules = Vec::with_capacity(specs.len());
        for &(name, pattern) in specs {
            let regex = Regex::new(pattern).map_err(|source| SecurityError::InvalidPattern {
                pattern: pattern.to_string(),
                source,
            })?;
            rules.push(MediationRule { name, regex });
        }

        Ok(Self { rules })
    }

    /// Validates a shell command string. Returns `Err(SecurityError::CommandBlocked)` on match.
    pub fn validate_command(&self, cmd: &str) -> Result<(), SecurityError> {
        let trimmed = cmd.trim();
        for rule in &self.rules {
            if rule.regex.is_match(trimmed) {
                return Err(SecurityError::CommandBlocked {
                    rule: rule.name.to_string(),
                    command: truncate_for_log(trimmed, 160),
                });
            }
        }
        Ok(())
    }

    /// Estimates whether a command is elevated or high-risk.
    pub fn is_elevated(&self, cmd: &str) -> bool {
        let lower = cmd.to_ascii_lowercase();
        lower.starts_with("sudo ")
            || lower.contains(" sudo ")
            || lower.contains("chmod ")
            || lower.contains("chown ")
            || lower.contains("rm -r")
            || lower.contains("rm -f")
    }
}

impl Default for CommandMediator {
    fn default() -> Self {
        Self::new().unwrap_or(Self { rules: Vec::new() })
    }
}

fn truncate_for_log(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push_str("...");
        out
    }
}
