use sd2_converter::cli::run_cli_mode;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run_cli_mode(&args);
    std::process::exit(code);
}
