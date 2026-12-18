// flockbook-modfeed: the herdr-app mod's sidecar. One command per run; the answer is JSON Lines on stdout
// (contract: docs/protocol.md in the mod folder). Picks the herdr-core session as the app does (HC_SESSION, HC_SOCKET).
fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    // install, uninstall, --help and --version are for a person: plain text and an exit code, not JSON Lines.
    match argv.first().map(String::as_str) {
        Some("install") => std::process::exit(modfeedkit::install::run(&argv[1..])),
        Some("uninstall") => std::process::exit(modfeedkit::uninstall::run(&argv[1..])),
        #[allow(clippy::print_stdout, reason = "--help is for a person")]
        Some("-h" | "--help" | "help") => {
            print!("{}", modfeedkit::cli::HELP);
            std::process::exit(0);
        }
        #[allow(clippy::print_stdout, reason = "--version is for a person")]
        Some("-V" | "--version") => {
            println!("flockbook-modfeed {}", modfeedkit::update::release().unwrap_or_else(|| "(development build)".into()));
            std::process::exit(0);
        }
        _ => {}
    }
    // `serve` keeps running (the phone page); every other command answers once and exits.
    if argv.first().map(String::as_str) == Some("serve") {
        std::process::exit(modfeedkit::serve::main(&argv[1..]));
    }
    let text = modfeedkit::cli::run(&argv);
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    let _ = out.flush();
    std::process::exit(0);
}
