use std::process::ExitCode;

fn main() -> ExitCode {
    if gdown_click_host::run_stdio().is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
