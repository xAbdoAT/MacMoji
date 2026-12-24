#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let mut args = std::env::args_os().skip(1);
    if let Some(flag) = args.next() {
        match flag.to_string_lossy().as_ref() {
            "--elevated-install-font" => {
                let ok = args
                    .next()
                    .map(|p| macmoji_lib::cli_elevated_install(&p.to_string_lossy()))
                    .unwrap_or(false);
                std::process::exit(if ok { 0 } else { 1 });
            }
            "--elevated-uninstall-font" => {
                let ok = macmoji_lib::cli_elevated_uninstall();
                std::process::exit(if ok { 0 } else { 1 });
            }
            "--request-uninstall-font" => {
                let ok = macmoji_lib::cli_request_uninstall();
                std::process::exit(if ok { 0 } else { 1 });
            }
            _ => {}
        }
    }

    macmoji_lib::run()
}
