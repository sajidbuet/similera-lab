// Copyright (c) 2026 Sajid Muhaimin Choudhury.
fn main() {
    similera_core::cli::install_pipe_guard();
    let code = similera_core::cli::run(std::env::args().skip(1).collect());
    std::process::exit(code);
}
