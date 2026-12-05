//! Platform-native shell dialect support.
//!
//! This module selects the [`ShellDialect`] for a platform and provides helpers
//! for writing shell-specific scripts. Specialized interpreters are described by
//! `crate::interpreter` and are emitted as commands inside the native wrapper.

mod bash;
mod cmd_exe;

use std::path::Path;

use indexmap::IndexMap;
use rattler_conda_types::Subdir;
use rattler_shell::shell::{Shell, ShellEnum};

use crate::ExecutionContext;

/// A process invocation with owned arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommandSpec {
    pub(crate) program: String,
    pub(crate) args: Vec<String>,
}

impl CommandSpec {
    pub(crate) fn new(
        program: impl Into<String>,
        args: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            program: program.into(),
            args: args.into_iter().map(Into::into).collect(),
        }
    }
}

/// Defines the platform-native shell syntax used for wrapper execution.
pub(crate) trait ShellDialect: Send + Sync {
    /// Returns the shell syntax used for the generated native wrapper script.
    fn shell(&self) -> ShellEnum;

    /// The recipe interpreter name for this wrapper shell (`bash`/`cmd`), used
    /// as the default when no interpreter is specified.
    fn default_interpreter(&self) -> &'static str;

    /// Returns the shell preamble inserted at the top of `conda_build.*`.
    fn preamble(&self, activation_script_path: &Path) -> String;

    /// Returns the process invocation used to execute the generated native wrapper script.
    fn command_to_run_script(
        &self,
        build_script_path: &Path,
        context: &ExecutionContext,
    ) -> CommandSpec;

    /// Returns the replacement template used when streaming process output.
    fn replacements_template(&self) -> &'static str;

    /// Returns whether this shell dialect supports rattler-sandbox execution.
    fn supports_sandbox(&self) -> bool {
        true
    }

    /// Returns a native-shell command that invokes a section script file, if
    /// native sections must be run indirectly. `cmd.exe` uses this so
    /// `exit /b` exits only the called section script, not the whole wrapper.
    fn native_section_script_command(&self, _script_path: &Path) -> Option<Vec<String>> {
        None
    }

    /// Wraps a non-empty section body in an isolated shell scope so its
    /// step-local `env` and shell state don't leak into later sections and a
    /// failure aborts the wrapper. `env` is emitted via [`Shell::set_env_var`]
    /// for consistent quoting; the scope primitive is shell-specific.
    fn scope_section(
        &self,
        label: Option<&str>,
        env: &IndexMap<String, String>,
        cwd: Option<&Path>,
        body: &str,
    ) -> Result<String, std::io::Error>;

    /// Returns human-readable reproduction instructions shown when execution fails.
    fn debug_info(&self, work_dir: &Path, context: &ExecutionContext) -> String;
}

/// Selects the native wrapper shell for the given platform: `cmd.exe` on
/// Windows, `bash` elsewhere. The script runs on the host, so callers pass the
/// runtime platform (which equals the host).
pub(crate) fn shell_dialect(platform: Subdir) -> Box<dyn ShellDialect> {
    if platform.is_windows() {
        Box::new(cmd_exe::CmdExeDialect)
    } else {
        Box::new(bash::BashDialect)
    }
}

pub(crate) fn write_shell_script(
    shell: ShellEnum,
    script: &str,
) -> Result<Vec<u8>, std::io::Error> {
    let mut bytes = Vec::new();
    shell.write_script(&mut bytes, script)?;
    Ok(bytes)
}

/// Validate an env assignment before emitting it into a shell wrapper.
pub(crate) fn validate_env_assignment(key: &str, value: &str) -> Result<(), std::io::Error> {
    let mut chars = key.chars();
    let valid_key = chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric());
    if !valid_key {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("invalid environment variable name '{key}'; expected [A-Za-z_][A-Za-z0-9_]*"),
        ));
    }
    if value.contains(['\n', '\r']) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "environment variable '{key}' contains a newline, which cannot be represented safely in build scripts"
            ),
        ));
    }
    Ok(())
}

/// Quotes a single command argument for the given shell when it contains shell
/// metacharacters, whitespace, or is empty. `rattler_shell::Shell::run_command`
/// joins arguments with spaces without quoting, so a resolved interpreter,
/// script path, or `cwd` containing characters like spaces or `&` would
/// otherwise be split or interpreted by the shell. For cmd batch files, literal
/// `%` characters are also escaped to avoid environment-variable expansion.
pub(crate) fn quote_arg(shell: &ShellEnum, arg: &str) -> String {
    fn posix_needs_quotes(arg: &str) -> bool {
        arg.is_empty()
            || arg.chars().any(|c| {
                !(c.is_ascii_alphanumeric()
                    || matches!(c, '/' | '.' | '-' | '_' | ':' | '+' | '=' | '@' | '%'))
            })
    }

    fn cmd_needs_quotes(arg: &str) -> bool {
        arg.is_empty()
            || arg.chars().any(|c| {
                c.is_whitespace()
                    || matches!(c, '&' | '|' | '<' | '>' | '(' | ')' | '^' | ';' | ',' | '=')
            })
    }

    match shell {
        ShellEnum::CmdExe(_) => {
            let escaped = arg.replace('%', "%%");
            if cmd_needs_quotes(&escaped) {
                format!("\"{escaped}\"")
            } else {
                escaped
            }
        }
        _ if posix_needs_quotes(arg) => format!("'{}'", arg.replace('\'', r"'\''")),
        _ => arg.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{quote_arg, shell_dialect};
    use crate::{
        ExecutionContext, RuntimeEnv,
        windows_machine::{WindowsMachine, windows_machine_transition},
    };
    use indexmap::IndexMap;
    use rattler_conda_types::Subdir;
    use rattler_shell::shell::{self, Shell};

    /// bash scopes a section in a bare subshell, emits the label comment, and
    /// quotes env via `set_env_var` (shlex). No errorlevel guard — `set -e`
    /// from the preamble handles failure.
    #[test]
    fn bash_scope_section_subshell_env_and_label() {
        let dialect = shell_dialect(Subdir::Linux64);
        let mut env = IndexMap::new();
        env.insert("FOO".to_string(), "a b".to_string());
        let out = dialect
            .scope_section(Some("uses: configure"), &env, None, "echo hi")
            .unwrap();
        insta::assert_snapshot!(out, @r###"
# === uses: configure ===
(
export FOO='a b'
echo hi
)
"###);
    }

    /// No label and empty env => just `( body )`.
    #[test]
    fn bash_scope_section_minimal() {
        let dialect = shell_dialect(Subdir::Linux64);
        let out = dialect
            .scope_section(None, &IndexMap::new(), None, "echo hi")
            .unwrap();
        insta::assert_snapshot!(out, @r###"
(
echo hi
)
"###);
    }

    /// cmd scopes env via `setlocal`/`endlocal`, cwd via `pushd`/`popd`, and
    /// appends an errorlevel guard (required even for the last section).
    #[test]
    fn cmd_scope_section_setlocal_env_and_guard() {
        let dialect = shell_dialect(Subdir::Win64);
        let mut env = IndexMap::new();
        env.insert("FOO".to_string(), "bar".to_string());
        let out = dialect
            .scope_section(Some("step 1"), &env, None, "echo hi")
            .unwrap();
        insta::assert_snapshot!(out, @r###"
@rem === step 1 ===
setlocal
@SET "FOO=bar"
pushd "." || exit /b 1
echo hi
set "RB_SECTION_ERRORLEVEL=%errorlevel%"
popd
if %RB_SECTION_ERRORLEVEL% equ 0 if %errorlevel% neq 0 set "RB_SECTION_ERRORLEVEL=%errorlevel%"
endlocal & if %RB_SECTION_ERRORLEVEL% neq 0 exit /b %RB_SECTION_ERRORLEVEL%
"###);
    }

    #[test]
    fn cmd_scope_section_pushd_uses_cwd() {
        let dialect = shell_dialect(Subdir::Win64);
        let out = dialect
            .scope_section(
                Some("step 1"),
                &IndexMap::new(),
                Some(std::path::Path::new(r"C:\some&dir")),
                "echo hi",
            )
            .unwrap();

        insta::assert_snapshot!(out, @r###"
@rem === step 1 ===
setlocal
pushd "C:\some&dir" || exit /b 1
echo hi
set "RB_SECTION_ERRORLEVEL=%errorlevel%"
popd
if %RB_SECTION_ERRORLEVEL% equ 0 if %errorlevel% neq 0 set "RB_SECTION_ERRORLEVEL=%errorlevel%"
endlocal & if %RB_SECTION_ERRORLEVEL% neq 0 exit /b %RB_SECTION_ERRORLEVEL%
"###);
    }

    #[test]
    fn scope_section_rejects_invalid_env_names() {
        let dialect = shell_dialect(Subdir::Linux64);
        let mut env = IndexMap::new();
        env.insert("BAD-NAME".to_string(), "value".to_string());

        let err = dialect
            .scope_section(None, &env, None, "echo hi")
            .expect_err("invalid env name should fail");

        assert!(
            err.to_string()
                .contains("invalid environment variable name")
        );
    }

    #[test]
    fn cmd_scope_section_rejects_newline_env_values() {
        let dialect = shell_dialect(Subdir::Win64);
        let mut env = IndexMap::new();
        env.insert("FOO".to_string(), "safe\necho injected".to_string());

        let err = dialect
            .scope_section(None, &env, None, "echo hi")
            .expect_err("newline env value should fail");

        assert!(err.to_string().contains("contains a newline"));
    }

    #[test]
    fn shell_dialect_follows_the_platform() {
        // Independent of the host this test runs on.
        assert_eq!(shell_dialect(Subdir::Win64).shell().extension(), "bat");
        assert_eq!(shell_dialect(Subdir::Linux64).shell().extension(), "sh");
        assert_eq!(shell_dialect(Subdir::OsxArm64).shell().extension(), "sh");

        assert_eq!(shell_dialect(Subdir::Win64).default_interpreter(), "cmd");
        assert_eq!(shell_dialect(Subdir::Linux64).default_interpreter(), "bash");
    }

    #[test]
    fn cmd_switches_between_supported_windows_architectures() {
        let script = std::path::Path::new("work/conda_build.bat");
        let dialect = shell_dialect(Subdir::Win64);

        let x64_to_arm = ExecutionContext::shared(
            RuntimeEnv::for_test(Subdir::Win64),
            "prefix",
            Subdir::WinArm64,
            Subdir::WinArm64,
        );
        let arm_command = dialect.command_to_run_script(script, &x64_to_arm);
        assert_eq!(arm_command.program, "cmd.exe");
        assert_eq!(arm_command.args[..3], ["/d", "/v:on", "/c"]);
        assert!(arm_command.args[3].contains("/machine arm64"));
        assert!(arm_command.args[3].contains("conda_build.bat"));
        assert!(arm_command.args[3].contains("exit /b !ERRORLEVEL!"));

        let spaced_script = std::path::Path::new("work/conda build.bat");
        assert!(
            dialect
                .command_to_run_script(spaced_script, &x64_to_arm)
                .args[3]
                .contains(r#"cmd.exe /d /c "conda build.bat""#)
        );

        let arm_to_x64 = ExecutionContext::shared(
            RuntimeEnv::for_test(Subdir::WinArm64),
            "prefix",
            Subdir::Win64,
            Subdir::Win64,
        );
        let x64_command = dialect.command_to_run_script(script, &arm_to_x64);
        assert!(x64_command.args[3].contains("/machine amd64"));

        let x64_to_x86 = ExecutionContext::shared(
            RuntimeEnv::for_test(Subdir::Win64),
            "prefix",
            Subdir::Win32,
            Subdir::Win32,
        );
        let x86_command = dialect.command_to_run_script(script, &x64_to_x86);
        assert!(x86_command.args[3].contains("/machine x86"));
        assert!(
            x86_command.args[3].contains(r"%SystemRoot%\SysWOW64\cmd.exe"),
            "x86 must launch the SysWOW64 command interpreter: {}",
            x86_command.args[3]
        );

        let same_arch = ExecutionContext::shared(
            RuntimeEnv::for_test(Subdir::Win64),
            "prefix",
            Subdir::Win64,
            Subdir::Win64,
        );
        assert_eq!(
            dialect.command_to_run_script(script, &same_arch).args,
            ["/d", "/c", "work/conda_build.bat"]
        );
        assert_eq!(
            windows_machine_transition(Subdir::Win64, Subdir::Win32),
            Some(WindowsMachine::X86)
        );
        assert_eq!(
            windows_machine_transition(Subdir::Win32, Subdir::Win64),
            None
        );
        assert_eq!(
            windows_machine_transition(Subdir::Win32, Subdir::WinArm64),
            None
        );
        assert_eq!(WindowsMachine::X86.wow64_processor_architecture(), None);
        assert_eq!(
            WindowsMachine::Amd64.wow64_processor_architecture(),
            Some("AMD64")
        );
        assert_eq!(
            WindowsMachine::Arm64.wow64_processor_architecture(),
            Some("ARM64")
        );
        assert_eq!(
            windows_machine_transition(Subdir::Win32, Subdir::Win32),
            None
        );
        assert_eq!(
            windows_machine_transition(Subdir::Linux64, Subdir::Win32),
            None
        );
    }

    #[test]
    fn bash_preamble_enables_tracing_after_activation() {
        let preamble =
            shell_dialect(Subdir::Linux64).preamble(std::path::Path::new("build_env.sh"));
        let activation = preamble
            .find("source")
            .expect("preamble sources activation");
        let trace = preamble.find("set -x").expect("preamble enables tracing");
        // `set -x` must come after activation so the sourced environment setup
        // (which may expand secrets) is not traced (#2264).
        assert!(
            trace > activation,
            "set -x must follow activation, got:\n{preamble}"
        );
    }

    /// The bash wrapper runs under the build prefix's `bash` when there is one,
    /// never the host prefix's, and falls back to `bash` on `PATH` (#2865).
    #[cfg(unix)]
    #[test]
    fn bash_wrapper_uses_build_prefix_bash() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let (build, host) = (tmp.path().join("build"), tmp.path().join("host"));
        let fake_bash = |prefix: &std::path::Path| {
            fs_err::create_dir_all(prefix.join("bin")).unwrap();
            let bash = prefix.join("bin/bash");
            fs_err::write(&bash, "").unwrap();
            fs_err::set_permissions(&bash, std::fs::Permissions::from_mode(0o755)).unwrap();
            bash
        };
        let context = ExecutionContext::separate(
            RuntimeEnv::for_test(Subdir::Linux64),
            &build,
            Subdir::Linux64,
            &host,
            Subdir::Linux64,
        );
        let dialect = shell_dialect(Subdir::Linux64);
        let script = std::path::Path::new("work/conda_build.sh");

        fake_bash(&host);
        assert_eq!(
            dialect.command_to_run_script(script, &context).program,
            "bash"
        );

        let build_bash = fake_bash(&build);
        let command = dialect.command_to_run_script(script, &context);
        assert_eq!(command.program, build_bash.to_string_lossy());
        assert_eq!(command.args, ["work/conda_build.sh"]);
    }

    #[test]
    fn quotes_only_when_needed() {
        let bash = shell::Bash::default().into();
        // No whitespace: left untouched (flags must not be quoted).
        assert_eq!(quote_arg(&bash, "-NoLogo"), "-NoLogo");
        assert_eq!(quote_arg(&bash, "/usr/bin/python"), "/usr/bin/python");
        // Whitespace and metacharacters are single-quoted for posix shells.
        assert_eq!(
            quote_arg(&bash, "/opt/my tools/node"),
            "'/opt/my tools/node'"
        );
        assert_eq!(quote_arg(&bash, "/tmp/a&b"), "'/tmp/a&b'");
        // Embedded single quote is escaped.
        assert_eq!(quote_arg(&bash, "a'b c"), "'a'\\''b c'");
    }

    #[test]
    fn quotes_for_cmd_with_double_quotes() {
        let cmd = shell::CmdExe.into();
        assert_eq!(quote_arg(&cmd, "/d"), "/d");
        assert_eq!(
            quote_arg(&cmd, r"C:\Program Files\nodejs\node.exe"),
            "\"C:\\Program Files\\nodejs\\node.exe\""
        );
        assert_eq!(quote_arg(&cmd, r"C:\tmp\a&b"), "\"C:\\tmp\\a&b\"");
        assert_eq!(quote_arg(&cmd, r"C:\tmp\a;b"), "\"C:\\tmp\\a;b\"");
        assert_eq!(quote_arg(&cmd, r"C:\tmp\a,b"), "\"C:\\tmp\\a,b\"");
        assert_eq!(quote_arg(&cmd, r"C:\tmp\a=b"), "\"C:\\tmp\\a=b\"");
        assert_eq!(
            quote_arg(&cmd, r"C:\tmp\%NO_SUCH_VAR%\script.bat"),
            r"C:\tmp\%%NO_SUCH_VAR%%\script.bat"
        );
        assert_eq!(
            quote_arg(&cmd, r"C:\tmp\%NO_SUCH_VAR% dir\script.bat"),
            r#""C:\tmp\%%NO_SUCH_VAR%% dir\script.bat""#
        );
    }
}
