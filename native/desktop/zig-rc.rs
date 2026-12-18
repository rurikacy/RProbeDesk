// embed-resource invokes windres with --input and --output. LLD accepts the
// Windows .res produced by Zig directly, regardless of its file extension.
use std::{
    env,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().collect();
    if args.len() < 5 || args[1] != "--input" || args[3] != "--output" {
        return ExitCode::FAILURE;
    }
    let status = Command::new(env!("RPROBE_ZIG"))
        .args(["rc", "-c65001", "-fo"])
        .arg(&args[4])
        .arg(&args[2])
        .status()
        .expect("Could not launch Zig");
    ExitCode::from(!status.success() as u8)
}
