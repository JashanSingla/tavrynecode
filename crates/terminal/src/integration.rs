//! Shell snippets that make a shell report its working directory with OSC 7.
//!
//! Linux terminals fall back to `/proc/<pid>/cwd`, but macOS and some remote
//! shells have no such fallback. Copying one short block into the shell's
//! startup file gives the terminal the same information every prompt.

use std::path::Path;

/// The startup snippet for a shell, when one is known.
///
/// The returned text is meant to be pasted into the shell's rc file. Bash, zsh
/// and fish use BEL as the OSC terminator; PowerShell uses the standard string
/// terminator so the snippet also works in Windows PowerShell 5.1, where
/// `` `e `` is not available.
pub fn shell_integration(shell: &Path) -> Option<&'static str> {
    let shell = shell.to_string_lossy();
    let name = shell
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim_end_matches(".exe")
        .to_ascii_lowercase();
    match name.as_str() {
        "bash" => Some(
            r#"__tavryne_osc7() { printf '\033]7;file://%s%s\a' "${HOSTNAME:-localhost}" "$PWD"; }
PROMPT_COMMAND="__tavryne_osc7${PROMPT_COMMAND:+; $PROMPT_COMMAND}""#,
        ),
        "zsh" => Some(
            r#"__tavryne_osc7() { printf '\033]7;file://%s%s\a' "${HOST:-localhost}" "$PWD" }
precmd_functions+=(__tavryne_osc7)"#,
        ),
        "fish" => Some(
            r#"function __tavryne_osc7 --on-event fish_prompt
    printf '\e]7;file://%s%s\a' (hostname) $PWD
end"#,
        ),
        "pwsh" | "powershell" => Some(
            r#"$global:__tavryne_prompt = $function:prompt
function global:prompt {
    $h = [System.Net.Dns]::GetHostName()
    $esc = [char]27
    Write-Host -NoNewline "$esc]7;file://$h$($PWD.Path)$esc\"
    if ($global:__tavryne_prompt) { & $global:__tavryne_prompt } else { "PS $($PWD.Path)> " }
}"#,
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_a_snippet_for_common_shells() {
        let bash = shell_integration(Path::new("/bin/bash")).unwrap();
        assert!(bash.contains("PROMPT_COMMAND"));
        assert!(bash.contains("]7;file://"));

        let zsh = shell_integration(Path::new("/usr/bin/zsh")).unwrap();
        assert!(zsh.contains("precmd_functions"));

        let fish = shell_integration(Path::new("/usr/bin/fish")).unwrap();
        assert!(fish.contains("fish_prompt"));

        let powershell = shell_integration(Path::new(
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        ))
        .unwrap();
        assert!(powershell.contains("function global:prompt"));
        assert!(powershell.contains("[char]27"));
        assert!(powershell.contains("$esc\\\""));
    }

    #[test]
    fn ignores_shells_without_a_known_startup_hook() {
        assert!(shell_integration(Path::new("/bin/sh")).is_none());
        assert!(shell_integration(Path::new(r"C:\Windows\System32\cmd.exe")).is_none());
    }
}
