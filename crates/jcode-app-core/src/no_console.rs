//! Windows helper to suppress the console window a child would otherwise flash.

/// The `CREATE_NO_WINDOW` creation flag, inherited by descendants.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Apply `CREATE_NO_WINDOW` to a std child command.
///
/// A console application started by a process that holds no console makes
/// Windows allocate a fresh one. On a host where Windows Terminal is the
/// default terminal application that console becomes a visible window, one
/// flash per spawn. This matches the hook spawner in `jcode_base::hooks`.
#[cfg(windows)]
pub fn hide_std_console(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt as _;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Apply `CREATE_NO_WINDOW` to a tokio child command.
#[cfg(windows)]
pub fn hide_tokio_console(command: &mut tokio::process::Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}
