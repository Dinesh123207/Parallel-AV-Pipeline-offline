use std::env;

pub const APP_NAME: &str = "MAUT";

/// Reads VirtualBox guest credentials from environment variables.
/// Avoids embedding plaintext VM passwords in source code.
pub fn vbox_credentials() -> Result<(String, String), String> {
    let user = env::var("VBOX_USER").unwrap_or_else(|_| "vboxuser".to_string());
    let password = env::var("VBOX_PASSWORD")
        .map_err(|_| "VBOX_PASSWORD environment variable is not set".to_string())?;
    if user.trim().is_empty() || password.is_empty() {
        return Err("VBOX_USER and VBOX_PASSWORD must be non-empty".to_string());
    }
    validate_safe_segment(&user, "VBOX_USER")?;
    Ok((user, password))
}

/// Rejects shell metacharacters, whitespace, and path traversal sequences
/// before interpolating user-supplied values into VM guest commands.
pub fn validate_safe_segment(value: &str, field: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{} cannot be empty", field));
    }
    if value.contains("..") {
        return Err(format!("{} cannot contain path traversal '..'", field));
    }
    let allowed = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if !allowed {
        return Err(format!(
            "{} contains disallowed characters (only A-Z, a-z, 0-9, '_', '-', '.' allowed)",
            field
        ));
    }
    Ok(())
}
