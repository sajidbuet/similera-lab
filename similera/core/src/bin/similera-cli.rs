// Copyright (c) 2026 Sajid Muhaimin Choudhury.
fn main() {
    similera_core::winerr::quiet_system_errors(); // B2-09: no Windows error box from the CLI or the tools it starts
    similera_core::cli::install_pipe_guard();
    let code = similera_core::cli::run(std::env::args().skip(1).collect());
    std::process::exit(code);
}
