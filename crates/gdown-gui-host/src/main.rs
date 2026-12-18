use std::process::ExitCode;

fn main() -> ExitCode {
    if gdown_gui_host::run_stdio().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
